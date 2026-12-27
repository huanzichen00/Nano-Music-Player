use super::Repeat;
use rand::seq::SliceRandom;

#[derive(Default, Debug)]
pub struct Queue {
    pub order: Vec<usize>,
    pub position: usize,
    canonical_order: Vec<usize>,
}

impl Queue {
    pub fn set(&mut self, tracks: Vec<usize>, start: usize, shuffle: bool) {
        let slot = tracks.iter().position(|id| *id == start).unwrap_or(0);
        self.set_at(tracks, slot, shuffle);
    }

    /// Start at a specific occurrence, even if several slots have the same track ID.
    pub(crate) fn set_at(&mut self, tracks: Vec<usize>, slot: usize, shuffle: bool) {
        self.position = if slot < tracks.len() { slot } else { 0 };
        self.canonical_order = tracks.clone();
        self.order = tracks;
        if shuffle {
            self.shuffle();
        }
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn canonical(&self) -> &[usize] {
        &self.canonical_order
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn append(&mut self, id: usize) {
        self.canonical_order.push(id);
        self.order.push(id);
    }

    // Cloud slots have unique IDs even when the same song occurs twice.
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn insert_after_current(&mut self, id: usize) {
        let Some(current) = self.current() else {
            return;
        };
        let Some(index) = self.canonical_order.iter().position(|v| *v == current) else {
            return;
        };
        self.canonical_order.insert(index + 1, id);
        self.order.insert(self.position + 1, id);
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn remove_other(&mut self, id: usize) -> bool {
        let Some(index) = self.order.iter().position(|v| *v == id) else {
            return false;
        };
        if index == self.position {
            return false;
        }
        self.order.remove(index);
        self.canonical_order.retain(|v| *v != id);
        if index < self.position {
            self.position -= 1;
        }
        true
    }

    pub fn current(&self) -> Option<usize> {
        self.order.get(self.position).copied()
    }

    /// Resolve a queue slot without moving the cursor, including repeated track IDs.
    pub(crate) fn next_slot(
        &self,
        repeat: Repeat,
        manual: bool,
        available: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        let current = self.current()?;
        if !manual && repeat == Repeat::One {
            return available(current).then_some((self.position, current));
        }
        let start = self.position + 1;
        let wrap = if manual || repeat == Repeat::All {
            start
        } else {
            0
        };
        (start..self.order.len())
            .chain(0..wrap)
            .map(|slot| (slot, self.order[slot]))
            .find(|&(_, id)| available(id))
    }

    pub fn advance(&mut self, repeat: Repeat, manual: bool) -> Option<usize> {
        let (position, id) = self.next_slot(repeat, manual, |_| true)?;
        self.position = position;
        Some(id)
    }

    pub(crate) fn previous_slot(
        &self,
        available: impl Fn(usize) -> bool,
    ) -> Option<(usize, usize)> {
        self.current()?;
        (0..self.position)
            .rev()
            .chain((self.position..self.order.len()).rev())
            .map(|slot| (slot, self.order[slot]))
            .find(|&(_, id)| available(id))
    }

    pub fn previous(&mut self) -> Option<usize> {
        let (position, id) = self.previous_slot(|_| true)?;
        self.position = position;
        Some(id)
    }

    pub fn shuffle(&mut self) {
        let current = self.current();
        self.order = self.canonical_order.clone();
        self.order.shuffle(&mut rand::rng());
        if let Some(current) = current {
            self.position = self.order.iter().position(|id| *id == current).unwrap_or(0);
            // Start the shuffled run with the selected song so Repeat Off still visits every song.
            self.order.rotate_left(self.position);
            self.position = 0;
        }
    }

    pub fn unshuffle(&mut self) {
        let current = self.current();
        self.order = self.canonical_order.clone();
        if let Some(current) = current {
            self.position = self.order.iter().position(|id| *id == current).unwrap_or(0);
        }
    }
}
