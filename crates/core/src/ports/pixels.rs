use std::path::Path;

use crate::{
    AppResult,
    faces::DIMENSIONS,
    photo::{Orientation, PhotoFormat},
};

/// 8-bit sRGB, row by row, already upright.
#[derive(Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// What to do with a JPEG that ends early, as after an interrupted copy. Decoders fill the
/// rest with grey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutOff {
    Show,
    /// `FileCorrupt`: the models would describe the grey.
    Refuse,
}

pub trait PhotoDecoder: Send + Sync {
    /// Decodes to at most `long_side` pixels. Never enlarges. A panic in a decoder
    /// becomes `FileCorrupt`.
    fn decode(
        &self,
        path: &Path,
        format: PhotoFormat,
        orientation: Orientation,
        long_side: u32,
        cut_off: CutOff,
    ) -> AppResult<RgbImage>;
    /// Like `decode` with a smaller `long_side`, from pixels that are there already.
    fn shrink(&self, image: &RgbImage, long_side: u32) -> AppResult<RgbImage>;
    fn encode_jpeg(&self, image: &RgbImage, quality: u8) -> AppResult<Vec<u8>>;
}

/// Fractions of the upright photo, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceBox {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct DetectedFace {
    pub area: FaceBox,
    pub score: f32,
    /// As the model gives it, of unit length. [`crate::faces::Embedding::telling`] makes it comparable.
    pub vector: Box<[f32; DIMENSIONS]>,
}

pub trait FaceAnalyzer: Send + Sync {
    /// Names and pinned versions, which stand for exact files. Vectors of different
    /// models do not compare.
    fn models(&self) -> String;
    fn analyze(&self, photo: &RgbImage) -> AppResult<Vec<DetectedFace>>;
}
