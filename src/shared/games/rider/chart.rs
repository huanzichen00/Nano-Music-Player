//! Chart actual attacks in 20 ms windows. Sections use absolute audio time,
//! so joining mid-song produces the same jumps as starting at the beginning.
use rodio::Source;
use std::{path::Path, sync::mpsc::SyncSender, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Beat {
    pub time: f32,
    pub height: i32,
    pub power: f32,
    // Optional second input on an actual offbeat during this jump.
    pub star: Option<f32>,
}
impl Beat {
    pub fn long(self) -> bool {
        self.height >= 60
    }
    // The cue crosses the input ring on the attack. The wall follows when
    // the corresponding jump should be near its apex.
    pub fn contact(self) -> f32 {
        self.time + if self.long() { 0.36 } else { 0.26 }
    }
}

const HZ: usize = 50;
const SEGMENT: usize = HZ * 16;
pub(super) struct Section {
    pub beats: Vec<Beat>,
    pub until: f32,
}

#[derive(Default, Clone, Copy)]
struct Energy {
    low: f32,
    high: f32,
}

pub(super) fn analyze(path: &Path, position: f32, tx: SyncSender<Section>) -> Option<()> {
    let mut samples = crate::audio::engine::analysis_source(path).ok()?;
    let rate = samples.sample_rate() as usize;
    let channels = samples.channels() as usize;
    let first = position as usize / (SEGMENT / HZ);
    if first > 0 {
        samples
            .try_seek(Duration::from_secs((first * (SEGMENT / HZ)) as u64))
            .ok()?;
    }
    // Split out the kick/bass envelope so a cymbal and a kick of similar
    // volume can ask for different inputs. Keep stereo channels independent.
    let mix = 1. - (-std::f32::consts::TAU * 160. / rate as f32).exp();
    for part in first.. {
        let mut bass = vec![0.; channels];
        let mut energy = Vec::with_capacity(SEGMENT);
        for i in 0..SEGMENT {
            let count = ((i + 1) * rate / HZ - i * rate / HZ) * channels;
            let mut level = Energy::default();
            let mut read = 0;
            for s in samples.by_ref().take(count) {
                let low = &mut bass[read % channels];
                *low += mix * (s - *low);
                level.low += *low * *low;
                level.high += (s - *low).powi(2);
                read += 1;
            }
            if read == 0 {
                break;
            }
            energy.push(Energy {
                low: (level.low / read as f32).sqrt(),
                high: (level.high / read as f32).sqrt(),
            });
        }
        if energy.is_empty() {
            break;
        }
        let until = (part * SEGMENT + energy.len()) as f32 / HZ as f32;
        tx.send(Section {
            beats: segment(&energy, part),
            until,
        })
        .ok()?;
        if energy.len() < SEGMENT {
            break;
        }
    }
    Some(())
}

fn segment(energy: &[Energy], part: usize) -> Vec<Beat> {
    let mut attacks = Vec::with_capacity(energy.len());
    let mut base = Energy::default();
    for e in energy {
        let bass = (e.low - base.low).max(0.);
        let treble = (e.high - base.high).max(0.);
        attacks.push((bass + treble, bass));
        base.low += 0.45 * (e.low - base.low);
        base.high += 0.45 * (e.high - base.high);
    }
    let peak = attacks.iter().map(|a| a.0).fold(0.001, f32::max);
    let mut beats = Vec::new();
    let mut ready = 24;
    for (i, &(rise, bass)) in attacks.iter().enumerate() {
        if rise < peak * 0.055
            || (i > 0 && rise <= attacks[i - 1].0)
            || attacks[i + 1..(i + 5).min(attacks.len())]
                .iter()
                .any(|a| a.0 > rise)
        {
            continue;
        }
        let local = &attacks[i.saturating_sub(HZ)..(i + HZ).min(attacks.len())];
        let strongest = local.iter().map(|a| a.0).fold(0., f32::max);
        let mean = local.iter().map(|a| a.0).sum::<f32>() / local.len() as f32;
        let power = (rise / strongest).sqrt();
        // Leave room for landing. Prefer a nearby stronger accent over
        // filling the first open slot with a weak off-beat.
        let mut height = 0;
        if i >= ready
            && i + 24 < energy.len()
            && rise >= (mean * 1.6).max(strongest * 0.29).max(peak * 0.12)
            && !attacks[i + 1..(i + 16).min(attacks.len())]
                .iter()
                .any(|a| a.0 > rise * 1.32)
        {
            let long = bass > rise * 0.55 && rise >= strongest * 0.72;
            height = if long { 65 } else { 14 + (power * 18.) as i32 };
            ready = i + if long { 46 } else { 33 };
        }
        beats.push(Beat {
            time: (part * SEGMENT + i) as f32 / HZ as f32,
            height,
            power,
            star: None,
        });
    }
    // Select a secondary attack after wall contact and before landing.
    // The longer flight over a bass wall can cover a slower offbeat.
    for i in 0..beats.len() {
        let beat = beats[i];
        if beat.height == 0 {
            continue;
        }
        let (early, late) = if beat.long() {
            (0.45, 0.61)
        } else {
            (0.34, 0.43)
        };
        beats[i].star = beats[i + 1..]
            .iter()
            .take_while(|b| b.time <= beat.time + late)
            .filter(|b| b.time >= beat.time + early && b.power >= 0.65)
            .max_by(|a, b| a.power.total_cmp(&b.power))
            .map(|b| b.time);
    }
    beats
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jumps(e: &[Energy], part: usize) -> Vec<Beat> {
        segment(e, part)
            .into_iter()
            .filter(|b| b.height > 0)
            .collect()
    }
    #[test]
    fn bonus_stars_follow_secondary_attacks_inside_the_flight() {
        let mut e = vec![Energy::default(); SEGMENT];
        e[50].high = 1.;
        e[68].high = 0.85;
        e[100].low = 1.;
        e[125].high = 0.9;
        e[150].high = 1.;
        e[169].high = 0.12;
        let run = jumps(&e, 0);
        assert_eq!(run.len(), 3);
        assert_eq!(run[0].star, Some(1.36));
        assert_eq!(run[1].star, Some(2.5));
        assert_eq!(run[2].star, None);
        assert!(run.iter().all(|b| b.star.is_none_or(|s| s > b.contact())));
    }

    #[test]
    fn silence_rests_and_accent_changes_move_jumps_at_the_same_tempo() {
        let mut e = vec![Energy::default(); SEGMENT];
        assert!(segment(&e, 0).is_empty());
        for i in (30..SEGMENT).step_by(25) {
            e[i].high = if i % 50 == 30 { 1. } else { 0.18 };
        }
        let short = jumps(&e, 0);
        assert_eq!(short.len(), 15);
        assert!(short.iter().all(|b| !b.long()));
        for i in (30..SEGMENT).step_by(25) {
            e[i] = Energy {
                low: if i % 50 == 30 { 0.18 } else { 1. },
                high: 0.,
            };
        }
        let bass = jumps(&e, 0);
        assert_eq!(bass.len(), short.len());
        assert!(bass.iter().all(|b| b.long()));
        for (a, b) in short.iter().zip(&bass) {
            assert!((b.time - a.time - 0.5).abs() < 0.001);
        }
        assert_eq!(jumps(&e, 0), bass);
    }

    #[test]
    fn sparse_and_dense_passages_keep_their_rhythm_and_allow_landing() {
        let mut e = vec![Energy::default(); SEGMENT];
        for i in [
            40, 141, 260, 400, 433, 470, 507, 543, 577, 612, 650, 688, 727, 761,
        ] {
            e[i].high = 1.;
        }
        e[507] = Energy { low: 1., high: 0. };
        let run = jumps(&e, 2);
        assert_eq!(run.len(), 13);
        assert_eq!(run[0].time, 32.8);
        assert_eq!(run.iter().filter(|b| b.time < 40.).count(), 3);
        assert!(
            run.windows(2)
                .all(|w| w[1].time - w[0].time >= if w[0].long() { 0.91 } else { 0.65 })
        );
    }
}
