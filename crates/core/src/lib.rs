//! Rules of the photo library, as pure functions over plain data.
//!
//! Nothing here touches files, processes, the database or Tauri. Traits for that
//! outside world live in [`ports`] and are implemented by the adapter crates.

pub mod builtin;
pub mod copy;
pub mod criteria;
pub mod date;
pub mod error;
pub mod faces;
pub mod file_name;
pub mod ids;
pub mod photo;
pub mod ports;
pub mod redirect;
pub mod review;
pub mod save;
pub mod search;
pub mod tag;
pub mod trial;

pub use error::{AppError, AppResult, DiskShortage, ErrorCode, ReadProblem};
