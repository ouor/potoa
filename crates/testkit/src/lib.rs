//! Fakes for the ports and synthetic libraries. Never real photos.

mod disk;
mod models;
mod synthetic;
mod world;

pub use disk::FakeDisk;
pub use models::{FakeModels, Reply, sure_answers};
pub use synthetic::{Rng, SyntheticPhoto, library};
pub use world::{FakeDecoder, FakeFaces, FakePower, FakeWorld};
