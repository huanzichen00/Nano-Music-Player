use super::*;
#[path = "netease_actions.rs"]
mod actions;
#[path = "netease_gapless.rs"]
mod gapless;
#[path = "netease_reports.rs"]
mod reports;
use crate::{
    app::{
        navigation::NetEasePage as Page,
        netease_state::{Command, PlaylistManagement},
    },
    netease::{DetailCovers, Event, Reply, Request, Service, Song},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct NetEase {
    service: Option<Service>,
    serial: u64,
    reports: reports::Reports,
    checked: bool,
    account: Option<(u64, bool)>,
    change: Option<actions::Change>,
    pub(super) details: Option<Song>,
    covers: Option<DetailCovers>,
    check_at: Option<Instant>,
    next: Option<gapless::Next>,
    media: Option<u64>,
    file: Option<tempfile::NamedTempFile>,
    bitrate_kbps: u32,
}

impl NetEase {
    pub(super) fn current_audio_path(&self) -> Option<&std::path::Path> {
        self.file.as_ref().map(|file| file.path())
    }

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
    pub(super) fn show_netease_details(&mut self, ui: &AppWindow, song: Song) {
        let current = self
            .state
            .current
            .and_then(|id| self.state.netease.song(id));
        let artwork = if current.is_some_and(|s| s.id == song.id) {
            ui.get_artwork()
        } else {
            slint::Image::default()
        };
        if artwork.size().width == 0 && !song.art.is_empty() {
            self.netease
                .covers
                .get_or_insert_with(DetailCovers::default)
                .request(&song);
        }
        self.details_track = None;
        ui.set_details_title(song.title.as_str().into());
        ui.set_details_artist(song.artist.as_str().into());
        ui.set_details_album(song.album.as_str().into());
        ui.set_details_artwork(artwork);
        let seconds = song.ms / 1000;
        ui.set_details_extra(
            format!("{}:{:02}  ·  ID {}", seconds / 60, seconds % 60, song.id).into(),
        );
        ui.set_details_artist_link(!song.credits.is_empty());
        ui.set_details_album_link(song.album_id > 0 && !song.album.is_empty());
        ui.set_details_selection(if ui.get_details_artist_link() {
            0
        } else if ui.get_details_album_link() {
            1
        } else {
            2
        });
        self.netease.details = Some(song);
    }

    pub(super) fn netease_details_link(&mut self, ui: &AppWindow, index: i32) {
        let Some(song) = &self.netease.details else {
            return;
        };
        if !ui.get_track_details_open() {
            return;
        }
        if index == 2 {
            self.open_song_actions(ui);
            return;
        }
        let page = match index {
            0 => match song.credits.as_slice() {
                [] => return,
                [a] => Page::Artist {
                    id: a.id,
                    name: a.name.clone(),
                },
                many => Page::Credits(many.to_vec()),
            },
            1 if song.album_id > 0 && !song.album.is_empty() => Page::Album {
                id: song.album_id,
                name: song.album.clone(),
            },
            _ => return,
        };
        self.close_track_details(ui);
        self.netease_command(ui, Command::Open(page));
        self.sync(ui);
        ui.invoke_focus_screen();
    }

    pub(super) fn netease_edit(&mut self, query: String) {
        let naming = matches!(
            self.state.navigation.current().screen,
            Screen::NetEase(Page::PlaylistName { .. })
        );
        if naming && self.state.netease.management.is_some() {
            return;
        }
        if let Some(list) = self.state.navigation.catalog_mut() {
            // Naming keeps the song selected in the picker across keystrokes.
            if !naming {
                *list = Default::default();
            }
            list.query = query;
            self.rows_dirty = true;
        }
    }

    fn request_favorite(&mut self, manual: bool) {
        use crate::app::netease_state::Favorite;
        let Some(item) = Favorite::target(&self.state.navigation.current().screen) else {
            return;
        };
        let n = &mut self.state.netease;
        if n.user.is_none()
            || n.account_busy
            || n.favorite_requests
                .values()
                .any(|(target, _)| *target == item)
        {
            return;
        }
        let enabled = if manual {
            n.favorites.get(&item).map(|saved| !*saved)
        } else {
            None
        };
        let query = match item {
            Favorite::Artist(_) => "artist",
            Favorite::Album(_) => "album",
        };
        match self.netease.send(Request::Favorite {
            query,
            id: item.id(),
            enabled,
        }) {
            Ok(token) => {
                n.favorite_requests.insert(token, (item, enabled));
            }
            Err(error) => self.state.notice = error.into(),
        }
        self.rows_dirty = true;
    }

    fn submit_cloud_playlist(&mut self, ui: &AppWindow) {
        let state = &mut self.state.netease;
        if state.user.is_none() || state.account_busy || state.management.is_some() {
            return;
        }
        let entry = self.state.navigation.current();
        let Screen::NetEase(page) = &entry.screen else {
            return;
        };
        let mut add = None;
        let request = match page {
            Page::PlaylistName { id, name } => {
                let Some(c) = entry.catalog.as_ref() else {
                    return;
                };
                let query = c.query.trim().to_owned();
                if query.is_empty() {
                    self.state.notice = "Enter a playlist name".into();
                    ui.invoke_focus_search();
                    return;
                }
                if *id == 0 {
                    if let Some(song) = &c.action {
                        if state.changing {
                            return;
                        }
                        add = Some((song.clone(), query.clone()));
                    }
                    Request::CreatePlaylist {
                        query,
                        public: c.public,
                    }
                } else if *name == query {
                    ui.invoke_focus_screen();
                    return;
                } else {
                    Request::RenamePlaylist { id: *id, query }
                }
            }
            Page::DeletePlaylist { id, .. } if entry.selected == 1 => {
                Request::DeletePlaylist { id: *id }
            }
            _ => return,
        };
        ui.invoke_focus_screen();
        match self.netease.send(request) {
            Ok(token) => {
                state.management = Some(PlaylistManagement {
                    token,
                    page: page.clone(),
                    add,
                });
                if let Some(c) = self.state.navigation.catalog_mut() {
                    c.pending = Some(token);
                }
            }
            Err(e) => self.state.notice = e.into(),
        }
        self.rows_dirty = true;
    }

    fn playlist_result(&mut self, token: u64, event: Event) {
        let Some(PlaylistManagement { page, add, .. }) = self.state.netease.management.take()
        else {
            return;
        };
        let nav = &mut self.state.navigation;
        let visible = nav
            .current()
            .catalog
            .as_ref()
            .is_some_and(|c| c.pending == Some(token));
        if let Some(c) = nav.catalog_response(token) {
            c.pending = None;
        }
        self.rows_dirty = true;
        let (id, notice) = match page {
            Page::PlaylistName { id: 0, .. } => (0, "Cloud playlist created"),
            Page::PlaylistName { id, .. } => (id, "Cloud playlist renamed"),
            Page::DeletePlaylist { id, .. } => (id, "Cloud playlist deleted"),
            _ => return,
        };
        match event {
            Event::Result(Reply::Managed { managed })
                if managed > 0 && (id == 0 || id == managed) =>
            {
                self.state.notice = notice.into();
                if visible {
                    nav.back();
                    if matches!(page, Page::DeletePlaylist { .. }) {
                        nav.back();
                    }
                }
                nav.invalidate_cloud_page(Page::Manage);
                nav.invalidate_cloud_page(Page::Playlists);
                if let Some((song, name)) = add {
                    // Keep the new destination available for retry if the second request fails.
                    if nav.current().screen == Screen::NetEase(Page::AddTo { id: song.id })
                        && let Some(c) = nav.catalog_mut()
                    {
                        c.playlists.insert(
                            0,
                            crate::netease::Playlist {
                                id: managed,
                                name,
                                editable: true,
                                count: 0,
                                info: String::new(),
                            },
                        );
                        if let Some(offset) = &mut c.more {
                            *offset += 1;
                        }
                        nav.select(1);
                    }
                    self.change_song(song, Some(managed), true);
                }
            }
            Event::Failed(e) => self.state.notice = e.into(),
            _ => self.state.notice = "NetEase request failed".into(),
        }
    }

    pub(super) fn netease_command(&mut self, ui: &AppWindow, command: Command) {
        use Command::*;
        let nav = &mut self.state.navigation;
        match command {
            ToggleReporting => {
                self.state.netease_reporting = !self.state.netease_reporting;
                self.netease.reports.clear();
                self.state.netease.latest_upload = None;
                self.save_settings(ui);
                self.rows_dirty = true;
                return;
            }
            ToggleVisibility => {
                if matches!(
                    nav.current().screen,
                    Screen::NetEase(Page::PlaylistName { id: 0, .. })
                ) && let Some(c) = nav.catalog_mut()
                    && c.pending.is_none()
                {
                    c.public = !c.public;
                    self.rows_dirty = true;
                    ui.invoke_focus_search();
                }
                return;
            }
            SubmitPlaylist => return self.submit_cloud_playlist(ui),
            Search
                if matches!(
                    nav.current().screen,
                    Screen::NetEase(Page::PlaylistName { .. })
                ) =>
            {
                return self.submit_cloud_playlist(ui);
            }
            Favorite => return self.request_favorite(true),
            CheckLikes => return self.load_likes(),
            Edit { .. } | ToggleLike(_) | Enqueue(_) | Dequeue | Details | CopyLink => {
                return self.song_action(ui, command);
            }
            Refill => return self.refill_fm(),
            Load(id) => return self.load_netease(id),
            Play(_) | Resume => unreachable!("selection is handled by the reducer"),
            Search => {
                nav.select(0);
                let Some(list) = nav.catalog_mut() else {
                    return;
                };
                if list.query.trim().is_empty() {
                    ui.invoke_focus_search();
                    return;
                }
                let query = std::mem::take(&mut list.query);
                self.update_search_history(&query, false);
                self.netease_edit(query);
                ui.invoke_focus_screen();
            }
            SignIn => {
                nav.open(Screen::NetEase(Page::Login));
                if let Some(list) = nav.catalog_mut() {
                    list.message = "Getting QR code…";
                }
                ui.set_netease_qr(Default::default());
                self.netease.check_at = None;
            }
            SignOut | Restore => {
                if self.state.netease.account_busy {
                    return;
                }
                let logout = matches!(command, SignOut);
                if logout {
                    self.finish_netease_report("interrupt");
                    self.flush_netease_report();
                }
                self.netease.checked = true;
                match self.netease.send(if logout {
                    Request::Logout
                } else {
                    Request::Restore
                }) {
                    Ok(token) => {
                        self.netease.account = Some((token, logout));
                        self.state.netease.account_busy = true;
                    }
                    Err(error) => self.state.notice = error.into(),
                }
                self.rows_dirty = true;
                return;
            }
            Open(page) => {
                if nav.current().screen == Screen::NetEase(page.clone()) {
                    return;
                }
                let target = match page {
                    Page::PlaylistName { id: 0, .. }
                        if matches!(nav.current().screen, Screen::NetEase(Page::AddTo { .. })) =>
                    {
                        nav.current()
                            .catalog
                            .as_ref()
                            .and_then(|c| c.action.clone())
                    }
                    Page::AddTo { id } | Page::ConfirmRemove { id, .. } => {
                        let Some(song) = nav
                            .current()
                            .catalog
                            .as_ref()
                            .and_then(|n| n.action.as_ref())
                            .filter(|s| s.id == id)
                        else {
                            return;
                        };
                        Some(song.clone())
                    }
                    _ => None,
                };
                nav.open(Screen::NetEase(page));
                if let Some(n) = nav.catalog_mut() {
                    n.action = target;
                }
                if let Screen::NetEase(Page::PlaylistName { name, .. }) =
                    nav.current().screen.clone()
                    && let Some(n) = nav.catalog_mut()
                {
                    n.query = name;
                }
                ui.invoke_focus_screen();
            }
            More => {}
        }
        let entry = self.state.navigation.current();
        if let Screen::NetEase(page) = &entry.screen
            && let Some(request) = entry.catalog.as_ref().and_then(|c| c.request(page))
        {
            self.request_netease(request);
        }
    }

    fn signed_out(&mut self) {
        if self.state.netease_active() {
            if !self.state.video_active && self.state.podcasts.active.is_none() {
                self.handoff += 1;
                self.pending_media = None;
                let _ = self.engine.send(AudioCommand::Stop {
                    handoff: self.handoff,
                });
            }
            self.state.current = None;
            self.state.status = PlaybackStatus::Stopped;
            self.state.position = 0.0;
            self.state.queue = Default::default();
            self.state.lyrics_visible = false;
            self.media.invalidate();
        }
        self.netease = NetEase {
            checked: true,
            ..Default::default()
        };
        self.state.netease = Default::default();
        self.state.navigation.select(0);
        self.state.notice =
            if crate::app::netease_state::NetEaseState::clear_resume(&self.directory).is_ok() {
                "Signed out"
            } else {
                "Signed out, but could not remove saved queue"
            }
            .into();
        self.state.netease.load_resume(&self.directory, 0);
        self.rows_dirty = true;
    }

    fn request_netease(&mut self, request: Request) {
        let Some(n) = self.state.navigation.catalog_mut() else {
            return;
        };
        n.error = None;
        self.rows_dirty = true;
        match self.netease.send(request) {
            Ok(token) => n.pending = Some(token),
            Err(error) => {
                n.pending = None;
                n.error = Some(error);
            }
        }
    }

    pub(super) fn leave_netease(&mut self) {
        self.finish_netease_report("ui");
        self.unqueue_netease_next();
        if let Some(service) = &self.netease.service {
            service.cancel_media();
        }
        self.netease.next = None;
        self.netease.media = None;
        self.netease.file = None;
        self.netease.bitrate_kbps = 0;
    }

    fn refill_fm(&mut self) {
        if self.state.netease.fm
            && self.state.netease_active()
            && self.state.netease.fm_pending.is_none()
        {
            match self.netease.send(Request::Fm) {
                Ok(token) => self.state.netease.fm_pending = Some(token),
                Err(error) => self.state.notice = error.into(),
            }
            self.rows_dirty = true;
        }
    }

    fn load_netease(&mut self, id: usize) {
        let Some(song) = self.state.netease.song(id) else {
            return;
        };
        let request = Request::Play {
            id: song.id,
            art: song.art.clone(),
        };
        let prepared = self.take_netease_next(id, song.id);
        if prepared.is_some() {
            self.finish_netease_report("ui");
        } else {
            self.leave_netease();
        }
        self.failed_prefetch = None;
        self.leave_podcast();
        self.practice.set_enabled(false);
        self.cancel_gapless_prefetch();
        self.save_video_progress(true);
        self.playback_session = None;
        self.media.invalidate();
        self.pending_media = None;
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
        if let Some(next) = prepared {
            self.adopt_netease_next(next, false);
        } else {
            match self.netease.send(request) {
                Ok(token) => self.netease.media = Some(token),
                Err(error) => return self.media_error(error.into()),
            }
        }
        if self.state.queue.position + 3 >= self.state.queue.order.len() {
            self.refill_fm();
        }
    }

    fn netease_media(&mut self, event: Event) {
        let Some(id) = self.state.current.filter(|_| self.state.netease_active()) else {
            return;
        };
        match event {
            Event::Audio(file, bitrate_kbps) => {
                self.netease.bitrate_kbps = bitrate_kbps;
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
                if self.state.position > 0.0
                    && let Some(PendingMedia::Music { seek, .. }) = &mut self.pending_media
                {
                    *seek = Some(self.state.position);
                }
            }
            Event::Artwork(data) => {
                if let Some(track) = &mut self.state.netease.playing {
                    track.artwork = data;
                    self.artwork.cancel();
                    self.last_track = None;
                    self.media.invalidate();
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
        self.flush_netease_report();
        if let Some(covers) = &self.netease.covers
            && let Some(pixels) = covers.poll(self.netease.details.as_ref().map(|s| s.id))
        {
            let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                pixels.as_raw(),
                pixels.width(),
                pixels.height(),
            );
            ui.set_details_artwork(slint::Image::from_rgba8(buffer));
        }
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
        if self.handle_report(token, &event) {
            return;
        }
        if self.netease.media == Some(token) {
            self.netease_media(event);
            return;
        }
        if self
            .netease
            .next
            .as_ref()
            .is_some_and(|next| next.request == token)
        {
            self.netease_next_event(event);
            return;
        }
        if self.state.netease.likes_pending == Some(token)
            || self
                .netease
                .change
                .as_ref()
                .is_some_and(|change| change.token == token)
        {
            self.song_action_result(token, event);
            return;
        }
        if self
            .state
            .netease
            .management
            .as_ref()
            .is_some_and(|m| m.token == token)
        {
            return self.playlist_result(token, event);
        }
        if let Some((item, desired)) = self.state.netease.favorite_requests.remove(&token) {
            self.rows_dirty = true;
            match event {
                Event::Result(Reply::Favorite { favorite, saved })
                    if favorite == item.id() && desired.is_none_or(|v| v == saved) =>
                {
                    self.state.netease.favorites.insert(item, saved);
                    if desired.is_some() {
                        self.state.navigation.invalidate_cloud_page(item.page());
                    }
                }
                Event::Failed(error) => {
                    self.state.notice = error.into();
                }
                _ => self.state.notice = "NetEase request failed".into(),
            }
            return;
        }
        if self.state.netease.fm_pending == Some(token) {
            self.state.netease.fm_pending = None;
            self.rows_dirty = true;
            if let Event::Result(Reply::Songs { songs, .. }) = event {
                self.state.extend_fm(songs);
            } else if self.state.netease.fm && self.state.netease_active() {
                self.state.notice = "NetEase request failed".into();
            }
            return;
        }
        if let Some((pending, logout)) = self.netease.account
            && pending == token
        {
            self.netease.account = None;
            self.state.netease.account_busy = false;
            self.state.netease.restore_failed = false;
            self.rows_dirty = true;
            match event {
                Event::Result(Reply::Login { status: 0, .. }) if logout => self.signed_out(),
                Event::Result(Reply::Login { status: 0, .. }) => {
                    self.state.netease.load_resume(&self.directory, 0);
                    self.state.notice.clear();
                }
                Event::Result(Reply::Login {
                    status: 803,
                    user: Some(name),
                    uid,
                    ..
                }) if !logout => {
                    self.state.netease.user = Some(name);
                    self.state.netease.load_resume(&self.directory, uid);
                    self.state.notice.clear();
                }
                Event::Failed(error) => {
                    self.state.netease.restore_failed = !logout && error != "Sign in again"
                        || logout && self.state.netease.user.is_none();
                    self.state.notice = error.into();
                }
                _ => self.state.notice = "NetEase request failed".into(),
            }
            return;
        }
        // Reuse the user's history read. Never synthesize rows or retry a play.
        let event = match event {
            Event::Result(Reply::Recent { songs, play_times }) => {
                self.observe_recent(&play_times);
                Event::Result(Reply::Songs {
                    songs,
                    more: false,
                    offset: None,
                })
            }
            other => other,
        };
        let nav = &mut self.state.navigation;
        let visible = nav
            .current()
            .catalog
            .as_ref()
            .is_some_and(|c| c.pending == Some(token));
        // A confirmation already sent by the phone still changes the SDK session.
        if let Event::Result(Reply::Login {
            status: 803,
            user: Some(user),
            uid,
            remembered,
        }) = event
        {
            self.state.netease.user = Some(user);
            self.state.netease.load_resume(&self.directory, uid);
            if visible {
                nav.back();
            }
            self.rows_dirty = true;
            self.state.notice = if remembered {
                "Signed in"
            } else {
                "Signed in for this session"
            }
            .into();
            return;
        }
        let Some(n) = nav.catalog_response(token) else {
            return;
        };
        n.pending = None;
        self.rows_dirty |= visible;
        match event {
            Event::Result(Reply::Qr { qr }) if visible => {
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
            }) if visible => {
                if status == 802 {
                    n.message = "Confirm on your phone";
                }
                self.netease.check_at = Some(Instant::now() + Duration::from_secs(2));
            }
            Event::Result(Reply::Artists {
                artists,
                more,
                offset,
            }) => {
                n.artists.extend(artists);
                n.more = (more && offset > n.more.unwrap_or(0)).then_some(offset);
                n.message = "No artists found";
            }
            Event::Result(Reply::Albums {
                albums,
                more,
                offset,
            }) => {
                n.albums.extend(albums);
                n.more = (more && offset > n.more.unwrap_or(0)).then_some(offset);
                n.message = "No albums found";
            }
            Event::Result(Reply::Ranking { ranking }) => {
                (n.songs, n.plays) = ranking
                    .into_iter()
                    .map(|item| (item.song, item.plays))
                    .unzip();
            }
            Event::Result(Reply::Songs {
                songs,
                more,
                offset,
            }) => {
                n.songs.extend(songs);
                let next = offset.unwrap_or(n.songs.len());
                n.more = (more && next > n.more.unwrap_or(0)).then_some(next);
                if n.songs.is_empty() {
                    n.message = "No matching songs"
                }
            }
            Event::Result(Reply::Comments {
                comments,
                offset,
                more,
            }) => {
                // New comments can shift the boundary while paging.
                let mut ids = n
                    .comments
                    .iter()
                    .map(|item| item.id)
                    .collect::<std::collections::HashSet<_>>();
                n.comments.extend(
                    comments
                        .into_iter()
                        .filter(|item| ids.insert(item.id))
                        .map(std::sync::Arc::new),
                );
                n.more = (more && offset > n.more.unwrap_or(0)).then_some(offset);
            }
            Event::Result(Reply::Tags { tags }) => n.tags = tags,
            Event::Result(Reply::Playlists {
                lists,
                more,
                offset,
            }) => {
                n.playlists.extend(lists);
                let next = offset.unwrap_or(n.playlists.len());
                n.more = (more && next > n.more.unwrap_or(0)).then_some(next);
                n.message = "No playlists found";
            }
            Event::Failed(error) => {
                if visible {
                    ui.set_netease_qr(Default::default());
                }
                n.error = Some(error);
            }
            _ => n.error = Some("NetEase request failed"),
        }
    }

    pub(super) fn sync_netease(&mut self, ui: &AppWindow, screen: &Screen, changed: bool) {
        if let Screen::NetEase(page) = screen
            && (*page != Page::Playlists || self.state.netease.user.is_some())
            && self
                .state
                .navigation
                .current()
                .catalog
                .as_ref()
                .is_some_and(|c| c.stale)
        {
            self.state.navigation.select(0);
            if let Some(c) = self.state.navigation.catalog_mut() {
                *c = Default::default();
                if let Some(request) = c.request(page) {
                    self.request_netease(request);
                }
            }
        }
        if changed {
            self.request_favorite(false);
            if let Screen::NetEase(Page::ReadComment(item)) = screen {
                let author = |value: &str| {
                    if value.is_empty() {
                        self.text("Anonymous listener")
                    } else {
                        value.into()
                    }
                };
                let likes = translate(self.state.language, "{0} likes")
                    .replace("{0}", &item.upvotes.to_string());
                ui.set_comment_data(crate::ui::CommentData {
                    author: author(&item.author),
                    text: item.text.as_str().into(),
                    meta: if item.date.is_empty() {
                        likes
                    } else {
                        format!("{}   ·   {}", item.date, likes)
                    }
                    .into(),
                    quote: item.quote.as_str().into(),
                    quoted_author: author(&item.quoted_author),
                });
                ui.set_comment_scroll(0.);
            }
            if screen.is_netease_search() {
                if let Some(n) = &self.state.navigation.current().catalog {
                    ui.set_search_text(n.query.as_str().into());
                }
            } else if *screen == Screen::Search {
                ui.set_search_text(self.state.query.as_str().into());
            } else if matches!(
                screen,
                Screen::NetEase(Page::Home | Page::Listening | Page::Playlists)
            ) {
                if !matches!(
                    self.state.notice.as_str(),
                    "Signed in" | "Signed in for this session"
                ) {
                    self.state.notice.clear();
                }
                if !self.netease.checked {
                    self.netease_command(ui, Command::Restore);
                }
            }
            if *screen != Screen::NetEase(Page::Login) {
                self.netease.check_at = None;
                ui.set_netease_qr(Default::default());
            }
        }
        if *screen == Screen::NetEase(Page::Login)
            && let Some(n) = &self.state.navigation.current().catalog
        {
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
