use std::io;

use potoa_core::{AppError, AppResult, ports::Power};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Power::{PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest},
        SystemServices::POWER_REQUEST_CONTEXT_VERSION,
        Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
    },
};

pub struct WindowsPower;

impl Power for WindowsPower {
    fn stay_awake(&self) -> AppResult<Box<dyn Send>> {
        // Shown by `powercfg /requests`.
        let mut reason: Vec<u16> = "photo job\0".encode_utf16().collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // SAFETY: `context` and its string outlive the call, which copies them.
        let handle = unsafe { PowerCreateRequest(&raw const context) };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(AppError::io(&io::Error::last_os_error()));
        }
        let request = Request(handle);
        // SAFETY: the handle is open.
        if unsafe { PowerSetRequest(request.0, PowerRequestSystemRequired) } == 0 {
            return Err(AppError::io(&io::Error::last_os_error()));
        }
        Ok(Box::new(request))
    }
}

/// Closing the handle ends the request.
struct Request(HANDLE);

// SAFETY: a power request is a process-wide kernel handle without thread affinity.
unsafe impl Send for Request {}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: opened by `stay_awake` and closed only here.
        unsafe { CloseHandle(self.0) };
    }
}
