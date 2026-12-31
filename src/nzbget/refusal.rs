//! What NZBGet refused last, so that nothing presents it again by itself.

use std::hash::{BuildHasher as _, Hash, RandomState};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The account NZBGet refused last, held as a hash under a key of this process.
#[derive(Default)]
pub(super) struct Refusal {
    hashing: RandomState,
    last: Mutex<Option<u64>>,
}

impl Refusal {
    fn held(&self) -> MutexGuard<'_, Option<u64>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// NZBGet refused `presented`.
    pub(super) fn keep(&self, presented: impl Hash) {
        *self.held() = Some(self.hashing.hash_one(presented));
    }

    /// NZBGet took what was presented to it.
    pub(super) fn forget(&self) {
        *self.held() = None;
    }

    /// Whether `presented` is what NZBGet refused last.
    pub(super) fn is(&self, presented: impl Hash) -> bool {
        *self.held() == Some(self.hashing.hash_one(presented))
    }
}
