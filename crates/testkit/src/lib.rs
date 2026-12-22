//! Fakes for the ports and synthetic libraries. Never real photos.

mod models;
mod synthetic;

pub use models::{FakeModels, Reply};
pub use synthetic::{Rng, SyntheticPhoto, library};
