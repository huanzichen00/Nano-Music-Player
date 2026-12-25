use super::*;
use crate::{
    app::{navigation::NetEasePage as Page, netease_state::Command},
    netease::{Event, Reply, Request, Service},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct NetEase {
    service: Option<Service>,
    serial: u64,
    browse: Option<(u64, Page)>,
    check_at: Option<Instant>,
    media: Option<u64>,
    file: Option<tempfile::NamedTempFile>,
}

impl NetEase {
    pub(super) fn buffering(&self) -> bool {
        self.media.is_some() && self.file.is_none()
    }

    fn send(&mut self, request: Request) -> Result<u64, &'static str> {
        self.serial += 1;
        self.service
            .get_or_insert_with(Service::start)
            .send(self.serial, request)?;
        Ok(self.serial)
    }
}

impl Controller {
    pub(super) fn netease_edit(&mut self, query: String) {
        self.netease.browse = None;
        let n = &mut self.state.netease;
        n.query = query;
        n.songs.clear();
        n.songs_more = None;
        n.message = "";
        n.error = None;
        n.busy = false;
        self.rows_dirty = true;
    }

    pub(super) fn netease_command(&mut self, ui: &AppWindow, command: Command) {
        use Command::*;
        let n = &mut self.state.netease;
        let nav = &mut self.state.navigation;
        match command {
            Load(id) => return self.load_netease(id),
            Play(_) => unreachable!("selection is handled by the reducer"),
            Search => {
                n.songs.clear();
                n.songs_more = None;
                nav.select(0);
                if n.query.trim().is_empty() {
                    ui.invoke_focus_search();
                    return;
                }
                ui.invoke_focus_screen();
            }
            SignIn => {
                nav.open(Screen::NetEase(Page::Login));
                n.message = "Getting QR code…";
                ui.set_netease_qr(Default::default());
                self.netease.check_at = None;
            }
            SignOut => {
                if self.state.netease_active() {
                    if !self.state.video_active && self.state.podcasts.active.is_none() {
                        self.handoff += 1;
                        self.pending_media = None;
                        self.pending_seek = None;
                        let _ = self.engine.send(AudioCommand::Stop {
                            handoff: self.handoff,
                        });
                    }
                    self.state.current = None;
                    self.state.status = PlaybackStatus::Stopped;
                    self.state.position = 0.0;
                    self.state.queue = Default::default();
                    self.state.lyrics_visible = false;
                    self.media_marker = None;
                }
                self.netease = Default::default();
                self.state.netease = Default::default();
                self.state.navigation.select(0);
                self.state.notice = "Signed out".into();
                self.rows_dirty = true;
                return;
            }
            Playlists => {
                nav.open(Screen::NetEase(Page::Playlists));
                n.playlists.clear();
                n.lists_more = None;
            }
            Tracks(index) => {
                let Some(list) = n.playlists.get(index) else {
                    return;
                };
                nav.open(Screen::NetEase(Page::Tracks {
                    id: list.id,
                    name: list.name.clone(),
                }));
                n.songs.clear();
                n.songs_more = None;
                n.message = "";
            }
            More => {}
        }
        let Screen::NetEase(page) = &nav.current().screen else {
            return;
        };
        let request = match page {
            Page::Login => Request::Login,
            Page::Search => Request::Search {
                query: n.query.trim().into(),
                offset: n.songs_more.unwrap_or(0),
            },
            Page::Playlists => Request::Playlists {
                offset: n.lists_more.unwrap_or(0),
            },
            Page::Tracks { id, .. } => Request::Tracks {
                id: *id,
                offset: n.songs_more.unwrap_or(0),
            },
            _ => return,
        };
        self.request_netease(request);
    }

    fn request_netease(&mut self, request: Request) {
        let Screen::NetEase(page) = &self.state.navigation.current().screen else {
            return;
        };
        let n = &mut self.state.netease;
        n.busy = true;
        n.error = None;
        self.rows_dirty = true;
        match self.netease.send(request) {
            Ok(token) => self.netease.browse = Some((token, page.clone())),
            Err(error) => {
                n.busy = false;
                n.error = Some(error);
            }
        }
    }

    pub(super) fn leave_netease(&mut self) {
        if let Some(service) = &self.netease.service {
            service.cancel_media();
        }
        self.netease.media = None;
        self.netease.file = None;
    }

    fn load_netease(&mut self, id: usize) {
        let Some(song) = self.state.netease.song(id) else {
            return;
        };
        let request = Request::Play {
            id: song.id,
            art: song.art.clone(),
        };
        self.leave_netease();
        self.leave_podcast();
        self.practice.set_enabled(false);
        self.cancel_gapless_prefetch();
        self.save_video_progress(true);
        self.playback_session = None;
        self.media_marker = None;
        self.pending_media = None;
        self.pending_seek = None;
        self.handoff += 1;
        self.last_track = None;
        self.artwork.clear();
        self.lyrics_dirty = true;
        // Stop the previous owner now, even if the service denies playback.
        // A pending podcast deletion already has its own release barrier.
        if !self.podcast_deletion_pending() {
            let _ = self.engine.send(AudioCommand::Stop {
                handoff: self.handoff,
            });
        }
        let _ = self.video_engine.send(crate::video::engine::Command::Stop {
            handoff: self.handoff,
        });
        match self.netease.send(request) {
            Ok(token) => self.netease.media = Some(token),
            Err(error) => self.media_error(error.into()),
        }
    }

