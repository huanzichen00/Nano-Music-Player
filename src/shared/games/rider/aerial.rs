use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Terrain {
    pub base: i32,
    pub landing: i32,
    pub gap: f32,
    pub width: f32,
    pub air: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Jump,
    Dive,
    Star,
}

impl Beat {
    pub fn action(&self, at: f32, dense: bool) -> Action {
        if !dense || !self.terrain.air {
            return Action::Star;
        }
        let Some(lift) = self
            .stars(dense)
            .filter(|&s| s <= self.time + if self.long() { 0.54 } else { 0.40 })
            .min_by(f32::total_cmp)
        else {
            return Action::Star;
        };
        if at == lift {
            Action::Jump
        } else if at > lift
            && at <= lift + 0.36
            && at > self.contact() + 0.06
            && !self.stars(dense).any(|s| s > lift && s < at)
        {
            Action::Dive
        } else {
            Action::Star
        }
    }
}

#[derive(Default)]
pub(super) struct Flight {
    pub ground: i32,
    pub gravity: f32,
    pub diving: bool,
    pub landing_at: Option<f32>,
    pub jumps: i32,
    pub dives: i32,
}

impl Rider {
    pub(super) fn gravity(&self) -> f32 {
        if self.flight.gravity > 0. {
            self.flight.gravity
        } else if self.held && self.vy > 0. {
            980.
        } else {
            1590.
        }
    }

    pub(super) fn perform(&mut self, head: Beat, at: f32) {
        if self.y <= 0. || self.flight.diving {
            return;
        }
        match head.action(at, self.dense) {
            Action::Jump if self.flight.gravity == 0. => {
                // Preserve the next head's input window, even for a late
                // rebound on a short flight. Height is relative to the deck.
                let remaining = (head.time + head.terrain.gap - self.time - 0.10).max(0.15);
                let height = self.y + (self.flight.ground - head.terrain.landing) as f32;
                self.vy = if head.long() { 300. } else { 365. };
                self.flight.gravity =
                    (2. * (height + self.vy * remaining) / remaining.powi(2)).max(1590.);
                self.flight.jumps += 1;
                self.feedback = "Double jump!";
            }
            Action::Dive => self.plunge(),
            _ => {}
        }
    }

    fn plunge(&mut self) {
        if self.y > 0. && self.jump_at.is_none() && !self.flight.diving {
            self.flight.diving = true;
            self.flight.dives += 1;
            self.vy = -820.;
            self.feedback = "Dive!";
            self.flash = self.time + 0.32;
        }
    }

    pub(super) fn dive(&mut self) {
        if !self.dense {
            return;
        }
        let Some(head) = self.active_head else {
            return;
        };
        if self.y <= 0. || self.jump_at.is_some() || self.flight.diving {
            return;
        }
        self.release();
        if head.stars(self.dense).any(|at| {
            head.action(at, self.dense) == Action::Dive && (at - self.time).abs() <= STAR_WINDOW
        }) {
            self.jump();
        }
        self.plunge();
    }

    pub(super) fn land(&mut self) {
        if self.flight.diving {
            self.flight.landing_at = Some(self.time);
        }
        self.flight.diving = false;
        self.flight.gravity = 0.;
        self.vy = 0.;
    }
}
