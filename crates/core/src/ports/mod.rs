//! Traits for the world outside the rules. Adapter crates implement them, the engine
//! uses them, `src-tauri` connects the two, and `potoa-testkit` has fakes.

mod assets;
mod copies;
mod files;
mod metadata;
mod models;
mod pixels;

pub use assets::*;
pub use copies::*;
pub use files::*;
pub use metadata::*;
pub use models::*;
pub use pixels::*;
