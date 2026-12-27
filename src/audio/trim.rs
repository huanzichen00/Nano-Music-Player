//! Sample-accurate playback of M4A files carrying Apple's iTunSMPB tag.
use lofty::{
    file::{FileType, TaggedFile, TaggedFileExt},
    tag::ItemKey,
};
use rodio::Source;
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Trim {
    priming: usize,
    valid: usize,
    encoded: usize,
}

impl Trim {
    pub(crate) fn from_tags(file: &TaggedFile) -> Option<Self> {
        if file.file_type() != FileType::Mp4 {
            return None;
        }
        let key = ItemKey::Unknown("----:com.apple.iTunes:iTunSMPB".into());
        Self::parse(file.primary_tag()?.get_string(&key)?)
    }

    fn parse(value: &str) -> Option<Self> {
        let mut fields = value.split_ascii_whitespace();
        let mut number = || usize::from_str_radix(fields.next()?, 16).ok();
        number()?; // Reserved field
        let priming = number()?;
        let padding = number()?;
        let valid = number()?;
        // Bound eager decoding even for corrupt tags. Never infer silence by amplitude.
        if valid == 0 || (priming == 0 && padding == 0) || priming > 16_384 || padding > 16_384 {
            return None;
        }
        let encoded = valid.checked_add(priming)?.checked_add(padding)?;
        Some(Self {
            priming,
            valid,
            encoded,
        })
    }

    // Lofty rounds the MP4 media duration to the nearest millisecond.
    pub(crate) fn track_duration(file: &TaggedFile) -> Option<Duration> {
        use lofty::file::AudioFile;
        let trim = Self::from_tags(file)?;
        let properties = file.properties();
        let rate = properties.sample_rate().filter(|&rate| rate != 0)?;
        let encoded_ms = (trim.encoded as f64 * 1000.0 / rate as f64).round() as u128;
        (encoded_ms == properties.duration().as_millis()).then(|| trim.duration(rate))
    }

    fn duration(self, rate: u32) -> Duration {
        Duration::from_secs_f64(self.valid as f64 / rate as f64)
    }
}

pub(crate) struct Trimmed<S> {
    inner: S,
    trim: Option<Trim>,
    remaining: usize,
}

impl<S: Source> Trimmed<S> {
    pub(crate) fn new(inner: S, trim: Option<Trim>) -> Self {
        // Rodio can already trim other codecs. Require the exact untrimmed
        // length before discarding anything, including after a decoder upgrade.
        let trim = trim.filter(|t| {
            inner.sample_rate() > 0
                && inner.channels() > 0
                && t.encoded.checked_mul(inner.channels() as usize).is_some()
                && inner.total_duration().is_some_and(|duration| {
                    (duration.as_secs_f64() * inner.sample_rate() as f64).round() as usize
                        == t.encoded
                })
        });
        let mut source = Self {
            inner,
            trim,
            remaining: usize::MAX,
        };
        source.preroll(Duration::ZERO);
        source
    }

    pub(crate) fn trim(&self) -> Option<Trim> {
        self.trim
    }

    fn preroll(&mut self, pos: Duration) {
        let Some(trim) = self.trim else { return };
        let channels = self.channels() as usize;
        let frame = (pos.as_secs_f64() * self.sample_rate() as f64).round() as usize;
        self.remaining = trim.valid.saturating_sub(frame) * channels;
        // Run on the worker before queueing. Seeking to the logical time and
        // decoding the priming interval also warms up the AAC decoder after a seek.
        if self.remaining > 0 && trim.priming > 0 {
            self.inner.nth(trim.priming * channels - 1);
        }
    }
}

impl<S: Source> Iterator for Trimmed<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.trim.is_none() {
            return self.inner.next();
        }
        if self.remaining == 0 {
            return None;
        }
        let sample = self.inner.next()?;
        self.remaining -= 1;
        Some(sample)
    }
}

impl<S: Source> Source for Trimmed<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len().map(|n| n.min(self.remaining))
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.trim
            .map(|t| t.duration(self.sample_rate()))
            .or_else(|| self.inner.total_duration())
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let pos = self
            .trim
            .map_or(pos, |t| pos.min(t.duration(self.sample_rate())));
        self.inner.try_seek(pos)?;
        self.preroll(pos);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    #[test]
    fn keeps_both_channels_and_intentional_silence_across_seeks() {
        let raw = SamplesBuffer::new(2, 1000, vec![9., 9., 0., 0., 1., 2., 0., 0., 9., 9.]);
        let mut source = Trimmed::new(raw, Trim::parse("0000 1 1 3"));
        assert_eq!(source.total_duration(), Some(Duration::from_millis(3)));
        assert_eq!(
            source.by_ref().collect::<Vec<_>>(),
            [0., 0., 1., 2., 0., 0.]
        );
        source.try_seek(Duration::from_millis(1)).unwrap();
        assert_eq!(source.by_ref().collect::<Vec<_>>(), [1., 2., 0., 0.]);
        source.try_seek(Duration::from_secs(1)).unwrap();
        assert_eq!(source.next(), None);
        source.try_seek(Duration::ZERO).unwrap();
        assert_eq!(source.count(), 6);
    }

    #[test]
    fn ignores_invalid_or_already_trimmed_metadata() {
        for value in [
            "",
            "0 z 1 3",
            "0 1 0 0",
            "0 1 1 ffffffffffffffff",
            "0 8000 1 3",
        ] {
            assert!(Trim::parse(value).is_none());
        }
        for value in ["0 1 1 3", "0 1 1 6"] {
            let raw = SamplesBuffer::new(1, 1000, vec![1., 2., 3.]);
            let source = Trimmed::new(raw, Trim::parse(value));
            assert_eq!(source.collect::<Vec<_>>(), [1., 2., 3.]);
        }
    }
}
