//! What belongs to the decision model and has to be looked at again when it changes. The
//! files and versions are in `assets.json`, the pass scores in `potoa_core::tag`, and the
//! limits for the length of texts in `potoa_core::criteria`.

/// Raise when the shape of requests changes: old answers then count as outdated.
pub const PROMPT_VERSION: u32 = 1;
/// Long side of the photo in pixels.
pub const IMAGE_SIDE: u32 = 1024;
/// Tokens. The photo and one question have to fit in one batch.
pub const BATCH: &str = "2048";
/// Photos to ask about at the same time. The server answers one after the other, but
/// unpacks the next photo meanwhile. This changes neither the answers nor the memory.
pub const AT_ONCE: usize = 3;
/// Measured: 560 MB less than all layers, and each photo takes about 1.7 times as long.
/// The server's own `--fit` changes nothing for this model.
pub const LOW_MEMORY_LAYERS: &str = "8";
/// The time of one question compared with all nine: reading the photo takes most of it.
/// 160 and 186 ms in SPIKE.md.
pub const ALONE_PER_TOGETHER: f64 = 0.86;
