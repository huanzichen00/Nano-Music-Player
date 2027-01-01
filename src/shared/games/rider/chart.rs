//! Chart actual attacks in 20 ms windows. Sections use absolute audio time,
//! so joining mid-song produces the same jumps as starting at the beginning.
use rodio::Source;
use std::{path::Path, sync::mpsc::SyncSender, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Beat {
    pub time: f32,
    pub height: i32,
    pub power: f32,
    // Optional release cue on the same audio timeline as the head and star.
    pub release: Option<f32>,
    // Optional second input on an actual offbeat during this jump.
    pub star: Option<f32>,
    pub period: Option<f32>,
    pub terrain: super::aerial::Terrain,
    pub surge: bool,
    pub extra: [Option<f32>; 8],
}
impl Beat {
    pub fn delayed(mut self, ms: i32) -> Self {
        let delay = ms as f32 / 1000.;
        self.time += delay;
        self.release = self.release.map(|s| s + delay);
        self.star = self.star.map(|s| s + delay);
        for at in self.extra.iter_mut().flatten() {
            *at += delay;
        }
        self
    }
    pub fn stars(&self, dense: bool) -> impl Iterator<Item = f32> + '_ {
        self.star.into_iter().chain(
            self.extra
                .iter()
                .copied()
                .take(if dense { self.extra.len() } else { 0 })
                .flatten(),
        )
    }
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
    mid: f32,
    high: f32,
    onset: f32,
}

pub(super) fn analyze(path: &Path, position: f32, tx: SyncSender<Section>) -> Option<()> {
    let mut samples = crate::audio::engine::analysis_source(path).ok()?;
    let rate = samples.sample_rate() as usize;
    let channels = samples.channels() as usize;
    let first = position as usize / (SEGMENT / HZ);
    // Context is decoded once, then carried across section boundaries. It
    // covers the pulse window, phase comparison and next landing.
    const CONTEXT: usize = 6 * HZ;
    let mut origin = (first * SEGMENT).saturating_sub(CONTEXT);
    if origin > 0 {
        samples
            .try_seek(Duration::from_secs((origin / HZ) as u64))
            .ok()?;
    }
    // Track drums, midrange and bright transients separately so an attack
    // remains visible when another instrument fades at the same time.
    let coefficient = |hz: f32| 1. - (-std::f32::consts::TAU * hz / rate as f32).exp();
    let (low_mix, mid_mix) = (coefficient(160.), coefficient(2400.));
    let mut previous_level = 0.;
    let mut previous_attack = (0., 0usize);
    let mut filters = vec![(0., 0.); channels];
    let mut energy = Vec::with_capacity(SEGMENT + 2 * CONTEXT);
    let mut ready = 24;
    for part in first.. {
        let start = part * SEGMENT;
        let offset = start - origin;
        while energy.len() < offset + SEGMENT + CONTEXT {
            let i = (origin + energy.len()) % HZ;
            let count = ((i + 1) * rate / HZ - i * rate / HZ) * channels;
            let mut level = Energy::default();
            // Keep the pulse analysis at 50 Hz but localize sharp attacks
            // within a frame using ten short, channel-aligned RMS slices.
            let mut rises = [0f32; 10];
            let mut slice = 0;
            let mut sum = 0.;
            let boundary = |n: usize| (count / channels * n / 10) * channels;
            let mut next = boundary(1);
            let mut read = 0;
            for s in samples.by_ref().take(count) {
                let (low, mid) = &mut filters[read % channels];
                *low += low_mix * (s - *low);
                *mid += mid_mix * (s - *mid);
                level.low += *low * *low;
                level.mid += (*mid - *low).powi(2);
                level.high += (s - *mid).powi(2);
                read += 1;
                sum += s * s;
                if read == next {
                    let rms = (sum / (read - boundary(slice)) as f32).sqrt();
                    rises[slice] = (rms - previous_level).max(0.);
                    previous_level = rms;
                    sum = 0.;
                    slice += 1;
                    next = boundary(slice + 1);
                }
            }
            if read == 0 {
                break;
            }
            let peak = rises.iter().copied().fold(0., f32::max);
            let first_rise = rises.iter().position(|&r| r >= 0.6 * peak).unwrap_or(0);
            // A bass hit starting in the last 8 ms can peak in the next
            // frame. Look back one raw frame, never chain corrections.
            let onset = if previous_attack.1 >= 6 && previous_attack.0 > 0.65 * peak {
                (previous_attack.1 as f32 - 10.) * 0.002
            } else {
                first_rise as f32 * 0.002
            };
            previous_attack = (peak, first_rise);
            energy.push(Energy {
                onset,
                low: (level.low / read as f32).sqrt(),
                mid: (level.mid / read as f32).sqrt(),
                high: (level.high / read as f32).sqrt(),
            });
        }
        if energy.len() <= offset {
            break;
        }
        let end = (offset + SEGMENT).min(energy.len());
        let until = (origin + end) as f32 / HZ as f32;
        let beats = segment(&energy, origin, offset..end, &mut ready);
        tx.send(Section { beats, until }).ok()?;
        if energy.len() == end {
            break;
        }
        energy.drain(..end - CONTEXT);
        origin += end - CONTEXT;
    }
    Some(())
}

