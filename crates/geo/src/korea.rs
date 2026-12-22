use potoa_core::{photo::Coordinates, ports::PlaceNames};
use serde::Deserialize;

use crate::{KOREA, Position, degrees};

#[derive(Deserialize)]
pub struct Data {
    pub areas: Vec<Area>,
    /// Latitude, longitude and index of the area, again and again, sorted by latitude.
    points: Vec<i32>,
}

#[derive(Clone, Deserialize)]
pub struct Area {
    pub region: String,
    pub city: Option<String>,
}

pub struct Korea {
    areas: Vec<Area>,
    settlements: Vec<Settlement>,
}

struct Settlement {
    latitude: f64,
    position: Position,
    area: usize,
}

impl Korea {
    pub fn new(data: Data) -> Self {
        let settlement = |stored: &[i32; 3]| {
            let at = Coordinates {
                latitude: degrees(stored[0]),
                longitude: degrees(stored[1]),
            };
            Settlement {
                latitude: at.latitude,
                position: Position::new(at),
                area: stored[2] as usize,
            }
        };
        Self {
            settlements: data.points.as_chunks::<3>().0.iter().map(settlement).collect(),
            areas: data.areas,
        }
    }

    /// The city of the nearest settlement. Only a strip of latitudes can hold it.
    pub fn nearest(&self, at: Coordinates, within_km: f64) -> Option<PlaceNames> {
        const KM_PER_DEGREE: f64 = 111.0;
        let strip = within_km / KM_PER_DEGREE;
        let start = self
            .settlements
            .partition_point(|settlement| settlement.latitude < at.latitude - strip);
        let position = Position::new(at);
        let (km, area) = self.settlements[start..]
            .iter()
            .take_while(|settlement| settlement.latitude <= at.latitude + strip)
            .map(|settlement| (settlement.position.km_to(position), settlement.area))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let area = self.areas.get(area).filter(|_| km <= within_km)?;
        Some(PlaceNames {
            country_code: KOREA.to_owned(),
            country: "대한민국".to_owned(),
            region: Some(area.region.clone()),
            city: area.city.clone(),
        })
    }
}
