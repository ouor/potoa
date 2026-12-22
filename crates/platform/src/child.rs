//! Child processes that cannot outlive the app, however the app ends.

use std::{
    io,
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Command},
    ptr,
    sync::OnceLock,
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::{
            Debug::DebugActiveProcessStop,
            ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
            },
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, DEBUG_ONLY_THIS_PROCESS, OpenThread, ResumeThread,
            THREAD_SUSPEND_RESUME,
        },
    },
};

/// A hidden child process in a job that Windows ends together with the app. Processes it
/// starts itself are in the same job. Dropping it kills it.
pub struct BoundChild(Child);

impl BoundChild {
    /// The child starts suspended and runs only once it is in the job. Should the app die
    /// before that, the child would wait forever, so until then the app is its debugger:
    /// Windows makes this bond together with the process, and ends a process whose debugger
    /// is gone.
    pub fn spawn(command: &mut Command) -> io::Result<Self> {
        let job = shared_job()?;
        let child = Self(
            command
                .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED | DEBUG_ONLY_THIS_PROCESS)
                .spawn()?,
        );
        // SAFETY: both handles are open; `child` owns the process handle.
        check(unsafe { AssignProcessToJobObject(job, child.0.as_raw_handle()) })?;
        // SAFETY: plain call, on the thread that started the child, as it has to be.
        check(unsafe { DebugActiveProcessStop(child.0.id()) })?;
        resume(child.0.id())?;
        Ok(child)
    }

    pub fn process(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for BoundChild {
    fn drop(&mut self) {
        // Both fail only when the process is already gone.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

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

/// `std` keeps no handle to the main thread, so it is looked up by process id.
fn resume(process_id: u32) -> io::Result<()> {
    // SAFETY: plain call; the result is checked.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut result = Err(io::Error::other("the child has no thread"));
    // SAFETY: `snapshot` is open and `entry.dwSize` is set, for this and the next call.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) };
    while more != 0 {
        if entry.th32OwnerProcessID == process_id {
            result = resume_thread(entry.th32ThreadID);
            break;
        }
        // SAFETY: see above.
        more = unsafe { Thread32Next(snapshot, &mut entry) };
    }
    // SAFETY: opened above and not used again.
    unsafe { CloseHandle(snapshot) };
    result
}

fn resume_thread(id: u32) -> io::Result<()> {
    // SAFETY: plain call; the result is checked.
    let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, id) };
    if thread.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `thread` is open with the right this call needs.
    let resumed = unsafe { ResumeThread(thread) };
    let result = if resumed == u32::MAX {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    };
    // SAFETY: opened above and not used again.
    unsafe { CloseHandle(thread) };
    result
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