// Find a shared pulse for a short passage. Otherwise two equally regular
// instruments (e.g. kick and offbeat hats) can each win on alternate jumps.
// Fit fractional periods to real attacks, then keep their original times.
#[derive(Clone, Copy)]
struct Pulse {
    anchor: f32,
    period: f32,
}

impl Pulse {
    fn distance(self, i: usize) -> f32 {
        let delta = i as f32 - self.anchor;
        (delta - (delta / self.period).round() * self.period).abs()
    }

    fn agrees(self, other: Self) -> bool {
        (self.period - other.period).abs() <= 1.
            && self.distance(other.anchor as usize) <= 2.5
            && other.distance(self.anchor as usize) <= 2.5
    }

    fn track(weights: &[f32]) -> Vec<Option<Self>> {
        let raw: Vec<_> = (0..weights.len())
            .step_by(HZ)
            .map(|i| Self::detect(weights, i + HZ / 2))
            .collect();
        let mut pulses = raw.clone();
        // Bridge a one- or two-second fill only if the beats on both
        // sides agree in tempo AND phase. Read raw estimates so a
        // correction cannot propagate through an actual tempo change.
        for width in 1..=2 {
            for (i, group) in raw.windows(width + 2).enumerate() {
                if let (Some(left), Some(right)) = (group[0], group[width + 1])
                    && left.agrees(right)
                    && group[1..=width]
                        .iter()
                        .all(|p| p.is_none_or(|p| !p.agrees(left) && !p.agrees(right)))
                {
                    pulses[i + 1..=i + width].fill(Some(left));
                }
            }
        }
        pulses
    }

    fn detect(weights: &[f32], center: usize) -> Option<Self> {
        // At the start and end keep the full six seconds of evidence when
        // possible. A truncated window can make a single fill win the phase.
        let end = (center + 3 * HZ).max(6 * HZ).min(weights.len());
        let start = end.saturating_sub(6 * HZ);
        let mut best = None;
        let mut best_score = 0.;
        for anchor in center.saturating_sub(45)..(center + 46).min(end) {
            if weights[anchor] == 0. {
                continue;
            }
            // 67–188 BPM at 50 analysis frames/s. Score the whole train,
            // including missing beats, instead of a separate tempo per note.
            for quarter_frames in 64..=180 {
                let pulse = Self {
                    anchor: anchor as f32,
                    period: quarter_frames as f32 * 0.25,
                };
                let mut t = pulse.anchor
                    - ((pulse.anchor - start as f32) / pulse.period).floor() * pulse.period;
                let (mut total, mut hits, mut sum) = (0, 0, 0.);
                while t < end as f32 {
                    let i = t.round() as usize;
                    let mut strength: f32 = 0.;
                    for j in i.saturating_sub(2)..(i + 3).min(end) {
                        let d = (t - j as f32).abs();
                        strength = strength.max(weights[j] * (1. - 0.22 * d));
                    }
                    total += 1;
                    hits += i32::from(strength > 0.16);
                    sum += strength;
                    t += pulse.period;
                }
                if hits < 4 || hits * 10 < total * 6 {
                    continue;
                }
                // Reward coverage without letting twice as many weak
                // subdivisions beat the stronger, slower pulse by count.
                let score = sum / total as f32 * (hits as f32).powf(0.30);
                if score > best_score {
                    best_score = score;
                    best = Some(pulse);
                }
            }
        }
        best
    }
}

