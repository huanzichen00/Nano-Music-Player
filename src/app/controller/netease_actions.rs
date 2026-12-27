use super::*;

pub(super) struct Change {
    pub token: u64,
    song: Song,
    enabled: bool,
    playlist: Option<u64>,
}

impl Controller {
    // Pin the selected song. Playback may move on while the menu is open.
    pub(in crate::app::controller) fn open_song_actions(&mut self, ui: &AppWindow) -> bool {
        let entry = self.state.navigation.current();
        let selected = if ui.get_track_details_open() {
            self.netease.details.as_ref()
        } else if entry.screen == Screen::NowPlaying && self.state.netease_lyrics_active() {
            self.state
                .current
                .and_then(|id| self.state.netease.song(id))
        } else {
            self.state.selected_netease_song()
        };
        let Some(song) = selected.cloned() else {
            return false;
        };
        let queue_id = if entry.screen == Screen::NetEase(Page::Queue) {
            self.state.queue.order.get(entry.selected).copied()
        } else {
            None
        };
        let source_playlist = match &entry.screen {
            Screen::NetEase(Page::Tracks {
                id,
                name,
                editable: true,
            }) => Some((*id, name.clone())),
            _ => None,
        };
        let on_actions = matches!(entry.screen, Screen::NetEase(Page::Actions { .. }));
        self.close_track_details(ui);
        if !on_actions {
            self.state.navigation.open(Screen::NetEase(Page::Actions {
                id: song.id,
                name: song.title.clone(),
            }));
            if let Some(n) = self.state.navigation.catalog_mut() {
                n.action = Some(song);
                n.queue_id = queue_id;
                n.source_playlist = source_playlist;
            }
        }
        if self.state.netease.user.is_some() && self.state.netease.likes.is_none() {
            self.load_likes();
        }
        self.rows_dirty = true;
        self.sync(ui);
        ui.invoke_focus_screen();
        true
    }

    pub(super) fn load_likes(&mut self) {
        if self.state.netease.user.is_none() || self.state.netease.likes_pending.is_some() {
            return;
        }
        match self.netease.send(Request::Likes) {
            Ok(token) => self.state.netease.likes_pending = Some(token),
            Err(error) => self.state.notice = error.into(),
        }
        self.rows_dirty = true;
    }

    pub(super) fn song_action(&mut self, ui: &AppWindow, command: Command) {
        let entry = self.state.navigation.current();
        let Some(n) = entry.catalog.as_ref() else {
            return;
        };
        let Some(song) = n.action.clone() else {
            return;
        };
        match command {
            Command::Details => self.toggle_track_details(ui),
            Command::CopyLink => {
                if let Some(context) =
                    slint::private_unstable_api::re_exports::WindowInner::from_pub(ui.window())
                        .try_context()
                {
                    context.platform().set_clipboard_text(
                        &format!("https://music.163.com/song?id={}", song.id),
                        slint::platform::Clipboard::DefaultClipboard,
                    );
                    self.state.notice = "Song link copied".into();
                }
            }
            Command::Enqueue(next) => {
                self.state.enqueue_netease(song, next);
                self.state.navigation.back();
            }
            Command::Dequeue => {
                if self.state.netease_active()
                    && let Some(id) = n.queue_id
                    && self.state.netease.song(id).is_some_and(|s| s.id == song.id)
                    && self.can_remove_netease_slot(id)
                    && self.state.queue.remove_other(id)
                {
                    self.state.navigation.back();
                    self.state.navigation.select(
                        self.state
                            .navigation
                            .selected()
                            .min(self.state.queue.order.len().saturating_sub(1)),
                    );
                    self.state.notice = "Removed from queue".into();
                }
            }
            Command::Edit { playlist, enabled } => {
                let valid = match entry.screen {
                    Screen::NetEase(Page::AddTo { id }) => {
                        enabled
                            && id == song.id
                            && n.playlists.iter().any(|p| p.id == playlist && p.editable)
                    }
                    Screen::NetEase(Page::ConfirmRemove {
                        id,
                        playlist: source,
                        ..
                    }) => !enabled && source == playlist && id == song.id,
                    _ => false,
                };
                if valid {
                    self.change_song(song, Some(playlist), enabled);
                }
            }
            Command::ToggleLike(was_liked) => {
                if self.state.netease.user.is_none()
                    || self.state.netease.changing
                    || self
                        .state
                        .netease
                        .likes
                        .as_ref()
                        .is_none_or(|likes| likes.contains(&song.id) != was_liked)
                {
                    return;
                }
                self.change_song(song, None, !was_liked);
            }
            _ => return,
        }
        self.rows_dirty = true;
    }

    pub(super) fn change_song(&mut self, song: Song, playlist: Option<u64>, enabled: bool) {
        if self.state.netease.user.is_none()
            || self.state.netease.changing
            || self
                .state
                .netease
                .management
                .as_ref()
                .is_some_and(|m| m.add.is_some())
            || self.state.netease.account_busy
        {
            return;
        }
        let id = song.id;
        let request = match playlist {
            Some(playlist) => Request::Edit {
                id,
                playlist,
                enabled,
            },
            None => Request::Like { id, enabled },
        };
        match self.netease.send(request) {
            Ok(token) => {
                self.netease.change = Some(Change {
                    token,
                    song,
                    enabled,
                    playlist,
                });
                self.state.netease.changing = true;
            }
            Err(error) => self.state.notice = error.into(),
        }
    }

    pub(super) fn song_action_result(&mut self, token: u64, event: Event) {
        self.rows_dirty = true;
        if self.state.netease.likes_pending == Some(token) {
            self.state.netease.likes_pending = None;
            match event {
                Event::Result(Reply::Likes { likes }) => {
                    self.state.netease.likes = Some(likes.into_iter().collect())
                }
                Event::Failed(error) => self.state.notice = error.into(),
                _ => self.state.notice = "NetEase request failed".into(),
            }
            return;
        }
        let Some(change) = self.netease.change.take() else {
            return;
        };
        self.state.netease.changing = false;
        match event {
            Event::Result(Reply::Changed { changed, enabled })
                if changed == change.song.id && enabled == change.enabled =>
            {
                let nav = &mut self.state.navigation;
                nav.update_cloud_list(change.playlist, &change.song, enabled);
                if let Some(playlist) = change.playlist {
                    match nav.current().screen {
                        Screen::NetEase(Page::AddTo { id }) if enabled && changed == id => {
                            nav.back()
                        }
                        Screen::NetEase(Page::ConfirmRemove {
                            id,
                            playlist: source,
                            ..
                        }) if !enabled && changed == id && playlist == source => {
                            nav.back();
                            if matches!(nav.current().screen,Screen::NetEase(Page::Actions{id,..}) if id==changed)
                            {
                                nav.back();
                            }
                        }
                        _ => {}
                    }
                    self.state.notice = if enabled {
                        "Added to playlist"
                    } else {
                        "Removed from playlist"
                    }
                    .into();
                    return;
                }
                if let Some(likes) = self.state.netease.likes.as_mut() {
                    if enabled {
                        likes.insert(changed);
                    } else {
                        likes.remove(&changed);
                    }
                }

                self.state.notice = if enabled {
                    "Added to liked songs"
                } else {
                    "Removed from liked songs"
                }
                .into();
            }
            Event::Failed(error) => self.state.notice = error.into(),
            _ => self.state.notice = "NetEase request failed".into(),
        }
    }
}
