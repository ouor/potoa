use potoa_core::photo::Coordinates;
use serde::Deserialize;

use crate::{Position, degrees};

/// As in `reach_of` of the script that makes the data.
const LARGEST_REACH_KM: f64 = 40.0;
/// About 100,000 people.
const LARGE_CITY_KM: f64 = 10.9;

#[derive(Deserialize)]
pub struct Data {
    names: Vec<String>,
    /// Latitude, longitude, index of the region, reach in hundreds of metres and index of
    /// the name, again and again, sorted by latitude.
    points: Vec<i32>,
}

/// Cities outside Korea.
pub struct Cities {
    names: Vec<String>,
    cities: Vec<City>,
}

struct City {
    latitude: f64,
    position: Position,
    region: usize,
    reach_km: f64,
    /// `None`: no Korean name is known.
    name: Option<usize>,
}

impl Cities {
    pub fn new(data: Data) -> Self {
        let city = |stored: &[i32; 5]| {
            let at = Coordinates {
                latitude: degrees(stored[0]),
                longitude: degrees(stored[1]),
            };
            City {
                latitude: at.latitude,
                position: Position::new(at),
                region: stored[2] as usize,
                reach_km: f64::from(stored[3]) / 10.0,
                name: usize::try_from(stored[4]).ok(),
            }
        };
        Self {
            cities: data.points.as_chunks::<5>().0.iter().map(city).collect(),
            names: data.names,
        }
    }

    /// The city a point belongs to. Large cities reach further than small ones.
    pub fn around(&self, at: Coordinates, is_same_region: impl Fn(usize) -> bool) -> Option<&str> {
        const KM_PER_DEGREE: f64 = 111.0;
        let strip = LARGEST_REACH_KM / KM_PER_DEGREE;
        let start = self
            .cities
            .partition_point(|city| city.latitude < at.latitude - strip);
        let position = Position::new(at);
        let (_, city) = self.cities[start..]
            .iter()
            .take_while(|city| city.latitude <= at.latitude + strip)
            .map(|city| (city.position.km_to(position) / city.reach_km, city))
            .filter(|(share, city)| *share <= 1.0 && is_same_region(city.region))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        self.names.get(city.name?).map(String::as_str)
    }

    /// Names that a request may mean without saying more.
    pub fn large(&self) -> impl Iterator<Item = &str> {
        let large = self.cities.iter().filter(|city| city.reach_km >= LARGE_CITY_KM);
        large.filter_map(|city| self.names.get(city.name?).map(String::as_str))
    }
}
