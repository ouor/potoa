//! Windows calls behind safe functions. No other crate may use `unsafe`.

mod child;
mod copies;
mod files;
mod power;

pub use child::{BoundChild, Pipes};
pub use files::{WindowsFiles, open_folder, sha256};
pub use power::WindowsPower;