// Score support from neighbouring pulses at 67–188 BPM. A 20 ms tolerance
// accommodates swing and quantization. Never move an onset to a synthetic grid.
fn pulse_support(peaks: &[f32], i: usize) -> f32 {
    let near = |center: isize| {
        (-1..=1)
            .map(|d| peaks.get((center + d) as usize).copied().unwrap_or(0.))
            .fold(0., f32::max)
    };
    (16..=45)
        .map(|lag| {
            let mut support = 0.;
            for n in 1..=3 {
                support += near(i as isize - lag * n) + near(i as isize + lag * n);
            }
            support / 6.
        })
        .fold(0., f32::max)
}

// Estimate chorus-like passages, not song labels. Compare sustained
// broadband levels with the quieter, non-silent seconds nearby. Require
// recurring beats plus a sustained lift, so a single crash cannot trigger it.
fn high_energy(energy: &[Energy], peaks: &[f32], pulses: &[Option<Pulse>]) -> Vec<bool> {
    let levels: Vec<_> = energy
        .chunks(HZ)
        .map(|second| second.iter().map(|e| e.low + e.mid + e.high).sum::<f32>() / HZ as f32)
        .collect();
    let mut reference: Vec<_> = levels.iter().copied().filter(|&v| v > 0.00025).collect();
    if reference.len() < 6 {
        return vec![false; levels.len()];
    }
    reference.sort_unstable_by(f32::total_cmp);
    let floor = reference[reference.len() / 4];
    let loud = |i: usize| {
        let Some(pulse) = pulses[i] else {
            return false;
        };
        let attacks = peaks
            .iter()
            .enumerate()
            .skip(i * HZ)
            .take(HZ)
            .filter(|&(j, &v)| v > 0. && pulse.distance(j) <= 2.5)
            .count();
        let repeats = [i.checked_sub(1), Some(i + 1)]
            .into_iter()
            .flatten()
            .any(|n| {
                pulses
                    .get(n)
                    .is_some_and(|p| p.is_some_and(|p| pulse.agrees(p)))
            });
        repeats && attacks > 0 && levels[i] > floor * if attacks >= 2 { 1.25 } else { 1.45 }
    };
    let strong: Vec<_> = (0..levels.len()).map(loud).collect();
    let mut result = vec![false; strong.len()];
    for (i, run) in strong.windows(3).enumerate() {
        if run.iter().all(|&v| v) {
            result[i..i + 3].fill(true);
        }
    }
    result
}

