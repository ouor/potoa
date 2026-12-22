//! One llama-server process: starting, talking to and ending it.

use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read},
    net::TcpListener,
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use potoa_core::{AppError, AppResult, ErrorCode, ports::Device};
use potoa_platform::{BoundChild, Pipes};
use serde::{Serialize, de::DeserializeOwned};
use ureq::Agent;

const START_LIMIT: Duration = Duration::from_secs(180);

use crate::model::LOW_MEMORY_LAYERS;

/// `--list-devices` takes well under a second, unless the driver hangs.
const LIST_LIMIT: Duration = Duration::from_secs(10);

type Process = Arc<Mutex<BoundChild>>;

/// The process that is running or starting, to be ended from another thread.
#[derive(Default)]
pub struct Running {
    process: Mutex<Weak<Mutex<BoundChild>>>,
    /// Whether [`Self::end`] was called since the last start.
    ended: AtomicBool,
}

impl Running {
    fn spawn(&self, command: &Command, pipes: Pipes) -> AppResult<Process> {
        let process = BoundChild::spawn(command, pipes).map_err(|e| failed("spawn", &e))?;
        let process = Arc::new(Mutex::new(process));
        *lock(&self.process) = Arc::downgrade(&process);
        self.ended.store(false, Ordering::Relaxed);
        Ok(process)
    }

    pub fn end(&self) {
        self.ended.store(true, Ordering::Relaxed);
        let process = lock(&self.process).upgrade();
        if let Some(process) = process {
            // Fails only when it is already gone.
            let _ = lock(&process).kill();
        }
    }

    pub fn was_ended(&self) -> bool {
        self.ended.load(Ordering::Relaxed)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Server {
    process: Process,
    agent: Agent,
    address: String,
    key: String,
    out_of_memory: Arc<AtomicBool>,
}

impl Server {
    /// Returns when the model is loaded. `arguments` name the model and its sizes.
    pub fn start(
        running: &Running,
        program: &Path,
        arguments: &[OsString],
        device: Device,
    ) -> AppResult<Self> {
        if device != Device::Cpu && !has_gpu(running, program)? {
            return Err(AppError::new(ErrorCode::GpuUnavailable, "no Vulkan device"));
        }
        let port = free_port()?;
        let key = random_key()?;
        let mut command = command(program);
        command
            .args(arguments)
            .args(device_arguments(device))
            .args(["-np", "1", "--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--no-ui", "--offline", "--no-slots"])
            .args(["--cors-origins", "localhost", "--no-cors-credentials"])
            // Not on the command line, which other programs can read.
            .env("LLAMA_API_KEY", &key);
        let pipes = Pipes {
            stderr: true,
            ..Pipes::default()
        };
        let process = running.spawn(&command, pipes)?;
        let out_of_memory = Arc::new(AtomicBool::new(false));
        let log = lock(&process).stderr.take();
        if let Some(log) = log {
            watch(log, out_of_memory.clone());
        }
        let server = Self {
            process,
            agent: Agent::config_builder()
                .http_status_as_error(false)
                .proxy(None)
                .build()
                .into(),
            address: format!("http://127.0.0.1:{port}"),
            key,
            out_of_memory,
        };
        server.wait_until_ready()?;
        Ok(server)
    }

    fn wait_until_ready(&self) -> AppResult<()> {
        let deadline = Instant::now() + START_LIMIT;
        while Instant::now() < deadline {
            let ended = lock(&self.process).try_wait();
            if let Ok(Some(status)) = ended {
                // Its last words can still be on their way through the pipe.
                thread::sleep(Duration::from_millis(100));
                return Err(self.failure(format!("the server ended with {:?}", status.code())));
            }
            let health = self
                .agent
                .get(format!("{}/health", self.address))
                .config()
                .timeout_global(Some(Duration::from_secs(2)))
                .build()
                .call();
            if health.is_ok_and(|response| response.status().is_success()) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(AppError::new(ErrorCode::ModelTimeout, "the server did not start"))
    }

    pub fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
        timeout: Duration,
    ) -> AppResult<T> {
        // Only what happens from now on explains a failure of this request.
        self.out_of_memory.store(false, Ordering::Relaxed);
        let mut response = self
            .agent
            .post(format!("{}{path}", self.address))
            .header("Authorization", format!("Bearer {}", self.key))
            .config()
            .timeout_global(Some(timeout))
            .build()
            .send_json(body)
            .map_err(|error| self.request_failure(&error))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            // Asking again would not help. The text itself stays out of the error.
            let reason = response.body_mut().read_to_string().unwrap_or_default();
            if status == 400 && is_too_long(&reason) {
                return Err(AppError::new(ErrorCode::QuestionTooLong, "more than one batch"));
            }
            return Err(self.failure(format!("status {status}")));
        }
        response
            .body_mut()
            .read_json()
            .map_err(|error| self.request_failure(&error))
    }

    fn request_failure(&self, error: &ureq::Error) -> AppError {
        match error {
            ureq::Error::Timeout(_) => AppError::new(ErrorCode::ModelTimeout, "no answer in time"),
            ureq::Error::Io(e) => self.failure(format!("connection: {:?}", e.kind())),
            _ => self.failure("the answer is not what the server promises".into()),
        }
    }

    /// Running out of memory shows only in the server's log.
    fn failure(&self, detail: String) -> AppError {
        let code = if self.out_of_memory.load(Ordering::Relaxed) {
            ErrorCode::GpuOutOfMemory
        } else {
            ErrorCode::ModelFailed
        };
        AppError::new(code, detail)
    }
}

fn is_too_long(reason: &str) -> bool {
    reason.contains("too large") || reason.contains("exceed")
}

fn device_arguments(device: Device) -> &'static [&'static str] {
    match device {
        // More CPU threads only wait busily for the GPU. Measured for 100 photos: 29 instead
        // of 84 seconds of CPU time, equally fast. A lower priority of the process is no
        // way out: beside a program that uses all cores no photo got done any more.
        Device::Gpu => &["-ngl", "99", "--fit", "off", "-t", "1"],
        Device::GpuLowMemory => &["-ngl", LOW_MEMORY_LAYERS, "--fit", "off"],
        Device::Cpu => &["--device", "none", "-ngl", "0", "--no-mmproj-offload"],
    }
}

