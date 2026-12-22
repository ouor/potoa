//! Coordinates to Korean place names, from data inside the app. Never online.

use std::path::Path;

use potoa_core::{
    AppError, AppResult,
    photo::Coordinates,
    ports::{PlaceLookup, PlaceNames},
};

/// Only [`Places::open`] makes one, so it always has its data.
pub struct Places {
    _private: (),
}

impl Places {
    pub fn open(_data: &Path) -> AppResult<Self> {
        Err(AppError::not_implemented("geo.open"))
    }
}

impl PlaceLookup for Places {
    fn lookup(&self, _: Coordinates) -> Option<PlaceNames> {
        todo!("implemented in core track C")
    }

    fn is_place(&self, _: &str) -> bool {
        todo!("implemented in core track C")
    }
}
