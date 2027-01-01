//! Keep native metadata, position updates and clearing on one ordered channel.
use crate::{
    app::state::{PlaybackOwner, State},
    audio::PlaybackStatus,
    platform::macos_media::{MediaBridge, MediaSnapshot, PlaybackState, RemoteCommand},
};

#[derive(Default)]
pub(super) struct MediaPublisher {
    bridge: MediaBridge,
    publication: Publication,
}

impl MediaPublisher {
    pub(super) fn poll_command(&self) -> Option<RemoteCommand> {
        self.bridge.poll_command()
    }

    pub(super) fn invalidate(&mut self) {
        self.publication.last = None;
    }

    pub(super) fn clear(&mut self) {
        self.publication.last = Some(Marker::Empty);
        self.bridge.publish(None);
    }

    pub(super) fn sync(&mut self, state: &State) {
        match self.publication.update(state) {
            Update::Unchanged => {}
            Update::Progress(seconds) => self.bridge.progress(seconds),
            Update::Snapshot(snapshot) => self.bridge.publish(snapshot),
        }
    }
}

#[derive(Default)]
struct Publication {
    last: Option<Marker>,
}

#[derive(Clone, Copy, PartialEq)]
enum Marker {
    Empty,
    Item(PlaybackOwner, PlaybackStatus, i64),
}

enum Update {
    Unchanged,
    Progress(f64),
    Snapshot(Option<MediaSnapshot>),
}

impl Publication {
    fn update(&mut self, state: &State) -> Update {
        let transport = state.transport();
        let owner = transport.owner;
        let status = transport.status;
        let elapsed = match owner {
            PlaybackOwner::Podcast(_) => transport.position,
            PlaybackOwner::Local(_) | PlaybackOwner::NetEase(_)
                if matches!(
                    status,
                    PlaybackStatus::Playing | PlaybackStatus::Paused | PlaybackStatus::Loading
                ) =>
            {
                transport.position.floor().max(0.0)
            }
            _ => return self.empty(),
        };
        let marker = Marker::Item(owner, status, elapsed.floor() as i64);
        if self.last == Some(marker) {
            return Update::Unchanged;
        }
        if let Some(Marker::Item(previous, previous_status, _)) = self.last
            && previous == owner
            && previous_status == status
        {
            self.last = Some(marker);
            return Update::Progress(elapsed);
        }
        let Some(snapshot) = snapshot(state, owner, status, elapsed) else {
            return self.empty();
        };
        self.last = Some(marker);
        Update::Snapshot(Some(snapshot))
    }

    fn empty(&mut self) -> Update {
        if self.last.replace(Marker::Empty) == Some(Marker::Empty) {
            Update::Unchanged
        } else {
            Update::Snapshot(None)
        }
    }
}

fn snapshot(
    state: &State,
    owner: PlaybackOwner,
    status: PlaybackStatus,
    elapsed_seconds: f64,
) -> Option<MediaSnapshot> {
    let (title, artist, album, artwork, duration) = match owner {
        PlaybackOwner::Podcast(_) => {
            let episode = state.podcasts.current()?;
            let feed = state
                .podcasts
                .library
                .feeds
                .iter()
                .find(|f| f.id == episode.feed_id);
            (
                episode.title.as_str(),
                feed.map_or("", |f| f.author.as_str()),
                feed.map_or("", |f| f.title.as_str()),
                feed.and_then(|f| f.artwork_path.as_ref())
                    .and_then(|p| std::fs::read(p).ok()),
                episode.duration,
            )
        }
        PlaybackOwner::Local(_) | PlaybackOwner::NetEase(_) => {
            let track = state.playing_track()?;
            (
                track.title.as_str(),
                track.artist.as_str(),
                track.album.as_str(),
                (!track.artwork.is_empty()).then(|| track.artwork.clone()),
                track.duration,
            )
        }
        PlaybackOwner::Idle | PlaybackOwner::Video { .. } => return None,
    };
    Some(MediaSnapshot {
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        artwork,
        duration_seconds: (duration.is_finite() && duration > 0.0).then_some(duration),
        elapsed_seconds,
        playback_state: if status == PlaybackStatus::Playing {
            PlaybackState::Playing
        } else {
            PlaybackState::Paused
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::podcast::Episode;

    #[test]
    fn podcast_identity_and_metadata_changes_force_full_publication() {
        let mut state = State::default();
        state.podcasts.library.episodes = (1..=2)
            .map(|id| Episode {
                id,
                title: format!("Episode {id}"),
                ..Default::default()
            })
            .collect();
        state.podcasts.active = Some(1);
        state.podcasts.status = PlaybackStatus::Playing;
        let mut publication = Publication::default();
        assert!(
            matches!(publication.update(&state), Update::Snapshot(Some(s)) if s.title == "Episode 1")
        );
        state.podcasts.position = 0.25;
        assert!(matches!(publication.update(&state), Update::Unchanged));
        state.podcasts.position = 1.25;
        assert!(matches!(publication.update(&state), Update::Progress(1.25)));
        state.podcasts.active = Some(2);
        assert!(
            matches!(publication.update(&state), Update::Snapshot(Some(s)) if s.title == "Episode 2")
        );
        state.podcasts.status = PlaybackStatus::Paused;
        assert!(
            matches!(publication.update(&state), Update::Snapshot(Some(s)) if s.playback_state == PlaybackState::Paused)
        );
        state.podcasts.active = Some(3);
        assert!(matches!(publication.update(&state), Update::Snapshot(None)));
        assert!(matches!(publication.update(&state), Update::Unchanged));
    }

    #[test]
    fn video_clears_music_and_returning_restores_the_full_snapshot() {
        let mut state = State::default();
        state.tracks.push(crate::library::Track {
            path: "song.wav".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: 60.,
            number: 1,
            genre: String::new(),
            artwork: vec![1, 2],
            lyrics: Default::default(),
        });
        state.current = Some(0);
        state.status = PlaybackStatus::Playing;
        let mut publication = Publication::default();
        assert!(
            matches!(publication.update(&state), Update::Snapshot(Some(s)) if s.title == "Song")
        );
        state.position = 4.5;
        assert!(matches!(publication.update(&state), Update::Progress(4.0)));
        state.video_active = true;
        assert!(matches!(publication.update(&state), Update::Snapshot(None)));
        assert!(matches!(publication.update(&state), Update::Unchanged));
        state.video_active = false;
        assert!(
            matches!(publication.update(&state), Update::Snapshot(Some(s)) if s.artwork == Some(vec![1,2]))
        );
        state.podcasts.active = Some(1);
        assert!(matches!(publication.update(&state), Update::Snapshot(None)));
    }
}
