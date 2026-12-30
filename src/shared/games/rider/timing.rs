use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Timing {
    pub ms: i32,
    recent: VecDeque<i32>,
    pub last: Option<i32>,
}

impl Timing {
    pub fn new(ms: i32) -> Self {
        Self {
            ms: ms.clamp(-250, 250),
            ..Self::default()
        }
    }

    pub fn record(&mut self, error: Option<f32>) {
        self.last = error
            .map(|d| (1000. * d).round() as i32)
            .filter(|d| d.abs() <= 160);
        if let Some(sample) = self.last {
            if self.recent.len() == 12 {
                self.recent.pop_front();
            }
            self.recent.push_back(sample);
        }
    }

    pub fn suggestion(&self) -> Option<i32> {
        // Only recommend a correction for a stable bias. A few isolated
        // misses, alternating early/late presses or a star tap must not tune it.
        if self.recent.len() < 8 {
            return None;
        }
        let mut errors: Vec<_> = self.recent.iter().copied().collect();
        errors.sort_unstable();
        let median = (errors[(errors.len() - 1) / 2] + errors[errors.len() / 2]) / 2;
        let consistent = errors
            .iter()
            .filter(|&&d| (d - median).abs() <= 25 && d.signum() == median.signum())
            .count();
        let target = (self.ms + ((median as f32 / 10.).round() as i32) * 10).clamp(-250, 250);
        (median.abs() >= 20 && consistent * 4 >= errors.len() * 3 && target != self.ms)
            .then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recommendations_require_a_consistent_bias_and_never_apply_themselves() {
        let mut t = Timing::new(10);
        for d in [-0.12, 0.051, 0.049, 0.052, 0.06, 0.055, 0.045] {
            t.record(Some(d));
        }
        t.record(None);
        assert_eq!(t.suggestion(), None);
        t.record(Some(0.05));
        assert_eq!(t.suggestion(), Some(60));
        assert_eq!(t.ms, 10);
        for d in [-0.09, 0.09].into_iter().cycle().take(12) {
            t.record(Some(d));
        }
        assert_eq!(t.suggestion(), None);
        for _ in 0..12 {
            t.record(Some(-0.06));
        }
        assert_eq!(t.suggestion(), Some(-50));
    }
}
