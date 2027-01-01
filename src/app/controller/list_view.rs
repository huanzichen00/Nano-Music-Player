//! Render menu rows and the ordered local-song suffix of desktop lists.
use super::*;
use crate::app::{navigation::NetEasePage, netease_state::Command as Cloud, state::Row};

impl Controller {
    pub(super) fn publish_list(&mut self, ui: &AppWindow, screen: &Screen) {
        let (source_rows, songs) = if screen.is_statistics() {
            (self.sync_statistics_view(ui), Vec::new())
        } else {
            self.statistics_artists.clear();
            self.statistics_detail_artwork = None;
            self.state.list_parts()
        };
        self.row_artwork = source_rows.iter().map(|row| row.artwork_id).collect();
        self.thumbnails.bind_rows(self.row_artwork.iter().copied());
        let podcast_styles = self.podcast_row_styles(&source_rows);
        let mut rows = Vec::with_capacity(source_rows.len() + songs.len());
        for (index, row) in source_rows.into_iter().enumerate() {
            rows.push(self.menu_row(screen, row, podcast_styles.get(&index)));
        }
        // Song titles and artists are user metadata, even if they match a catalog key.
        rows.extend(songs.iter().map(|&id| {
            let track = &self.state.tracks[id];
            LibraryRow {
                title: track.title.as_str().into(),
                subtitle: track.artist.as_str().into(),
                ..Default::default()
            }
        }));
        self.published_songs = songs;
        self.library_rows = Rc::new(VecModel::from(rows));
        ui.set_rows(self.library_rows.clone().into());
        self.last_query.clone_from(&self.state.query);
        self.rows_dirty = false;
    }

