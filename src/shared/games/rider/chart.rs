//! Estimate beats from energy onsets in 20 ms windows. Each segment uses
//! absolute audio time, so entering mid-song does not randomize a chart.
use rodio::Source;
use std::{path::Path, sync::mpsc::SyncSender, time::Duration};

pub(super) struct Beat {
    pub time: f32,
    pub height: i32,
    pub power: f32,
}
const HZ: usize = 50;
const SEGMENT: usize = HZ * 16;
pub(super) struct Section {
    pub beats: Vec<Beat>,
    pub until: f32,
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
    for part in first.. {
        let mut energy = Vec::with_capacity(SEGMENT);
        for i in 0..SEGMENT {
            let count = ((i + 1) * rate / HZ - i * rate / HZ) * channels;
            let mut sum = 0.;
            let mut read = 0;
            for s in samples.by_ref().take(count) {
                sum += s * s;
                read += 1;
            }
            if read == 0 {
                break;
            }
            energy.push((sum / read as f32).sqrt());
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

fn segment(energy: &[f32], part: usize) -> Vec<Beat> {
    let mut onsets = vec![0.];
    onsets.extend(energy.windows(2).map(|w| (w[1] - w[0]).max(0.)));
    let correlation = |lag: usize| {
        onsets
            .iter()
            .zip(onsets.iter().skip(lag))
            .map(|(a, b)| a * b)
            .sum::<f32>()
    };
    let mut period = 25;
    let mut best = 0.;
    for lag in 17..=40 {
        let score = correlation(lag) + 0.4 * correlation(2 * lag);
        if score > best {
            best = score;
            period = lag;
        }
    }
    let phase = (0..period)
        .max_by(|a, b| {
            let strength = |offset: usize| onsets.iter().skip(offset).step_by(period).sum::<f32>();
            strength(*a).total_cmp(&strength(*b))
        })
        .unwrap_or(0);
    let peak = energy.iter().copied().fold(0.001, f32::max);
    let mut beats = vec![];
    let mut last = -100;
    for i in (phase..energy.len()).step_by(period) {
        let power = energy[i..(i + 5).min(energy.len())]
            .iter()
            .copied()
            .fold(0., f32::max)
            / peak;
        let obstacle = i >= 32
            && i + 32 < energy.len()
            && i as i32 - last >= 52
            && (power > 0.35 || i as i32 - last > 92);
        if obstacle {
            last = i as i32;
        }
        beats.push(Beat {
            time: (part * SEGMENT + i) as f32 / HZ as f32,
            height: if obstacle {
                14 + (power * 28.) as i32
            } else {
                0
            },
            power,
        });
    }
    beats
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regular_attacks_align_and_leave_landing_room() {
        let mut e = vec![0.; SEGMENT];
        for i in (5..SEGMENT).step_by(25) {
            e[i] = 1.;
        }
        let beats = segment(&e, 0);
        assert_eq!(beats.len(), 32);
        assert!((beats[0].time - 0.1).abs() < 0.01);
        let jumps: Vec<_> = beats.iter().filter(|b| b.height > 0).collect();
        assert!(jumps.len() > 5);
        assert!(jumps.windows(2).all(|w| w[1].time - w[0].time >= 1.));
    }
}
