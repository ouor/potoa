use potoa_core::photo::Coordinates;
use serde::Deserialize;

use crate::{Position, degrees};

#[derive(Deserialize)]
pub struct Region {
    pub country: String,
    pub country_name: String,
    /// `None` for a country without parts.
    pub name: Option<String>,
    /// Latitude and longitude of every corner, as difference to the corner before.
    rings: Vec<Vec<i32>>,
}

pub struct World {
    regions: Vec<Region>,
    borders: Vec<Border>,
}

/// One closed line. Holes are lines too: crossing them twice puts a point outside.
struct Border {
    region: usize,
    /// Latitude, longitude.
    corners: Vec<(f64, f64)>,
    south_west: (f64, f64),
    north_east: (f64, f64),
}

impl World {
    pub fn new(mut regions: Vec<Region>) -> Self {
        let mut borders = Vec::new();
        for (index, region) in regions.iter_mut().enumerate() {
            let rings = std::mem::take(&mut region.rings);
            borders.extend(rings.iter().map(|ring| Border::new(index, ring)));
        }
        Self { regions, borders }
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// The region that contains the point.
    pub fn around(&self, at: Coordinates) -> Option<&Region> {
        // The borders of one region follow each other.
        let same_region = |a: &Border, b: &Border| a.region == b.region;
        let borders = self
            .borders
            .chunk_by(same_region)
            .find(|borders| borders.iter().filter(|border| border.surrounds(at)).count() % 2 == 1)?;
        self.regions.get(borders.first()?.region)
    }

    /// The region with the nearest corner.
    pub fn nearest(&self, at: Coordinates, within_km: f64) -> Option<&Region> {
        let position = Position::new(at);
        let (km, region) = self
            .borders
            .iter()
            .filter(|border| border.is_near(at, within_km))
            .flat_map(|border| border.corners.iter().map(|corner| (corner, border.region)))
            .map(|((latitude, longitude), region)| {
                let corner = Coordinates {
                    latitude: *latitude,
                    longitude: *longitude,
                };
                (Position::new(corner).km_to(position), region)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        self.regions.get(region).filter(|_| km <= within_km)
    }
}

impl Border {
    fn new(region: usize, ring: &[i32]) -> Self {
        let (mut latitude, mut longitude) = (0, 0);
        let mut corners = Vec::with_capacity(ring.len() / 2);
        for [north, east] in ring.as_chunks::<2>().0 {
            latitude += north;
            longitude += east;
            corners.push((degrees(latitude), degrees(longitude)));
        }
        let edge = |pick: fn(f64, f64) -> f64, start: f64| {
            corners.iter().fold((start, start), |edge, corner| {
                (pick(edge.0, corner.0), pick(edge.1, corner.1))
            })
        };
        Self {
            region,
            south_west: edge(f64::min, f64::INFINITY),
            north_east: edge(f64::max, f64::NEG_INFINITY),
            corners,
        }
    }

    /// Whether a line to the east crosses the border an odd number of times.
    fn surrounds(&self, at: Coordinates) -> bool {
        let (y, x) = (at.latitude, at.longitude);
        if !self.box_contains(y, x, 0.0, 0.0) {
            return false;
        }
        let mut inside = false;
        for pair in self.corners.windows(2) {
            let ((ay, ax), (by, bx)) = (pair[0], pair[1]);
            if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
                inside = !inside;
            }
        }
        inside
    }

    /// A quick look at the box around the border. Close to the poles it is too generous.
    fn is_near(&self, at: Coordinates, km: f64) -> bool {
        const KM_PER_DEGREE: f64 = 111.0;
        let high = km / KM_PER_DEGREE;
        let wide = high / at.latitude.to_radians().cos().max(0.01);
        self.box_contains(at.latitude, at.longitude, high, wide)
    }

    fn box_contains(&self, y: f64, x: f64, high: f64, wide: f64) -> bool {
        (self.south_west.0 - high..=self.north_east.0 + high).contains(&y)
            && (self.south_west.1 - wide..=self.north_east.1 + wide).contains(&x)
    }
}