fn segment(
    energy: &[Energy],
    origin: usize,
    span: std::ops::Range<usize>,
    ready: &mut usize,
) -> Vec<Beat> {
    let mut attacks = Vec::with_capacity(energy.len());
    let mut base = Energy::default();
    for e in energy {
        let bass = (e.low - base.low).max(0.);
        let mid = (e.mid - base.mid).max(0.);
        let treble = (e.high - base.high).max(0.);
        attacks.push((bass + mid + treble, bass, mid));
        base.low += 0.45 * (e.low - base.low);
        base.mid += 0.45 * (e.mid - base.mid);
        base.high += 0.45 * (e.high - base.high);
    }

    // Normalize locally: a loud chorus should not erase a quiet verse.
    let mut peaks = vec![0.; energy.len()];
    let mut candidates = Vec::new();
    for (i, &(rise, bass, _)) in attacks.iter().enumerate() {
        if rise < 0.00025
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
        if rise >= (mean * 1.6).max(strongest * 0.29) {
            peaks[i] = power;
        }
        candidates.push((i, power, bass > rise * 0.55 && rise >= strongest * 0.72));
    }
    // Score the timing role independently of whether the attack is loud
    // enough for a hold. Repeated kicks and snares often sit under much
    // brighter offbeat hats. Keep treble-only passages playable too.
    let mut weights = peaks.clone();
    for &(i, _, _) in &candidates {
        let (rise, bass, mid) = attacks[i];
        weights[i] *= 0.44 + (bass * 1.05 + mid * 0.70) / rise;
    }
    let pulses = Pulse::track(&weights);
    let surge = high_energy(energy, &peaks, &pulses);
    let mut scores = vec![0.; energy.len()];
    for &(i, _, _) in &candidates {
        if peaks[i] > 0. {
            let support = pulse_support(&peaks, i);
            scores[i] = match pulses[i / HZ] {
                // Allow up to 60 ms of local drift in slower live passages.
                Some(pulse) if pulse.distance(i) <= (pulse.period * 0.09).clamp(2.5, 3.) => {
                    weights[i] * (1. + 0.45 * support)
                }
                // Keep syncopation available for bonus stars. When the main
                // pulse is clear, don't ask for a jump on a competing offbeat.
                Some(_) => 0.,
                None => weights[i] * (1. + 0.8 * support),
            };
        }
    }
    let mut beats = Vec::new();
    let mut owned = 0;
    for (i, power, long) in candidates {
        if i < span.start || i >= span.end + HZ {
            continue;
        }
        if i < span.end {
            owned += 1;
        }
        let recovery = if long { 46 } else { 33 };
        let mut height = 0;
        // A filler just before a stronger pulse would make that pulse
        // unplayable. Compare all attacks until the runner can land again.
        if i < span.end
            && origin + i >= *ready
            && i + 24 < energy.len()
            && scores[i] > 0.
            && !scores[i + 1..(i + recovery).min(scores.len())]
                .iter()
                .any(|&s| s > scores[i] * 1.15)
        {
            height = if long { 65 } else { 14 + (power * 18.) as i32 };
            *ready = origin + i + recovery;
        }
        let time = (origin + i) as f32 / HZ as f32 + energy[i].onset;
        // A half-beat must leave room for the minimum hold and the full
        // release window before contact. Leave unmetered holds alone.
        let release = pulses[i / HZ]
            .map(|p| p.period / (2 * HZ) as f32)
            .filter(|d| long && height > 0 && (0.20..=0.30).contains(d))
            .map(|d| time + d);
        beats.push(Beat {
            time,
            release,
            height,
            power,
            star: None,
            period: pulses[i / HZ].map(|p| p.period / HZ as f32),
            terrain: Default::default(),
            surge: surge[i / HZ],
            extra: [None; 8],
        });
    }
    // Select a secondary attack after wall contact and before landing.
    // The longer flight over a bass wall can cover a slower offbeat.
    for i in 0..beats.len() {
        let beat = beats[i];
        if beat.height == 0 {
            continue;
        }
        // Prefer a real accent (including swung offbeats) over the estimate.
        if beat.long() {
            beats[i].release = beats[i + 1..]
                .iter()
                .take_while(|b| b.time <= beat.time + 0.30)
                .filter(|b| b.time >= beat.time + 0.20 && b.power >= 0.65)
                .max_by(|a, b| a.power.total_cmp(&b.power))
                .map(|b| b.time)
                .or(beat.release);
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
    // Assign by peak frame. A lookahead peak's refined time can be just
    // before this seam, but the next section still owns that cue.
    beats.truncate(owned);
    beats
}

fn accent(accents: &[Beat], at: f32) -> Option<f32> {
    accents
        .iter()
        .filter(|b| (b.time - at).abs() <= 0.045 && b.power >= 0.58)
        .max_by(|a, b| a.power.total_cmp(&b.power))
        .map(|b| b.time)
}

fn plan_run(head: &mut Beat, accents: &[Beat]) {
    let gap = head.terrain.gap;
    // Aim for 3–5 inputs/sec. Use the local pulse when it fits this
    // interval, otherwise subdivide only the gap between actual heads.
    let divisions = head
        .period
        .and_then(|period| {
            let pulses = (gap / period).round();
            let split = if period >= 0.76 {
                4.
            } else if period >= 0.38 {
                2.
            } else {
                1.
            };
            ((pulses * period - gap).abs() < 0.07).then_some(pulses * split)
        })
        .unwrap_or_else(|| (gap / 0.25).round())
        .clamp(2., 6.) as usize;
    // Keep the denser variant only when all fixed cues still fit.
    let fill = |parts: usize, spacing: f32| {
        let mut notes = [None; 8];
        let mut last = if head.long() {
            head.release.unwrap_or(head.time + 0.19)
        } else {
            head.time
        };
        let mut count = 0;
        for n in 1..parts {
            let grid = head.time + gap * n as f32 / parts as f32;
            let fits = |at: f32| {
                at - last >= spacing
                    && head.time + gap - at >= spacing
                    && head.star.is_none_or(|star| (star - at).abs() >= spacing)
                    && (!head.long() || at >= head.contact() + 0.04)
            };
            let at = accent(accents, grid).filter(|&at| fits(at)).unwrap_or(grid);
            if fits(at) {
                notes[count] = Some(at);
                count += 1;
                last = at;
            }
        }
        (notes, count)
    };
    let (normal, count) = fill(divisions, 0.18);
    let mut selected = normal;
    if head.surge {
        let cycles = head
            .period
            .map_or(1, |p| (gap / p).round().max(1.) as usize);
        let parts = ((gap / 0.155) as usize / cycles * cycles).min(9);
        if parts > divisions {
            let (fast, added) = fill(parts, 0.15);
            if added > count {
                selected = fast;
            }
        }
    }
    head.extra = selected;
}

// Only intensify unseen runs between the next five walls. Count a
// pre-contact star's own wall, but never change the player's active run.
pub(super) fn fever(beats: &mut [Beat], now: f32, mut walls: i32) {
    let from = beats.partition_point(|b| b.time < now - 0.37);
    for i in from..beats.len() {
        let (before, after) = beats.split_at_mut(i + 1);
        let head = &mut before[i];
        if head.height == 0 || head.contact() <= now {
            continue;
        }
        walls -= 1;
        if walls == 0 {
            break;
        }
        if head.time < now + 1.5 || head.surge || head.terrain.gap == 0. {
            continue;
        }
        head.surge = true;
        head.terrain.air = head.terrain.gap >= 0.76;
        let end = after
            .iter()
            .position(|b| b.height > 0)
            .unwrap_or(after.len());
        plan_run(head, &after[..end]);
    }
}

// Plan between confirmed jumps, including the pair across each section seam.
// Never move either head or add inputs across a long rest.
pub(super) fn link(beats: &mut [Beat], appended_at: usize) {
    let from = beats[..appended_at]
        .iter()
        .rposition(|b| b.height > 0)
        .unwrap_or(appended_at);
    let mut index = beats[..from].iter().filter(|b| b.height > 0).count();
    let mut previous = None;
    for next in from..beats.len() {
        if beats[next].height == 0 {
            continue;
        }
        let Some(i) = previous.replace(next) else {
            continue;
        };
        let gap = beats[next].time - beats[i].time;
        let step = index % 8;
        index += 1;
        if !(0.62..=1.55).contains(&gap) {
            continue;
        }
        let landing = [0, 0, 12, 24, 36, 24, 12, 0][step];
        beats[i].terrain.gap = gap;
        beats[i].terrain.landing = landing;
        beats[i].terrain.air = gap >= 0.76 && ((2..=5).contains(&step) || beats[i].surge);
        beats[next].terrain.base = landing;
        let (before, after) = beats.split_at_mut(i + 1);
        let head = &mut before[i];
        let accents = &after[..next - i - 1];
        // Midrange-only grooves can otherwise generate nothing but taps.
        // Occasionally use an existing beat for a hold/release/star phrase,
        // only if there is enough time to land before the next jump.
        if !head.long()
            && head.star.is_none()
            && gap >= 0.92
            && head.time.rem_euclid(4.) < 1.
            && let Some(period) = head.period.filter(|p| (0.45..=0.60).contains(p))
            && let Some(star) = accent(accents, head.time + period)
            && (0.45..=0.61).contains(&(star - head.time))
        {
            head.height = 65;
            head.star = Some(star);
            let half = head.time + period * 0.5;
            head.release = Some(
                accent(accents, half)
                    .filter(|at| (0.20..=0.30).contains(&(at - head.time)))
                    .unwrap_or(half),
            );
        }

        plan_run(head, accents);
    }
    // A promoted hold shifts contact by 100 ms. Rejoin the preceding
    // platform as well when the last head in a section becomes a hold.
    let mut end = None;
    for (i, b) in beats
        .iter_mut()
        .enumerate()
        .rev()
        .filter(|(_, b)| b.height > 0)
    {
        if let Some(t) = end {
            b.terrain.width = t - b.contact();
        }
        if i < from {
            break;
        }
        end = Some(b.contact());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoder_tracks_impulses_between_analysis_frames_across_sections() {
        check_onsets(&[16000]);
    }

    #[test]
    fn bass_attacks_straddling_frames_and_section_seams_appear_once() {
        let bass: Vec<_> = (0..8820)
            .map(|n| {
                let t = n as f32 / 44100.;
                (16000. * (-25. * t).exp() * (std::f32::consts::TAU * 100. * t).sin()) as i16
            })
            .collect();
        check_onsets(&bass);
    }

    fn check_onsets(signal: &[i16]) {
        // All 20 millisecond phases, including 15.995 s before the seam.
        let mut wav = include_bytes!("../../../../tests/fixtures/quiet.wav")[..44].to_vec();
        let bytes = 22u32 * 44100 * 2;
        wav[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
        wav[40..44].copy_from_slice(&bytes.to_le_bytes());
        wav.resize(44 + bytes as usize, 0);
        let times: Vec<_> = (0..20).map(|i| 980 + i * 1001).collect();
        for &ms in &times {
            let start = 44 + ms * 44100 / 1000 * 2;
            for (sample, bytes) in signal.iter().zip(wav[start..].chunks_exact_mut(2)) {
                bytes.copy_from_slice(&sample.to_le_bytes());
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clicks.wav");
        std::fs::write(&path, wav).unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(3);
        analyze(&path, 0., tx).unwrap();
        let run: Vec<_> = rx.into_iter().flat_map(|s| s.beats).collect();
        assert_eq!(run.len(), times.len());
        assert!(run.iter().all(|b| b.height > 0));
        let errors: Vec<_> = run
            .iter()
            .zip(times)
            .map(|(b, ms)| (b.time * 1000. - ms as f32).abs())
            .collect();
        let worst = errors.iter().copied().fold(0., f32::max);
        let mean = errors.iter().sum::<f32>() / errors.len() as f32;
        eprintln!("onset errors: mean={mean:.2} ms, max={worst:.2} ms");
        assert!(worst <= 2.01, "mean={mean:.2} ms, max={worst:.2} ms");
    }
    fn jumps(e: &[Energy], part: usize) -> Vec<Beat> {
        segment(e, part * SEGMENT, 0..e.len(), &mut 24)
            .into_iter()
            .filter(|b| b.height > 0)
            .collect()
    }
    #[test]
    fn dense_runs_preserve_all_jump_times_and_can_be_played_through_landing() {
        use super::super::tests::{course, until};
        for bpm in [90, 100, 108, 112, 120, 125, 130, 145, 160] {
            let mut e = vec![Energy::default(); SEGMENT];
            for n in 0..50 {
                let frame = 25. + n as f32 * 3000. / bpm as f32;
                if frame > 775. {
                    break;
                }
                e[frame.round() as usize].mid = 1.;
            }
            let mut r = course();
            r.start = 0.;
            r.dense = true;
            r.beats = segment(&e, 0, 0..e.len(), &mut 24);
            let heads = |beats: &[Beat]| {
                beats
                    .iter()
                    .filter(|b| b.height > 0)
                    .map(|b| b.time)
                    .collect::<Vec<_>>()
            };
            let times = heads(&r.beats);
            let mut split = r.beats.clone();
            let seam = split.len() / 2;
            link(&mut split[..seam], 0);
            link(&mut split, seam);
            link(&mut r.beats, 0);
            assert_eq!(split, r.beats);
            assert_eq!(times, heads(&r.beats));
            let mut stars = 0;
            let mut releases = 0;
            let mut jumps = 0;
            let mut dives = 0;
            let base_stars = r.beats.iter().map(|b| b.stars(true).count()).sum::<usize>();
            for i in 0..r.beats.len() {
                // FEVER can change unseen runs as the player earns stars.
                let b = r.beats[i];
                if b.height == 0 {
                    continue;
                }
                until(&mut r, b.time);
                r.jump();
                if let Some(at) = b.release {
                    releases += 1;
                    until(&mut r, at);
                }
                r.release();
                let mut taps = b.stars(true).collect::<Vec<_>>();
                taps.sort_by(f32::total_cmp);
                for at in taps {
                    until(&mut r, at);
                    r.jump();
                    r.release();
                    stars += 1;
                    match b.action(at, true) {
                        super::super::aerial::Action::Jump => jumps += 1,
                        super::super::aerial::Action::Dive => dives += 1,
                        _ => {}
                    }
                    assert_eq!(r.flight.jumps, jumps, "double jump at {at}, {bpm} BPM");
                    assert_eq!(r.flight.dives, dives, "dive at {at}, {bpm} BPM");
                    assert_eq!(r.stars, stars, "{bpm} BPM at {at}");
                }
            }
            until(&mut r, 16.);
            assert_eq!(r.perfect, times.len() as i32);
            assert_eq!(r.releases, releases);
            assert!(stars >= r.hits - 1);
            // An automated run on the original chart must match the
            // reference presses even as FEVER rewrites future runs.
            let mut demo = course();
            demo.start = 0.;
            demo.dense = true;
            demo.beats = split;
            demo.set_demo(true);
            until(&mut demo, 16.);
            assert_eq!(
                (demo.perfect, demo.releases, demo.stars, demo.score),
                (r.perfect, releases, stars, r.score),
                "{bpm} BPM"
            );
            assert_eq!((demo.flight.jumps, demo.flight.dives), (jumps, dives));
            if bpm == 120 {
                assert_eq!((r.hits, base_stars, r.releases), (16, 41, 4));
                assert!(r.stars > 41);
            }
        }
    }

    #[test]
    fn sustained_lifts_add_taps_but_not_jumps_or_notes_in_rests() {
        let mut e = vec![Energy::default(); SEGMENT];
        for i in (25..775).step_by(25) {
            e[i].mid = 0.4;
        }
        assert!(jumps(&e, 0).iter().all(|b| !b.surge));
        for i in (250..500).step_by(25) {
            e[i].mid = 0.9;
        }
        e[650].mid = 1.;
        let mut run = jumps(&e, 0);
        let times = |notes: &[Beat]| notes.iter().map(|b| b.time).collect::<Vec<_>>();
        // Compare the same onsets: changing the sound level can itself
        // legitimately move a jump to a stronger neighbouring accent.
        let mut plain = run.clone();
        for b in &mut plain {
            b.surge = false;
        }
        link(&mut run, 0);
        link(&mut plain, 0);
        assert_eq!(times(&run), times(&plain));
        let taps = |notes: &[Beat]| notes.iter().map(|b| b.stars(true).count()).sum::<usize>();
        assert!(taps(&run) > taps(&plain));
        for beat in &run {
            assert!(beat.stars(false).eq(beat.star));
        }
        assert!(run.iter().any(|b| b.surge));
        assert!(
            run.iter()
                .filter(|b| b.surge)
                .all(|b| (5.0..10.0).contains(&b.time))
        );
        assert!(plain.iter().all(|b| !b.surge));
        assert!(jumps(&vec![Energy::default(); SEGMENT], 0).is_empty());
    }

    #[test]
    fn steady_kicks_win_over_regular_hats_between_beats() {
        // Slow passages can fit a double-time pulse that includes both
        // instruments. Don't choose the louder hat simply because it is first.
        for bpm in [72, 87, 93, 120, 144, 177] {
            let lag = 3000. / bpm as f32;
            let mut e = vec![Energy::default(); SEGMENT];
            for k in 0..50 {
                let i = 49. + k as f32 * lag;
                if i > 773. {
                    break;
                }
                e[i.round() as usize].low = 0.92;
                e[(i - lag * 0.5).round() as usize].high = 1.;
            }
            let run = jumps(&e, 0);
            assert!(run.len() >= 8, "{bpm}: {run:?}");
            assert!(run.iter().all(|b| b.long()), "{bpm}: {run:?}");
        }
    }

    #[test]
    fn bright_upbeats_do_not_steal_jumps_from_weaker_kicks_and_snares() {
        for bpm in [72, 90, 96, 109, 120, 135, 168] {
            let period = 3000. / bpm as f32;
            for pattern in 0..3 {
                let mut e = vec![Energy::default(); SEGMENT];
                for k in 0..50 {
                    let t = 26. + k as f32 * period;
                    if t > 774. {
                        break;
                    }
                    let main = &mut e[t.round() as usize];
                    match pattern {
                        0 => main.low = 0.53, // below the hold threshold
                        1 if k % 2 == 1 => main.mid = 0.61,
                        2 if k % 4 == 3 => {} // omitted kick
                        _ => main.low = 0.65,
                    }
                    e[(t - period / 2.).round() as usize] = Energy {
                        low: 0.05,
                        mid: 0.26,
                        high: 0.69,
                        ..Default::default()
                    };
                }
                let run = jumps(&e, 0);
                let middle: Vec<_> = run
                    .iter()
                    .filter(|b| (1.0..15.0).contains(&b.time))
                    .collect();
                assert!(middle.len() >= 6, "{bpm}/{pattern}: {run:?}");
                for b in middle {
                    let attack = e[(b.time * HZ as f32).round() as usize];
                    assert!(
                        attack.low > 0.5 || attack.mid > 0.5,
                        "{bpm}/{pattern}: {b:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn local_pulse_handles_fractional_tempo_changes_and_keeps_live_timing() {
        let mut e = vec![Energy::default(); SEGMENT];
        for (offset, period) in [(25., 23.625), (418., 31.25)] {
            for k in 0..16 {
                let i = offset + (period * k as f32).round();
                if i >= offset + 360. {
                    break;
                }
                e[i as usize].low = 0.9;
                e[(i + period / 2.).round() as usize].high = 1.;
            }
        }
        let run = jumps(&e, 0);
        for (lo, hi) in [(2., 6.), (10., 14.)] {
            let interior = run
                .iter()
                .filter(|b| b.time >= lo && b.time < hi)
                .collect::<Vec<_>>();
            assert!(interior.len() >= 3, "{run:?}");
            assert!(
                interior
                    .iter()
                    .all(|b| e[(b.time * 50.).round() as usize].low > 0.),
                "{run:?}"
            );
        }
    }

    #[test]
    fn regular_pulse_wins_over_an_isolated_louder_fill() {
        let mut e = vec![Energy::default(); SEGMENT];
        for i in (50..750).step_by(25) {
            e[i].mid = 0.85;
        }
        e[335].high = 1.;
        let run = jumps(&e, 0);
        assert!(run.iter().any(|b| b.time == 7.));
        assert!(run.iter().all(|b| b.time != 6.7));
    }

    #[test]
    fn quiet_passage_survives_loud_intro_and_section_boundary() {
        let mut e = vec![Energy::default(); SEGMENT + 200];
        e[100].high = 1.;
        for i in [700, 750, 800, 850, 900] {
            e[i].mid = 0.03;
        }
        let mut ready = 24;
        let mut run = segment(&e, 0, 0..SEGMENT, &mut ready);
        run.extend(segment(&e[600..], 600, 200..e.len() - 600, &mut ready));
        let times: Vec<_> = run
            .iter()
            .filter(|b| b.height > 0)
            .map(|b| b.time)
            .collect();
        assert_eq!(times, [2., 14., 15., 16., 17., 18.]);
    }

    #[test]
    fn release_follows_the_local_half_beat_but_prefers_a_recorded_accent() {
        let mut e = vec![Energy::default(); SEGMENT];
        for i in (50..750).step_by(25) {
            e[i].low = 1.;
        }
        e[214].high = 0.80;
        let run = jumps(&e, 0);
        assert!(run.iter().any(|b| b.release == Some(b.time + 0.25)));
        let swung = run.iter().find(|b| b.time == 4.).unwrap();
        assert_eq!(swung.release, Some(4.28));
        assert_eq!(swung.delayed(-100).release, Some(4.28 - 0.1));
    }

    #[test]
    fn star_and_recovery_cross_the_section_boundary_without_duplicate_notes() {
        let mut e = vec![Energy::default(); SEGMENT + 200];
        e[791].low = 1.;
        e[803].high = 0.85;
        e[816].high = 0.8;
        let mut ready = 24;
        let a = segment(&e, 0, 0..SEGMENT, &mut ready);
        let b = segment(&e[600..], 600, 200..e.len() - 600, &mut ready);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].release, Some(16.06));
        assert_eq!(a[0].star, Some(16.32));
        assert_eq!(b.len(), 2);
        assert!(b.iter().all(|b| b.height == 0));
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
        assert!(run.iter().all(|b| b.release.is_none()));
        assert_eq!(run[0].star, Some(1.36));
        assert_eq!(run[1].star, Some(2.5));
        assert_eq!(run[2].star, None);
        assert!(run.iter().all(|b| b.star.is_none_or(|s| s > b.contact())));
    }

    #[test]
    fn silence_rests_and_accent_changes_move_jumps_at_the_same_tempo() {
        let mut e = vec![Energy::default(); SEGMENT];
        assert!(segment(&e, 0, 0..e.len(), &mut 24).is_empty());
        for i in (30..SEGMENT).step_by(25) {
            e[i].high = if i % 50 == 30 { 1. } else { 0.18 };
        }
        let short = jumps(&e, 0);
        assert_eq!(short.len(), 15);
        assert!(short.iter().all(|b| !b.long()));
        for i in (30..SEGMENT).step_by(25) {
            e[i] = Energy {
                low: if i % 50 == 30 { 0.18 } else { 1. },
                ..Default::default()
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
        e[507] = Energy {
            low: 1.,
            ..Default::default()
        };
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