    fn menu_row(
        &self,
        screen: &Screen,
        row: Row,
        podcast: Option<&(i32, Option<slint::Image>)>,
    ) -> LibraryRow {
        let metadata_rows = matches!(
            screen,
            Screen::Groups(Group::Artists | Group::Albums | Group::Genres)
                | Screen::Artist(_)
                | Screen::Songs(_)
                | Screen::Search
                | Screen::Videos
        );
        let setting = self.state.is_settings_list()
            || matches!(row.target, Target::NetEase(Cloud::ToggleReporting));
        let toggle = self.state.setting_toggle(&row.target);
        LibraryRow {
            setting,
            toggle: setting && toggle.is_some(),
            checked: self.state.setting_selected(&row.target) || toggle.unwrap_or(false),
            value: self.text(&self.state.setting_value(&row.target)),
            icon: podcast
                .map(|style| style.0)
                .unwrap_or_else(|| icon(&row.target, screen)),
            title: if matches!(row.target, Target::SearchHistory(_))
                || matches!(
                    row.target,
                    Target::NetEase(
                        Cloud::Play(_)
                            | Cloud::Edit { enabled: true, .. }
                            | Cloud::Open(
                                NetEasePage::ReadComment(_)
                                    | NetEasePage::Popular { tag: Some(_) }
                                    | NetEasePage::Artist { .. }
                                    | NetEasePage::Album { .. }
                                    | NetEasePage::Tracks { .. }
                            )
                    )
                )
                || matches!(&row.target,Target::NetEase(Cloud::Open(NetEasePage::PlaylistName{id,..})) if *id!=0)
                || screen.is_statistics()
                || *screen == Screen::LyricSongs
                || (matches!(screen, Screen::LyricsSearch(_))
                    && matches!(&row.target, Target::Screen(Screen::LyricSongs)))
                || matches!(
                    &row.target,
                    Target::PlayVideo(_)
                        | Target::Podcast(crate::podcast::Action::Play(..))
                        | Target::Screen(Screen::Podcasts(
                            crate::app::navigation::PodcastPage::Feed(_)
                        ))
                )
                || (metadata_rows && !matches!(&row.target, Target::Action(_)))
                || matches!(
                    &row.target,
                    Target::Screen(Screen::Songs(Filter::Playlist { .. }))
                ) {
                row.title.into()
            } else {
                self.text(&row.title)
            },
            subtitle: if matches!(
                row.target,
                Target::NetEase(
                    Cloud::Play(_)
                        | Cloud::Open(_)
                        | Cloud::Edit { .. }
                        | Cloud::SubmitPlaylist
                        | Cloud::Resume
                )
            ) {
                row.subtitle.into()
            } else if matches!(row.target, Target::FindLyrics(_)) {
                i18n::notice(self.state.language, &row.subtitle).into()
            } else if matches!(row.target, Target::Action(Action::AutomaticLyrics)) {
                self.text(&row.subtitle)
            } else if let Target::Shortcut(action) = row.target {
                self.text(&self.dispatcher.keymap.labels(action))
            } else if matches!(screen, Screen::Groups(Group::Playlists)) {
                i18n::notice(self.state.language, &row.subtitle).into()
            } else {
                if screen.is_statistics()
                    || metadata_rows
                    || *screen == Screen::LyricSongs
                    || (matches!(screen, Screen::LyricsSearch(_))
                        && matches!(row.target, Target::Screen(Screen::LyricSongs)))
                    || matches!(
                        row.target,
                        Target::Translation(crate::translation::Command::Translate)
                    ) && self.state.current.is_some()
                    || (*screen == Screen::Music
                        && matches!(row.target, Target::Screen(Screen::NowPlaying)))
                    || matches!(
                        screen,
                        Screen::Lyrics(_) | Screen::Languages | Screen::Fonts
                    )
                {
                    row.subtitle.into()
                } else {
                    self.text(&row.subtitle)
                }
            },
            artwork: if let Some(image) = podcast.and_then(|style| style.1.clone()) {
                image
            } else if let Target::PlayVideo(id) = row.target {
                self.state
                    .videos
                    .get(id)
                    .and_then(|video| self.video_thumbnails.cached(&video.path))
                    .unwrap_or_default()
            } else {
                row.artwork_id
                    .and_then(|id| self.thumbnails.cached(id))
                    .unwrap_or_default()
            },
            show_artwork: matches!(
                row.target,
                Target::PlayVideo(_)
                    | Target::Screen(Screen::Podcasts(crate::app::navigation::PodcastPage::Feed(
                        _
                    )))
            ) || (!matches!(row.target, Target::Action(_))
                && matches!(
                    screen,
                    Screen::Groups(
                        crate::app::navigation::Group::Artists
                            | crate::app::navigation::Group::Albums
                    ) | Screen::Artist(_)
                )),
            chevron: matches!(
                row.target,
                Target::Screen(_)
                    | Target::NetEase(Cloud::Open(_) | Cloud::SignIn)
                    | Target::RefreshStatistics
                    | Target::Shortcut(_)
                    | Target::GeniusPreview
                    | Target::Action(
                        Action::ConfigureDeepSeek
                            | Action::ManageLyrics
                            | Action::ImportLyrics
                            | Action::ImportFolder
                            | Action::ImportVideos
                            | Action::NewPlaylist
                            | Action::EditPlaylist
                            | Action::Search
                    )
            ) && !(*screen == Screen::Music
                && matches!(row.target, Target::Screen(Screen::NowPlaying))),
            font_family: if let Target::Font(font) = row.target {
                font.family().into()
            } else {
                "".into()
            },
        }
    }
}

