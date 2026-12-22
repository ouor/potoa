//! Windows calls behind safe functions. No other crate may use `unsafe`.

mod child;
mod files;

pub use child::BoundChild;
pub use files::WindowsFiles;

use potoa_core::{AppError, AppResult, ports::Power};

pub struct WindowsPower;

impl Power for WindowsPower {
    fn stay_awake(&self) -> AppResult<Box<dyn Send>> {
        Err(AppError::not_implemented("platform.stay_awake"))
    }
}
