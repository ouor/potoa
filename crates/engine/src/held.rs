//! Files that another program has open for a moment.

use std::{thread, time::Duration};

use potoa_core::{AppResult, ErrorCode};

/// What Windows says about such a file.
pub(crate) const HELD: &[ErrorCode] = &[ErrorCode::FileInUse, ErrorCode::FileReadOnly];

/// Virus scanners and search indexes look at every new file and hold it for a moment.
/// That is no reason to give up on a photo.
pub(crate) fn patiently<T>(codes: &[ErrorCode], mut attempt: impl FnMut() -> AppResult<T>) -> AppResult<T> {
    for pause in [5, 10, 20, 50, 100, 200, 400, 800] {
        match attempt() {
            Err(error) if codes.contains(&error.code) => thread::sleep(Duration::from_millis(pause)),
            result => return result,
        }
    }
    attempt()
}
