#[cfg(not(any(target_os = "ios", feature = "mobile")))]
pub mod artist_images;
pub mod database;
pub mod desktop_sync;
pub mod lyrics;
pub mod online_lyrics;
pub mod paths;
pub mod playlists;
pub mod refresh;
pub mod romaji;
pub mod scanner;
pub mod statistics;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfkc_quick};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub number: u32,
    pub duration: f64,
    pub artwork: Vec<u8>,
    #[serde(default)]
    pub lyrics: lyrics::Lyrics,
}

impl Track {
    pub fn matches(&self, query: &str) -> bool {
        TrackSearch::new(query).matches(self)
    }
}

fn search_key(text: &str) -> String {
    if text.is_ascii() || is_nfkc_quick(text.chars()) == IsNormalized::Yes {
        text.to_lowercase()
    } else {
        text.nfkc().collect::<String>().to_lowercase()
    }
}

/// Prepare the terms once per list, shared by selection, display and playback.
pub(crate) struct TrackSearch {
    terms: Vec<String>,
}

impl TrackSearch {
    pub(crate) fn new(query: &str) -> Self {
        Self {
            terms: query.split_whitespace().map(search_key).collect(),
        }
    }

    pub(crate) fn matches(&self, track: &Track) -> bool {
        // Only normalize fields we reach, at most once per track even for several terms.
        let mut fields =
            [&track.title, &track.artist, &track.album, &track.genre].map(|text| (text, None));
        self.terms.iter().all(|term| {
            fields
                .iter_mut()
                .any(|(text, key)| key.get_or_insert_with(|| search_key(text)).contains(term))
        })
    }
}
