use super::Repeat;
use rand::seq::SliceRandom;

#[derive(Default, Debug)]
pub struct Queue {
    pub order: Vec<usize>,
    pub position: usize,
    // Pending requests immediately follow the cursor in both playback orders.
    pub(crate) pending_requests: usize,
    // Maps playback positions to original slots. Track IDs alone cannot
    // distinguish two occurrences of the same song. None means identity.
    original_slots: Option<Vec<usize>>,
}

impl Queue {
    pub fn set(&mut self, tracks: Vec<usize>, start: usize, shuffle: bool) {
        let slot = tracks.iter().position(|id| *id == start).unwrap_or(0);
        self.set_at(tracks, slot, shuffle);
    }

    /// Start at a specific occurrence, even if several slots have the same track ID.
    pub(crate) fn set_at(&mut self, tracks: Vec<usize>, slot: usize, shuffle: bool) {
        self.position = if slot < tracks.len() { slot } else { 0 };
        self.original_slots = None;
        self.pending_requests = 0;
        self.order = tracks;
        if shuffle {
            self.shuffle();
        }
    }

    /// `slots` must be a permutation of the indices in `canonical`.
    pub(crate) fn from_permutation(
        canonical: &[usize],
        slots: Vec<usize>,
        position: usize,
    ) -> Self {
        Self {
            order: slots.iter().map(|&slot| canonical[slot]).collect(),
            position,
            pending_requests: 0,
            original_slots: (!slots.iter().copied().eq(0..canonical.len())).then_some(slots),
        }
    }

    pub(crate) fn original_slots(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        (0..self.order.len()).map(|i| self.original_slots.as_ref().map_or(i, |slots| slots[i]))
    }

    pub(crate) fn canonical(&self) -> std::borrow::Cow<'_, [usize]> {
        let Some(slots) = &self.original_slots else {
            return self.order.as_slice().into();
        };
        let mut tracks = vec![0; self.order.len()];
        for (&slot, &track) in slots.iter().zip(&self.order) {
            tracks[slot] = track;
        }
        tracks.into()
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn append(&mut self, id: usize) {
        if let Some(slots) = &mut self.original_slots {
            slots.push(self.order.len());
        }
        self.order.push(id);
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn enqueue_request(&mut self, id: usize, play_next: bool) {
        if self.current().is_none() {
            return;
        }
        let offset = if play_next {
            1
        } else {
            1 + self.pending_requests
        };
        if let Some(slots) = &mut self.original_slots {
            let next = slots[self.position] + offset;
            for slot in slots.iter_mut() {
                if *slot >= next {
                    *slot += 1;
                }
            }
            slots.insert(self.position + offset, next);
        }
        self.order.insert(self.position + offset, id);
        self.pending_requests += 1;
    }

    // Cloud slots have unique IDs even when the same song occurs twice.
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn remove_other(&mut self, id: usize) -> bool {
        let Some(index) = self.order.iter().position(|v| *v == id) else {
            return false;
        };
        if index == self.position {
            return false;
        }
        self.order.remove(index);
        if let Some(slots) = &mut self.original_slots {
            let removed = slots.remove(index);
            for slot in slots {
                if *slot > removed {
                    *slot -= 1;
                }
            }
        }
        if index < self.position {
            self.position -= 1;
        } else if index - self.position <= self.pending_requests {
            self.pending_requests -= 1;
        }
        true
    }

    pub(crate) fn move_to(&mut self, position: usize) {
        // Jumping back or wrapping starts a new run of requests.
        self.pending_requests = if position < self.position {
            0
        } else {
            self.pending_requests
                .saturating_sub(position - self.position)
        };
        self.position = position;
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
        self.move_to(position);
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
        self.move_to(position);
        Some(id)
    }

    pub fn shuffle(&mut self) {
        if self.current().is_none() {
            return;
        }
        // Pin the current occurrence first so Repeat Off visits every remaining slot.
        let mut slots: Vec<_> = self.original_slots().collect();
        let pending = self.pending_requests;
        slots.rotate_left(self.position);
        slots[1 + pending..].shuffle(&mut rand::rng());
        *self = Self::from_permutation(&self.canonical(), slots, 0);
        self.pending_requests = pending;
    }

    pub fn unshuffle(&mut self) {
        if let Some(slots) = &self.original_slots {
            self.position = slots.get(self.position).copied().unwrap_or(0);
            self.order = self.canonical().into_owned();
            self.original_slots = None;
        }
    }
}

#[cfg(all(test, not(any(target_os = "ios", feature = "mobile"))))]
mod tests {
    use super::*;

    #[test]
    fn requests_play_fifo_with_play_next_first_then_resume_the_playlist() {
        let mut queue = Queue::default();
        queue.set(vec![1, 2, 3], 1, false);
        queue.enqueue_request(4, false);
        queue.enqueue_request(5, false);
        queue.enqueue_request(6, true);
        assert_eq!(queue.order, [1, 6, 4, 5, 2, 3]);
        assert_eq!(queue.advance(Repeat::Off, false), Some(6));
        assert!(queue.remove_other(4));
        queue.enqueue_request(7, false);
        assert_eq!(queue.order, [1, 6, 5, 7, 2, 3]);
        for id in [5, 7, 2, 3] {
            assert_eq!(queue.advance(Repeat::Off, false), Some(id));
        }
        assert_eq!(queue.pending_requests, 0);
    }

    #[test]
    fn shuffle_keeps_requests_together_in_both_orders() {
        let mut queue = Queue::from_permutation(&[1, 2, 3, 4], vec![3, 1, 0, 2], 1);
        queue.enqueue_request(5, false);
        queue.enqueue_request(6, false);
        queue.shuffle();
        assert_eq!(&queue.order[..3], &[2, 5, 6]);
        queue.enqueue_request(7, true);
        queue.unshuffle();
        assert_eq!(queue.order, [1, 2, 7, 5, 6, 3, 4]);
    }

    #[test]
    fn editing_a_shuffled_queue_updates_both_orders_and_the_cursor() {
        let mut queue = Queue::from_permutation(&[10, 20, 30, 40], vec![3, 1, 0, 2], 1);
        queue.enqueue_request(25, true);
        queue.append(50);
        assert!(queue.remove_other(40));
        assert!(queue.remove_other(30));
        assert!(!queue.remove_other(20));
        assert_eq!(queue.order, [20, 25, 10, 50]);
        assert_eq!(queue.current(), Some(20));
        queue.unshuffle();
        assert_eq!(queue.order, [10, 20, 25, 50]);
        assert_eq!(queue.position, 1);
    }
}