    fn netease_media(&mut self, event: Event) {
        let Some(id) = self.state.current.filter(|_| self.state.netease_active()) else {
            return;
        };
        match event {
            Event::Audio(file) => {
                let path = file.path().to_owned();
                self.netease.file = Some(file);
                self.state.status = PlaybackStatus::Loading;
                if self.state.notice == "Loading NetEase audio…" {
                    self.state.notice.clear();
                }
                self.send_music(AudioCommand::Load {
                    id,
                    path,
                    volume: self.state.effective_volume(),
                    paused: self.state.paused,
                });
                if self.state.position > 0.0 {
                    self.pending_seek = Some(self.state.position);
                }
            }
            Event::Artwork(data) => {
                if let Some(track) = &mut self.state.netease.playing {
                    track.artwork = data;
                    self.artwork.cancel();
                    self.last_track = None;
                    self.media_marker = None;
                }
            }
            Event::Lyrics {
                original,
                annotations,
            } => {
                if let Some(track) = &mut self.state.netease.playing {
                    track.lyrics = original;
                    self.state.netease.annotations = Some(annotations);
                    self.lyrics_dirty = true;
                }
            }
            Event::Failed(error) => {
                self.leave_netease();
                self.state.status = PlaybackStatus::Error;
                self.state.paused = true;
                self.state.notice = error.into();
            }
            _ => {}
        }
    }

    pub(super) fn poll_netease(&mut self, ui: &AppWindow) {
        while let Some((token, event)) = self.netease.service.as_ref().and_then(Service::poll) {
            self.netease_event(ui, token, event);
        }
        if self
            .netease
            .check_at
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.netease.check_at = None;
            if self.state.navigation.current().screen == Screen::NetEase(Page::Login) {
                self.request_netease(Request::Check);
            }
        }
    }

    fn netease_event(&mut self, ui: &AppWindow, token: u64, event: Event) {
        if self.netease.media == Some(token) {
            self.netease_media(event);
            return;
        }
        let Some((expected, page)) = &self.netease.browse else {
            return;
        };
        if token != *expected {
            return;
        }
        let visible = self.state.navigation.current().screen == Screen::NetEase(page.clone());
        self.netease.browse = None;
        let n = &mut self.state.netease;
        n.busy = false;
        self.rows_dirty = true;
        // A confirmation already sent by the phone still changes the SDK session.
        if let Event::Result(Reply::Login {
            status: 803,
            user: Some(user),
        }) = event
        {
            n.user = Some(user);
            n.message = "";
            if visible {
                self.state.navigation.back();
                self.state.navigation.select(1);
            }
            self.state.notice = "Signed in".into();
            return;
        }
        if !visible {
            return;
        }
        match event {
            Event::Result(Reply::Qr { qr }) => {
                if let Some(image) = qr_image(qr) {
                    ui.set_netease_qr(image);
                    n.message = "Scan with NetEase Cloud Music";
                    self.netease.check_at = Some(Instant::now() + Duration::from_secs(2));
                } else {
                    n.error = Some("NetEase request failed");
                }
            }
            Event::Result(Reply::Login {
                status: status @ (801 | 802),
                ..
            }) => {
                if status == 802 {
                    n.message = "Confirm on your phone";
                }
                self.netease.check_at = Some(Instant::now() + Duration::from_secs(2));
            }
            Event::Result(Reply::Songs {
                songs,
                more,
                offset,
            }) => {
                let count = songs.len();
                n.songs.extend(songs);
                n.songs_more = (more && count > 0).then_some(offset.unwrap_or(n.songs.len()));
                if n.songs.is_empty() {
                    n.message = "No matching songs"
                }
            }
            Event::Result(Reply::Playlists { lists, more }) => {
                let count = lists.len();
                n.playlists.extend(lists);
                n.lists_more = (more && count > 0).then_some(n.playlists.len());
            }
            Event::Failed(error) => {
                ui.set_netease_qr(Default::default());
                n.error = Some(error);
            }
            _ => n.error = Some("NetEase request failed"),
        }
    }

    pub(super) fn sync_netease(&mut self, ui: &AppWindow, screen: &Screen, changed: bool) {
        if changed {
            match screen {
                Screen::NetEase(Page::Search) => {
                    ui.set_search_text(self.state.netease.query.as_str().into())
                }
                Screen::Search => ui.set_search_text(self.state.query.as_str().into()),
                Screen::NetEase(Page::Home) => {
                    if self.state.notice != "Signed in" {
                        self.state.notice.clear();
                    }
                    self.state.netease.error = None;
                    self.state.netease.message = "";
                    self.state.netease.songs.clear();
                    self.state.netease.songs_more = None;
                }
                _ => {}
            }
            if matches!(screen, Screen::NetEase(Page::Playlists)) && !self.state.netease.busy {
                self.state.netease.error = None;
            }
            if *screen != Screen::NetEase(Page::Login) {
                self.netease.check_at = None;
                ui.set_netease_qr(Default::default());
            }
        }
        if *screen == Screen::NetEase(Page::Login) {
            let n = &self.state.netease;
            ui.set_netease_message(self.text(n.error.unwrap_or(n.message)));
        }
        if ui.get_netease_active() != self.state.netease_lyrics_active() {
            ui.set_netease_active(self.state.netease_lyrics_active());
            self.rows_dirty = true;
        }
    }
}

fn qr_image(matrix: Vec<Vec<bool>>) -> Option<slint::Image> {
    let width = matrix.len();
    if !(21..=192).contains(&width) || matrix.iter().any(|row| row.len() != width) {
        return None;
    }
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(width as u32, width as u32);
    for (pixel, black) in pixels
        .make_mut_slice()
        .iter_mut()
        .zip(matrix.into_iter().flatten())
    {
        let v = if black { 0 } else { 255 };
        *pixel = slint::Rgb8Pixel::new(v, v, v);
    }
    Some(slint::Image::from_rgb8(pixels))
}

#[cfg(test)]
#[path = "netease_tests.rs"]
mod tests;