fn icon(target: &Target, screen: &Screen) -> i32 {
    match (target, screen) {
        (Target::SearchHistory(_), _) => 24,
        (Target::PlayVideo(_), _) => 9,
        (Target::NetEase(Cloud::Open(NetEasePage::Listening | NetEasePage::Ranking { .. })), _) => {
            22
        }
        (Target::NetEase(Cloud::Play(_)), _) => 12,
        (Target::NetEase(Cloud::ToggleLike(true) | Cloud::Open(NetEasePage::Liked)), _) => 13,
        (Target::NetEase(Cloud::ToggleLike(false)), _) => 17,
        (Target::NetEase(Cloud::Open(NetEasePage::Similar { .. })), _) => 5,
        (
            Target::NetEase(
                Cloud::Enqueue(_)
                | Cloud::Edit { enabled: true, .. }
                | Cloud::Open(NetEasePage::AddTo { .. }),
            ),
            _,
        ) => 2,
        (
            Target::NetEase(
                Cloud::Dequeue
                | Cloud::Edit { enabled: false, .. }
                | Cloud::Open(NetEasePage::ConfirmRemove { .. }),
            ),
            _,
        ) => 18,
        (Target::NetEase(Cloud::Open(NetEasePage::Discover)), _) => 21,
        (Target::NetEase(Cloud::Open(NetEasePage::Charts)), _) => 22,
        (Target::NetEase(Cloud::Open(NetEasePage::TopArtists)), _) => 3,
        (Target::NetEase(Cloud::Open(NetEasePage::Regions | NetEasePage::Releases { .. })), _) => 4,
        (Target::NetEase(Cloud::Open(NetEasePage::Comments { .. })), _) => 23,
        (Target::NetEase(Cloud::Resume), _) => 2,
        (Target::NetEase(Cloud::Favorite), _) => 13,
        (Target::NetEase(Cloud::Open(NetEasePage::SavedArtists)), _) => 3,
        (Target::NetEase(Cloud::Open(NetEasePage::SavedAlbums)), _) => 4,
        (
            Target::NetEase(Cloud::Open(NetEasePage::Manage | NetEasePage::PlaylistName { .. })),
            _,
        ) => 2,
        (Target::NetEase(Cloud::Open(NetEasePage::DeletePlaylist { .. })), _) => 18,
        (Target::NetEase(Cloud::Details), _) => 19,
        (Target::NetEase(Cloud::CopyLink), _) => 20,
        (Target::NetEase(Cloud::Open(NetEasePage::Daily)), _) => 14,
        (Target::NetEase(Cloud::Open(NetEasePage::Fm)), _) => 15,
        (Target::NetEase(Cloud::Open(NetEasePage::Recent)), _) => 16,
        (Target::Screen(Screen::NetEase(NetEasePage::SearchArtists)), _)
        | (Target::NetEase(Cloud::Open(NetEasePage::Artist { .. })), _) => 3,
        (Target::Screen(Screen::NetEase(NetEasePage::SearchAlbums)), _)
        | (Target::NetEase(Cloud::Open(NetEasePage::Album { .. })), _) => 4,
        (Target::Screen(Screen::NetEase(NetEasePage::Queue | NetEasePage::SearchPlaylists)), _)
        | (
            Target::NetEase(Cloud::Open(
                NetEasePage::Playlists
                | NetEasePage::Popular { .. }
                | NetEasePage::Tags
                | NetEasePage::Recommended
                | NetEasePage::Tracks { .. },
            )),
            _,
        ) => 2,
        (Target::Screen(Screen::NetEase(_)), _)
        | (Target::NetEase(Cloud::Open(NetEasePage::Top { .. })), _) => 5,
        (Target::GeniusPreview, _) => 1,
        (Target::Screen(Screen::NowPlaying), Screen::Music) => 8,
        (Target::Screen(Screen::Groups(Group::Playlists)), Screen::Music) => 2,
        (Target::Screen(Screen::Groups(Group::Artists)), Screen::Music) => 3,
        (Target::Screen(Screen::Groups(Group::Albums)), Screen::Music) => 4,
        (Target::Screen(Screen::Songs(Filter::All)), Screen::Music) => 5,
        (Target::Screen(Screen::Groups(Group::Genres)), Screen::Music) => 6,
        (
            Target::Screen(Screen::Songs(
                Filter::TopRated
                | Filter::SmartPlaylist(
                    crate::library::statistics::SmartPlaylist::MostPlayed
                    | crate::library::statistics::SmartPlaylist::RecentlyAdded
                    | crate::library::statistics::SmartPlaylist::NeverPlayed,
                ),
            )),
            _,
        ) => 7,
        (Target::Screen(Screen::Songs(_)), Screen::Groups(Group::Playlists)) => 2,
        _ => 0,
    }
}
