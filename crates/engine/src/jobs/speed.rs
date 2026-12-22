use std::time::Duration;

/// Photos to time before a speed counts, and at most how far the average looks back.
const FROM: u32 = 20;
const WINDOW: u32 = 200;

/// Milliseconds per photo: the average of this run once it is long enough, before that
/// what an earlier run measured.
pub(super) struct Speed {
    before: Option<f64>,
    photos: u32,
    average: f64,
}

impl Speed {
    pub fn new(before: Option<f64>) -> Self {
        Self {
            before,
            photos: 0,
            average: 0.0,
        }
    }

    pub fn add(&mut self, took: Duration) {
        self.photos += 1;
        let weight = f64::from(self.photos.min(WINDOW));
        self.average += (took.as_secs_f64() * 1000.0 - self.average) / weight;
    }

    pub fn measured(&self) -> Option<f64> {
        if self.photos >= FROM {
            Some(self.average)
        } else {
            self.before
        }
    }

    /// For small libraries: better a few photos than nothing.
    pub fn any(&self) -> Option<f64> {
        self.measured().or((self.photos > 0).then_some(self.average))
    }
}
