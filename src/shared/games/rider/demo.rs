//! Play the live chart through the same press/release path as a player.
use super::*;

#[derive(Default)]
pub(super) struct Demo {
    pub enabled: bool,
    pub used: bool,
    pub automatic_head: bool,
    pub release_at: Option<f32>,
}

enum Input {
    Press,
    Release,
}

impl Rider {
    pub(super) fn set_demo(&mut self, enabled: bool) {
        self.demo.enabled = enabled;
        self.demo.used |= enabled;
        if enabled && self.held {
            self.schedule_release();
        }
    }

    fn schedule_release(&mut self) {
        // Short notes and all bonus taps are instantaneous. A hold in
        // progress keeps its scheduled key-up even when handing back.
        if let Some(b) = self.active_head.filter(|b| b.long()) {
            let at = b.release.unwrap_or(b.time + 0.23);
            if at > self.time {
                self.demo.release_at = Some(at);
                return;
            }
        }
        self.release();
    }

    fn next_input(&self, target: f32) -> Option<(f32, Input)> {
        if let Some(at) = self.demo.release_at {
            return (at <= target).then_some((at, Input::Release));
        }
        if !self.demo.enabled {
            return None;
        }
        // Bonus runs end before the next head. Re-read the chart after
        // each input because FEVER may intensify an upcoming run.
        if let Some(b) = self.active_head
            && let Some(at) = b
                .stars(self.dense)
                .filter(|&at| at > self.time && self.collected.is_none_or(|last| at > last))
                .min_by(f32::total_cmp)
        {
            return (at <= target).then_some((at, Input::Press));
        }
        let delay = self.timing.ms as f32 / 1000.;
        let first = self.beats.partition_point(|b| b.time + delay <= self.time);
        self.beats[first..]
            .iter()
            .take_while(|b| b.time + delay <= target)
            .find(|b| b.height > 0 && b.time + delay >= self.start)
            .map(|b| (b.time + delay, Input::Press))
    }

    pub(super) fn play_until(&mut self, target: f32) {
        // Split a late frame at each actual input timestamp. Physics and
        // contact judgement still run between every pair of actions.
        while let Some((at, input)) = self.next_input(target) {
            self.simulate(at);
            match input {
                Input::Press => {
                    self.jump();
                    if self.held {
                        self.schedule_release();
                    }
                }
                Input::Release => self.release(),
            }
        }
        self.simulate(target);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{course, until};
    use super::*;

    #[test]
    fn complete_practice_in_both_modes_even_across_dropped_frames() {
        for dense in [true, false] {
            for ms in [-170, 0, 240] {
                let mut r = course();
                r.dense = dense;
                r.timing = timing::Timing::new(ms);
                r.set_demo(true);
                while r.time < r.duration {
                    r.advance((r.time + 0.79).min(r.duration));
                }
                let mut stars = 0;
                let mut jumps = 0;
                let mut dives = 0;
                for b in &r.beats {
                    for at in b.stars(dense) {
                        stars += 1;
                        match b.action(at, dense) {
                            aerial::Action::Jump => jumps += 1,
                            aerial::Action::Dive => dives += 1,
                            _ => {}
                        }
                    }
                }
                let holds = r.beats.iter().filter(|b| b.release.is_some()).count();
                assert_eq!(r.perfect, r.beats.len() as i32);
                assert_eq!(r.combo, r.perfect);
                assert_eq!(r.releases, holds as i32);
                assert_eq!(
                    (r.stars, r.flight.jumps, r.flight.dives),
                    (stars, jumps, dives)
                );
                assert!(r.fever_end.is_some());
                if dense {
                    assert!(jumps > 0 && dives > 0);
                } else {
                    assert_eq!((jumps, dives), (0, 0));
                    assert_eq!(
                        stars,
                        r.beats.iter().filter(|b| b.star.is_some()).count() as i32
                    );
                }
                assert!(!r.held && r.timing.last.is_none());
            }
        }
    }

    #[test]
    fn hand_back_mid_hold_finishes_the_release_and_stops_new_presses() {
        let mut r = course();
        until(&mut r, 11.9);
        r.set_demo(true);
        until(&mut r, 12.1);
        assert!(r.held);
        r.set_demo(false);
        until(&mut r, 12.6);
        assert!(!r.held && r.demo.used && r.timing.last.is_none());
        assert_eq!((r.releases, r.stars), (1, 0));
        until(&mut r, 13.9);
        assert_eq!(r.combo, 0);
        r.set_demo(true);
        until(&mut r, 15.7);
        assert_eq!((r.combo, r.releases, r.stars), (1, 2, 1));
    }
}
