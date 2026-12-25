//! Only fetch a detail cover on demand. A slow image must not block playback or search.
use std::sync::mpsc::{self, Receiver, Sender};

pub(crate) struct DetailCovers {
    requests: Sender<(u64, String)>,
    ready: Receiver<(u64, image::RgbaImage)>,
}

impl Default for DetailCovers {
    fn default() -> Self {
        let (requests, work) = mpsc::channel::<(u64, String)>();
        let (send, ready) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(request) = work.recv() {
                let (id, url) = work.try_iter().last().unwrap_or(request);
                if let Ok(bytes) = super::cover(&url)
                    && let Some(pixels) = crate::shared::artwork::decode_thumbnail(&bytes, 240)
                    && send.send((id, pixels)).is_err()
                {
                    break;
                }
            }
        });
        Self { requests, ready }
    }
}

impl DetailCovers {
    pub fn request(&self, song: &super::Song) {
        let _ = self.requests.send((song.id, song.art.clone()));
    }
    pub fn poll(&self, id: Option<u64>) -> Option<image::RgbaImage> {
        self.ready
            .try_iter()
            .filter(|(song, _)| Some(*song) == id)
            .map(|(_, image)| image)
            .last()
    }
}
