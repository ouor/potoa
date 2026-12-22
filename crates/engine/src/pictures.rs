//! The only way image data reaches the UI: small JPEGs by id, through the photo protocol.

use std::str::FromStr;

use potoa_core::{
    AppError, AppResult,
    ids::{FaceId, PhotoId},
};

use crate::Engine;

/// The path of `http://photo.localhost/<path>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// Long side 320, for grids. Cached on disk.
    Tile(PhotoId),
    /// Long side 2048, for the detail view.
    Full(PhotoId),
    /// The area of one face, 160 square.
    Face(FaceId),
}

impl FromStr for Picture {
    type Err = AppError;

    fn from_str(path: &str) -> AppResult<Self> {
        let parsed = path.split_once('/').and_then(|(kind, id)| {
            let id = id.parse().ok()?;
            match kind {
                "tile" => Some(Self::Tile(PhotoId(id))),
                "full" => Some(Self::Full(PhotoId(id))),
                "face" => Some(Self::Face(FaceId(id))),
                _ => None,
            }
        });
        parsed.ok_or_else(|| AppError::invalid("path", "unknown picture"))
    }
}

impl Engine {
    /// JPEG bytes. Works for a disconnected folder as long as the tile is cached.
    pub fn get_picture(&self, _picture: Picture) -> AppResult<Vec<u8>> {
        Err(AppError::not_implemented("pictures.get_picture"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_kind_and_an_id_are_accepted() {
        assert_eq!("tile/7".parse(), Ok(Picture::Tile(PhotoId(7))));
        for path in [
            "",
            "tile",
            "tile/",
            "tile/-1",
            "tile/1/2",
            "file/1",
            "tile/..%2f1",
            "tile/C:\\a.jpg",
        ] {
            assert!(path.parse::<Picture>().is_err(), "{path}");
        }
    }
}