/// Settings for the user's own llama.cpp and Vulkan programs must not reach ours.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_uppercase();
        if ["LLAMA_", "GGML_", "VK_"]
            .iter()
            .any(|start| upper.starts_with(start))
        {
            command.env_remove(name);
        }
    }
    command
}

/// Without a device the server would silently use the CPU.
fn has_gpu(running: &Running, program: &Path) -> AppResult<bool> {
    let pipes = Pipes {
        stdout: true,
        ..Pipes::default()
    };
    let process = running.spawn(command(program).arg("--list-devices"), pipes)?;
    let output = lock(&process).stdout.take();
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut list = String::new();
        let read = output.map_or(Ok(0), |mut output| output.read_to_string(&mut list));
        // Nobody listens any more after the limit.
        let _ = send.send(read.map(|_| list));
    });
    // Leaving ends the process, and with it the thread.
    let list = receive
        .recv_timeout(LIST_LIMIT)
        .map_err(|_| AppError::new(ErrorCode::GpuUnavailable, "no device list in time"))?
        .map_err(|e| failed("device list", &e))?;
    Ok(list.contains("Vulkan0:"))
}

/// Reads the log to the end, so the server never blocks on a full pipe, and keeps nothing.
fn watch(log: impl Read + Send + 'static, out_of_memory: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut log = BufReader::new(log);
        let mut line = Vec::new();
        while log.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            if tells_out_of_memory(&String::from_utf8_lossy(&line)) {
                out_of_memory.store(true, Ordering::Relaxed);
            }
            line.clear();
        }
    });
}

fn tells_out_of_memory(line: &str) -> bool {
    [
        "OutOfDeviceMemory",
        "OutOfHostMemory",
        "out of memory",
        "failed to allocate",
        "unable to allocate",
    ]
    .iter()
    .any(|sign| line.contains(sign))
}

/// Another program could take the port before the server does. That is very unlikely, and
/// then the server ends with an error.
fn free_port() -> AppResult<u16> {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .map_err(|e| failed("port", &e))
}

fn random_key() -> AppResult<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| AppError::new(ErrorCode::Internal, "no random numbers"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn failed(what: &str, error: &std::io::Error) -> AppError {
    AppError::new(ErrorCode::ModelFailed, format!("{what}: {:?}", error.kind()))
}
