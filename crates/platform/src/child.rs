//! Child processes that cannot outlive the app, however the app ends.
//!
//! The standard library can put a process into a job only after it was started. When the app
//! dies in between, the child stays. So the process is made here, already inside the job.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{self, PipeReader, PipeWriter},
    mem::zeroed,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    ptr,
    sync::OnceLock,
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST, PROCESS_INFORMATION,
            STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
            WaitForSingleObject,
        },
    },
};

const FLAGS: u32 = CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT;

/// Which streams of the child the app talks to. The others lead nowhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pipes {
    pub stdin: bool,
    pub stdout: bool,
    pub stderr: bool,
}

/// A hidden child process in a job that Windows ends together with the app. Processes it
/// starts itself are in the same job. Dropping it kills it.
pub struct BoundChild {
    process: OwnedHandle,
    id: u32,
    pub stdin: Option<PipeWriter>,
    pub stdout: Option<PipeReader>,
    pub stderr: Option<PipeReader>,
}

impl BoundChild {
    /// Takes the program, which has to be a full path, the arguments, the environment and
    /// the folder from `command`. Its streams cannot be read back: `pipes` says it instead.
    pub fn spawn(command: &Command, pipes: Pipes) -> io::Result<Self> {
        let program = program(command.get_program().as_ref())?;
        let mut line = command_line(command)?;
        let environment = environment(command)?;
        let folder = command
            .get_current_dir()
            .map(|folder| wide(folder.as_os_str()))
            .transpose()?;

        let (child_stdin, stdin) = if pipes.stdin {
            let (reader, writer) = io::pipe()?;
            (reader.into(), Some(writer))
        } else {
            (nowhere()?, None)
        };
        let output = |is_wanted: bool| -> io::Result<(OwnedHandle, Option<PipeReader>)> {
            if !is_wanted {
                return Ok((nowhere()?, None));
            }
            let (reader, writer) = io::pipe()?;
            Ok((writer.into(), Some(reader)))
        };
        let (child_stdout, stdout) = output(pipes.stdout)?;
        let (child_stderr, stderr) = output(pipes.stderr)?;
        let streams = [&child_stdin, &child_stdout, &child_stderr].map(AsRawHandle::as_raw_handle);

        let jobs = [shared_job()?];
        let mut attributes = Attributes::new(2)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &streams)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;

        // SAFETY: a plain structure of numbers and pointers, for which zero means "none".
        let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        [
            startup.StartupInfo.hStdInput,
            startup.StartupInfo.hStdOutput,
            startup.StartupInfo.hStdError,
        ] = streams;
        startup.lpAttributeList = attributes.list();
        let mut started = PROCESS_INFORMATION::default();
        // Only now, and closed at the end of this function: the standard library lets its
        // children inherit everything that can be inherited.
        for stream in streams {
            // SAFETY: the handle is open.
            check(unsafe { SetHandleInformation(stream, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) })?;
        }
        // SAFETY: all texts end with a zero, `line` may be written to, `startup` is of the
        // extended form as the flags say, and everything it points to lives until the end
        // of this function.
        check(unsafe {
            CreateProcessW(
                program.as_ptr(),
                line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                FLAGS,
                environment
                    .as_ref()
                    .map_or(ptr::null(), |block| block.as_ptr().cast()),
                folder.as_ref().map_or(ptr::null(), |folder| folder.as_ptr()),
                (&raw const startup).cast(),
                &mut started,
            )
        })?;
        // SAFETY: both were just opened for this process, and each gets one owner or is closed.
        let process = unsafe {
            CloseHandle(started.hThread);
            OwnedHandle::from_raw_handle(started.hProcess)
        };
        Ok(Self {
            process,
            id: started.dwProcessId,
            stdin,
            stdout,
            stderr,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    /// `None` while it runs.
    pub fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        self.wait_for(0)
    }

    /// Ends it and waits until it is gone. Fine when it ended by itself.
    pub fn kill(&self) -> io::Result<()> {
        // SAFETY: the handle is open.
        let killed = check(unsafe { TerminateProcess(self.process.as_raw_handle(), 1) });
        if killed.is_err() && self.try_wait()?.is_none() {
            return killed;
        }
        self.wait_for(INFINITE).map(|_| ())
    }

    fn wait_for(&self, milliseconds: u32) -> io::Result<Option<ExitStatus>> {
        let process = self.process.as_raw_handle();
        // SAFETY: the handle is open.
        match unsafe { WaitForSingleObject(process, milliseconds) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(io::Error::last_os_error()),
        }
        let mut code = 0;
        // SAFETY: the handle is open and `code` is a place for the answer.
        check(unsafe { GetExitCodeProcess(process, &mut code) })?;
        Ok(Some(ExitStatus::from_raw(code)))
    }
}

impl Drop for BoundChild {
    fn drop(&mut self) {
        // The job still ends it with the app.
        let _ = self.kill();
    }
}

// What the child gets ---------------------------------------------------------

/// Never searched for: a file of the same name could be found first.
fn program(path: &Path) -> io::Result<Vec<u16>> {
    /// Longer paths need the form that `canonicalize` gives.
    const LONG: usize = 260;
    if !path.is_absolute() {
        return Err(invalid("the program is no full path"));
    }
    let path = if path.as_os_str().encode_wide().count() >= LONG {
        fs::canonicalize(path)?
    } else {
        PathBuf::from(path)
    };
    wide(path.as_os_str())
}

/// Quoted as the C runtime and [`std::env::args_os`] take it apart again.
fn command_line(command: &Command) -> io::Result<Vec<u16>> {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    // A path cannot contain quotes.
    let mut line = vec![QUOTE];
    line.extend(command.get_program().encode_wide());
    line.push(QUOTE);
    for argument in command.get_args() {
        line.push(b' '.into());
        let needs_quotes = argument.is_empty() || argument.encode_wide().any(|c| c == 0x20 || c == 0x09);
        if needs_quotes {
            line.push(QUOTE);
        }
        // Backslashes mean themselves, except in front of a quote.
        let mut backslashes = 0;
        for unit in argument.encode_wide() {
            if unit == QUOTE {
                line.extend(vec![BACKSLASH; backslashes + 1]);
            }
            backslashes = if unit == BACKSLASH { backslashes + 1 } else { 0 };
            line.push(unit);
        }
        if needs_quotes {
            line.extend(vec![BACKSLASH; backslashes]);
            line.push(QUOTE);
        }
    }
    ended(line)
}

/// `None`: the same as the app's.
fn environment(command: &Command) -> io::Result<Option<Vec<u16>>> {
    if command.get_envs().next().is_none() {
        return Ok(None);
    }
    // Windows does not tell "Path" from "PATH" and wants the names in order.
    let key = |name: &OsStr| name.to_ascii_uppercase();
    let mut all: BTreeMap<OsString, (OsString, OsString)> = std::env::vars_os()
        .map(|(name, value)| (key(&name), (name, value)))
        .collect();
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => all.insert(key(name), (name.to_owned(), value.to_owned())),
            None => all.remove(&key(name)),
        };
    }
    let mut block = Vec::new();
    for (name, value) in all.into_values() {
        let mut entry = name;
        entry.push("=");
        entry.push(value);
        block.extend(wide(&entry)?);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(Some(block))
}

fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    ended(text.encode_wide().collect())
}

/// A zero in the middle would silently cut off the rest.
fn ended(mut text: Vec<u16>) -> io::Result<Vec<u16>> {
    if text.contains(&0) {
        return Err(invalid("a zero in a text"));
    }
    text.push(0);
    Ok(text)
}

fn invalid(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn nowhere() -> io::Result<OwnedHandle> {
    Ok(OpenOptions::new().read(true).write(true).open("NUL")?.into())
}

/// What `CreateProcessW` takes besides its arguments. Windows keeps only pointers to the
/// values.
struct Attributes<'a> {
    /// In words, because the list has to be aligned like a pointer.
    memory: Vec<usize>,
    values: std::marker::PhantomData<&'a [HANDLE]>,
}

impl<'a> Attributes<'a> {
    fn new(count: u32) -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: without a list it only tells the size, and always fails.
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), count, 0, &mut bytes) };
        let mut memory = vec![0_usize; bytes.div_ceil(size_of::<usize>())];
        // SAFETY: the memory has the size that was asked for.
        check(unsafe {
            InitializeProcThreadAttributeList(memory.as_mut_ptr().cast(), count, 0, &mut bytes)
        })?;
        Ok(Self {
            memory,
            values: std::marker::PhantomData,
        })
    }

    fn set(&mut self, attribute: u32, handles: &'a [HANDLE]) -> io::Result<()> {
        // SAFETY: the list is initialized, and `'a` keeps the handles alive as long as it.
        check(unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                attribute as usize,
                handles.as_ptr().cast(),
                size_of_val(handles),
                ptr::null_mut(),
                ptr::null(),
            )
        })
    }

    fn list(&mut self) -> *mut core::ffi::c_void {
        self.memory.as_mut_ptr().cast()
    }
}

impl Drop for Attributes<'_> {
    fn drop(&mut self) {
        // SAFETY: initialized in `new` and not used again.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

// The job ---------------------------------------------------------------------

struct Job(HANDLE);
// SAFETY: a job handle is a process-wide kernel handle without thread affinity.
unsafe impl Send for Job {}
// SAFETY: as above; the handle is never changed after creation.
unsafe impl Sync for Job {}

/// One job for the whole app. Its handle is never closed: Windows closes it when the app
/// ends, and that ends the children.
fn shared_job() -> io::Result<HANDLE> {
    static JOB: OnceLock<Job> = OnceLock::new();
    if let Some(job) = JOB.get() {
        return Ok(job.0);
    }
    let job = create_job()?;
    // A losing racer's empty job stays open until the app ends, which is harmless.
    Ok(JOB.get_or_init(|| Job(job)).0)
}

fn create_job() -> io::Result<HANDLE> {
    // SAFETY: null attributes and name are allowed.
    let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the pointer and size describe `limits`, the type this class expects.
    check(unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )
    })?;
    Ok(job)
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
