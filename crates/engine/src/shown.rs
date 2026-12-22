//! What a preview showed, until it is carried out.

use std::sync::{Mutex, MutexGuard, PoisonError};

use potoa_core::{AppError, AppResult, ErrorCode};

/// The last preview of one kind. Only one is on the screen at a time, and only that one can
/// be carried out: any other number is `Stale`. A number is never given twice, so a late
/// click cannot start what came after it.
pub(crate) struct LastShown<T>(Mutex<State<T>>);

struct State<T> {
    last_id: u32,
    shown: Option<(u32, T)>,
}

impl<T> Default for LastShown<T> {
    fn default() -> Self {
        Self(Mutex::new(State {
            last_id: 0,
            shown: None,
        }))
    }
}

impl<T> LastShown<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the one before. Returns the number of this one.
    pub fn put(&self, shown: T) -> u32 {
        let mut state = self.lock();
        state.last_id += 1;
        let id = state.last_id;
        state.shown = Some((id, shown));
        id
    }

    /// Takes it out, so that a second click does not start it a second time.
    pub fn take(&self, id: u32) -> AppResult<T> {
        let taken = self.lock().shown.take_if(|(shown, _)| *shown == id);
        let stale = || AppError::new(ErrorCode::Stale, "not the last preview");
        taken.map(|(_, shown)| shown).ok_or_else(stale)
    }

    /// It could not be started, and can be tried again unless there is a newer one.
    pub fn put_back(&self, id: u32, shown: T) {
        let mut state = self.lock();
        if state.last_id == id {
            state.shown = Some((id, shown));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_preview_can_be_taken_and_only_once() {
        let last = LastShown::default();
        let first = last.put("first");
        assert_eq!(last.take(first).unwrap(), "first");
        assert_eq!(last.take(first).unwrap_err().code, ErrorCode::Stale);
        // A late second click on the first one.
        let second = last.put("second");
        assert_eq!(last.take(first).unwrap_err().code, ErrorCode::Stale);
        // The first one failed only now.
        last.put_back(first, "first");
        assert_eq!(last.take(second).unwrap(), "second");
        last.put_back(second, "second");
        assert_eq!(last.take(second).unwrap(), "second");
    }
}
