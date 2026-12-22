//! Coordinates to Korean place names, from data inside the app. Never online.
//!
//! Korea: the nearest settlement of GeoNames, which knows its city. Everywhere else: the
//! region of Natural Earth around the point, and the city of GeoNames that reaches it. The
//! data comes from `tools/build-places.py`.

mod cities;
mod korea;
mod names;
mod world;

use std::{collections::HashSet, fs, path::Path};

use cities::Cities;
use korea::Korea;
use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::Coordinates,
    ports::{PlaceLookup, PlaceNames},
};
use serde::Deserialize;
use world::{Region, World};

const KOREA: &str = "KR";
/// Photos are taken on piers, beaches and boats, just outside the simplified borders.
const NEAR_KM: f64 = 20.0;

pub struct Places {
    korea: Korea,
    world: World,
    cities: Cities,
    names: HashSet<String>,
}

#[derive(Deserialize)]
struct Data {
    korea: korea::Data,
    world: Vec<world::Region>,
    cities: cities::Data,
}

impl Places {
    pub fn open(data: &Path) -> AppResult<Self> {
        let bytes = fs::read(data).map_err(|e| AppError::io(&e))?;
        let data: Data = serde_json::from_slice(&bytes)
            .map_err(|_| AppError::new(ErrorCode::Internal, "place data is damaged"))?;
        let world = World::new(data.world);
        let cities = Cities::new(data.cities);
        Ok(Self {
            names: names::collect(&data.korea, &world, &cities),
            korea: Korea::new(data.korea),
            world,
            cities,
        })
    }
}

impl PlaceLookup for Places {
    fn lookup(&self, at: Coordinates) -> Option<PlaceNames> {
        let around = self.world.around(at);
        if around.is_none_or(|region| region.country == KOREA)
            && let Some(place) = self.korea.nearest(at, NEAR_KM)
        {
            return Some(place);
        }
        let region = around.or_else(|| self.world.nearest(at, NEAR_KM))?;
        // Some regions, like London, consist of several parts.
        let city = self.cities.around(at, |index| {
            let is_same = |other: &Region| (&other.country, &other.name) == (&region.country, &region.name);
            self.world.regions().get(index).is_some_and(is_same)
        });
        Some(PlaceNames {
            country_code: region.country.clone(),
            country: region.country_name.clone(),
            region: region.name.clone(),
            city: city.map(str::to_owned),
        })
    }

    fn is_place(&self, text: &str) -> bool {
        self.names.contains(text.trim())
    }
}

/// A point on the unit sphere. Distances between such points have no trouble with the
/// poles or the date line.
#[derive(Debug, Clone, Copy)]
struct Position([f64; 3]);

impl Position {
    fn new(at: Coordinates) -> Self {
        let (latitude, longitude) = (at.latitude.to_radians(), at.longitude.to_radians());
        Self([
            latitude.cos() * longitude.cos(),
            latitude.cos() * longitude.sin(),
            latitude.sin(),
        ])
    }

    /// Straight through the earth, which is the same as along the ground for short ways.
    fn km_to(self, other: Self) -> f64 {
        const EARTH_RADIUS_KM: f64 = 6371.0;
        let squares = self.0.iter().zip(other.0).map(|(a, b)| (a - b) * (a - b));
        squares.sum::<f64>().sqrt() * EARTH_RADIUS_KM
    }
}

/// The data has coordinates in whole ten-thousandths of a degree.
fn degrees(stored: i32) -> f64 {
    f64::from(stored) / 10_000.0
}
