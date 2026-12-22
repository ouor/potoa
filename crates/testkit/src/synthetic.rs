use potoa_core::file_name::Origin;

/// SplitMix64. Repeatable, so a failing seed can be run again.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// 0 to `below`, without `below`.
    pub fn next(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % below
    }
}

#[derive(Debug, Clone)]
pub struct SyntheticPhoto {
    pub hash: String,
    pub folder: String,
    pub file_name: String,
    pub origin: Origin,
    pub account: Option<String>,
    /// Local seconds since 1970. Most photos have none, like the real library.
    pub date: Option<i64>,
    pub ratio: f64,
}

pub fn library(photos: usize, seed: u64) -> Vec<SyntheticPhoto> {
    let mut rng = Rng::new(seed);
    (0..photos)
        .map(|index| {
            let dated = rng.next(4) == 0;
            let from_x = dated && rng.next(2) == 0;
            SyntheticPhoto {
                hash: format!("{index:064x}"),
                folder: format!("c:\\photos\\folder {:03}", rng.next(120)),
                file_name: format!("{:016x}.jpg", rng.next(u64::MAX)),
                origin: if from_x { Origin::X } else { Origin::Unknown },
                account: from_x.then(|| format!("account_{}", rng.next(200))),
                date: dated.then(|| 1_420_070_400 + rng.next(12 * 31_557_600) as i64),
                ratio: [0.75, 1.0, 1.333, 1.778][rng.next(4) as usize],
            }
        })
        .collect()
}
