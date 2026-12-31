//! Resolve the active desktop transport without discarding resumable music state.
use super::{PlaybackStatus, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlaybackOwner {
    Idle,
    Local(usize),
    NetEase(usize),
    Podcast(i64),
    Video { generation: u64 },
}

impl PlaybackOwner {
    pub(crate) fn music_id(self) -> Option<usize> {
        match self {
            Self::Local(id) | Self::NetEase(id) => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Transport {
    pub owner: PlaybackOwner,
    pub paused: bool,
    pub status: PlaybackStatus,
    pub position: f64,
}

impl State {
    // The reducer retains current and its queue while a podcast or video owns playback.
    // Derive ownership on demand so direct state changes never leave a stale copy.
    pub(crate) fn playback_owner(&self) -> PlaybackOwner {
        if let Some(id) = self.podcasts.active {
            PlaybackOwner::Podcast(id)
        } else if self.video_active {
            PlaybackOwner::Video {
                generation: self.video_generation,
            }
        } else {
            match self.current {
                Some(id) if self.netease.song(id).is_some() => PlaybackOwner::NetEase(id),
                Some(id) => PlaybackOwner::Local(id),
                None => PlaybackOwner::Idle,
            }
        }
    }

    pub(crate) fn transport(&self) -> Transport {
        let owner = self.playback_owner();
        match owner {
            PlaybackOwner::Podcast(_) => Transport {
                owner,
                paused: self.podcasts.paused,
                status: self.podcasts.status,
                position: self.podcasts.position,
            },
            PlaybackOwner::Video { .. } => Transport {
                owner,
                paused: self.video_paused,
                position: self.video_position,
                status: match self.video_status {
                    crate::video::Status::Playing => PlaybackStatus::Playing,
                    crate::video::Status::Loading => PlaybackStatus::Loading,
                    crate::video::Status::Paused => PlaybackStatus::Paused,
                    crate::video::Status::Error => PlaybackStatus::Error,
                    _ => PlaybackStatus::Stopped,
                },
            },
            PlaybackOwner::Local(_) | PlaybackOwner::NetEase(_) | PlaybackOwner::Idle => {
                Transport {
                    owner,
                    paused: self.paused,
                    status: self.status,
                    position: self.position,
                }
            }
        }
    }

    pub fn active_position(&self) -> f64 {
        self.transport().position
    }

    pub fn duration(&self) -> f64 {
        match self.playback_owner() {
            PlaybackOwner::Podcast(_) => self.podcasts.current().map_or(0.0, |e| e.duration),
            PlaybackOwner::Video { .. } => self
                .video_current
                .and_then(|id| self.videos.get(id))
                .map_or(0.0, |v| v.duration),
            _ => self.playing_track().map_or(0.0, |t| t.duration),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_owner_preserves_the_background_music_position() {
        let mut state = State::default();
        assert_eq!(state.playback_owner(), PlaybackOwner::Idle);
        state.current = Some(3);
        state.position = 42.;
        state.video_active = true;
        state.video_generation = 5;
        state.video_position = 17.;
        state.video_status = crate::video::Status::Loading;
        assert_eq!(
            state.playback_owner(),
            PlaybackOwner::Video { generation: 5 }
        );
        assert_eq!(state.transport().status, PlaybackStatus::Loading);
        assert_eq!(state.active_position(), 17.);
        state.video_active = false;
        state.podcasts.active = Some(11);
        state.podcasts.position = 9.;
        assert_eq!(state.playback_owner(), PlaybackOwner::Podcast(11));
        assert_eq!(state.active_position(), 9.);
        assert_eq!(state.playback_owner().music_id(), None);
        state.podcasts.active = None;
        assert_eq!(state.playback_owner(), PlaybackOwner::Local(3));
        assert_eq!(state.active_position(), 42.);
    }
}
