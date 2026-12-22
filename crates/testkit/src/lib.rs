//! Fakes for the ports and synthetic libraries. Never real photos.

mod disk;
mod exif;
mod models;
mod synthetic;
mod world;

pub use disk::FakeDisk;
pub use exif::{PhotoTags, all_tags};
pub use models::{FakeModels, Reply, sure_answers};
pub use synthetic::{Rng, SyntheticPhoto, library};
pub use world::{FakeDecoder, FakeFaces, FakePower, FakeWorld};
