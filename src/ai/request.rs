use serde_json::Value;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

/// Adapter boundary for `crate::ai::DeepSeek::json`; test implementations remain offline.
pub trait JsonProvider {
    fn json(&self, system: &str, input: &Value) -> Result<Value, String>;
}

impl JsonProvider for crate::ai::DeepSeek {
    fn json(&self, system: &str, input: &Value) -> Result<Value, String> {
        crate::ai::DeepSeek::json(self, system, input)
    }
}

#[derive(Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Each feature owns its own limit. A permit stays with the worker until it exits.
pub(crate) struct RequestSlots(AtomicUsize);

impl RequestSlots {
    pub(crate) const fn new(max_in_flight: usize) -> Self {
        Self(AtomicUsize::new(max_in_flight))
    }

    #[allow(deprecated, reason = "try_update requires Rust 1.95, MSRV is 1.92")]
    pub(crate) fn try_acquire(&self) -> Option<RequestPermit<'_>> {
        self.0
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |available| {
                available.checked_sub(1)
            })
            .ok()
            .map(|_| RequestPermit(&self.0))
    }
}

pub struct RequestPermit<'a>(&'a AtomicUsize);

impl Drop for RequestPermit<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_limits_are_independent_and_return_slots_on_drop() {
        let first = RequestSlots::new(1);
        let second = RequestSlots::new(1);
        let permit = first.try_acquire().unwrap();
        assert!(first.try_acquire().is_none());
        assert!(second.try_acquire().is_some());
        drop(permit);
        assert!(first.try_acquire().is_some());
        assert!(RequestSlots::new(0).try_acquire().is_none());
    }
}
