//! One resident `exiftool.exe`: requests in, answers out.

use std::{
    io::{self, Read, Write},
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use potoa_core::{AppError, AppResult, ErrorCode};
use potoa_platform::BoundChild;

pub struct Process {
    child: BoundChild,
    input: ChildStdin,
    output: Receiver<Vec<u8>>,
    errors: Receiver<Vec<u8>>,
    requests: u32,
}

/// How a process ended that should not have.
pub struct End {
    /// Without paths, for the log.
    pub how: String,
    /// The last line it wrote to stderr. May contain paths: only for tests.
    pub last_words: String,
}

pub struct Reply {
    pub output: Vec<u8>,
    /// Warnings and errors. May contain paths and tag values: never log it.
    pub errors: String,
}

impl Process {
    pub fn start(program: &Path) -> io::Result<Self> {
        let mut child = BoundChild::spawn(
            Command::new(program)
                // Must come first: without it a config file of the user is run.
                .args(["-config", "", "-stay_open", "True", "-@", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )?;
        let process = child.process();
        let missing = || io::Error::other("no pipe");
        let input = process.stdin.take().ok_or_else(missing)?;
        let output = read_all(process.stdout.take().ok_or_else(missing)?);
        let errors = read_all(process.stderr.take().ok_or_else(missing)?);
        Ok(Self {
            child,
            input,
            output,
            errors,
            requests: 0,
        })
    }

    /// After an error of this function the process is out of step and must be dropped.
    pub fn run(&mut self, arguments: &[String], timeout: Duration) -> AppResult<Reply> {
        self.requests += 1;
        let number = self.requests;
        let mut lines = Vec::new();
        for argument in arguments {
            push_line(&mut lines, argument)?;
        }
        push_line(&mut lines, "-echo4")?;
        push_line(&mut lines, &format!("{{done{number}}}"))?;
        lines.extend_from_slice(format!("-execute{number}\n").as_bytes());
        self.input
            .write_all(&lines)
            .and_then(|()| self.input.flush())
            .map_err(|_| stopped())?;

        let deadline = Instant::now() + timeout;
        let output = until(&self.output, &format!("{{ready{number}}}"), deadline)?;
        let errors = until(&self.errors, &format!("{{done{number}}}"), deadline)?;
        Ok(Reply {
            output,
            errors: String::from_utf8_lossy(&errors).into_owned(),
        })
    }

    pub fn kill(&mut self) {
        let process = self.child.process();
        let _ = process.kill().and_then(|()| process.wait());
    }

    /// Call it after `STOPPED`. A pipe can close a moment before the process is gone.
    pub fn end(&mut self) -> End {
        let deadline = Instant::now() + Duration::from_secs(1);
        while self.is_running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let how = match self.child.process().try_wait() {
            Ok(Some(status)) => format!("{status}"),
            Ok(None) => "still running, its pipe closed".to_owned(),
            Err(error) => format!("{:?}", error.kind()),
        };
        self.kill();
        let errors: Vec<u8> = self.errors.iter().flatten().collect();
        let errors = String::from_utf8_lossy(&errors);
        End {
            how,
            last_words: errors.lines().last().unwrap_or_default().to_owned(),
        }
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.process().try_wait(), Ok(None))
    }
}

/// One argument per line. The C string form keeps spaces, `#` and line breaks as they are.
fn push_line(lines: &mut Vec<u8>, argument: &str) -> AppResult<()> {
    if argument.contains('\0') {
        return Err(AppError::new(ErrorCode::InvalidInput, "NUL for exiftool"));
    }
    let escaped = argument
        .replace('\\', r"\\")
        .replace('\n', r"\n")
        .replace('\r', r"\r");
    lines.extend_from_slice(b"#[CSTR]");
    lines.extend_from_slice(escaped.as_bytes());
    lines.push(b'\n');
    Ok(())
}

/// Reads on its own thread, so that a full pipe never blocks ExifTool.
fn read_all(mut pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut chunk = vec![0; 64 * 1024];
        while let Ok(length @ 1..) = pipe.read(&mut chunk) {
            if sender.send(chunk[..length].to_vec()).is_err() {
                break;
            }
        }
    });
    receiver
}

/// Everything before `mark`, which is on the last line.
fn until(pipe: &Receiver<Vec<u8>>, mark: &str, deadline: Instant) -> AppResult<Vec<u8>> {
    let mut text = Vec::new();
    loop {
        if let Some(rest) = text.trim_ascii_end().strip_suffix(mark.as_bytes()) {
            let length = rest.len();
            text.truncate(length);
            return Ok(text);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        match pipe.recv_timeout(left) {
            Ok(chunk) => text.extend_from_slice(&chunk),
            Err(RecvTimeoutError::Timeout) => {
                return Err(AppError::new(ErrorCode::FileCorrupt, "exiftool took too long"));
            }
            Err(RecvTimeoutError::Disconnected) => return Err(stopped()),
        }
    }
}

/// The process died. That says nothing about the photo.
pub const STOPPED: &str = "exiftool stopped";

fn stopped() -> AppError {
    AppError::new(ErrorCode::Internal, STOPPED)
}
