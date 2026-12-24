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
        self.matches_normalized(&query.trim().to_lowercase())
    }

    pub(crate) fn matches_normalized(&self, query: &str) -> bool {
        query.is_empty()
            || [&self.title, &self.artist, &self.album, &self.genre]
                .iter()
                .any(|text| text.to_lowercase().contains(query))
    }
}
