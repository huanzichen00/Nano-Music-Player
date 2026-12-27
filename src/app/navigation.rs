#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Group {
    Artists,
    Albums,
    Genres,
    Playlists,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    All,
    TopRated,
    Album {
        name: String,
        artist: Option<String>,
    },
    Genre(String),
    Playlist {
        id: i64,
        name: String,
    },
    SmartPlaylist(crate::library::statistics::SmartPlaylist),
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    Statistics {
        name: String,
        album_order: bool,
        paths: std::sync::Arc<std::collections::BTreeSet<std::path::PathBuf>>,
    },
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatisticsPage {
    Home,
    Overview,
    Artists,
    Albums,
    Tracks,
    Recent,
    Daily,
    Range,
    ArtistImages,
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
impl StatisticsPage {
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Statistics",
            Self::Overview => "Overview",
            Self::Artists => "Top Artists",
            Self::Albums => "Top Albums",
            Self::Tracks => "Top Tracks",
            Self::Recent => "Recently Played",
            Self::Daily => "Daily Plays",
            Self::Range => "Time Range",
            Self::ArtistImages => "Artist Images",
        }
    }
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatisticsGroup {
    pub name: String,
    /// Some for an album, None for an artist.
    pub artist: Option<String>,
    pub paths: std::sync::Arc<std::collections::BTreeSet<std::path::PathBuf>>,
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
impl StatisticsGroup {
    pub fn filter(&self) -> Filter {
        Filter::Statistics {
            name: self.name.clone(),
            album_order: self.artist.is_some(),
            paths: self.paths.clone(),
        }
    }
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatisticsDetailPage {
    Summary,
    Albums,
    Tracks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Display,
    DisplayMode,
    WindowSize,
    Playback,
    ReplayGain,
    ReplayGainPreamp,
    Lyrics,
    Translation,
    TranslationLanguage,
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetEasePage {
    Home,
    Search,
    SearchArtists,
    SearchAlbums,
    SearchPlaylists,
    Manage,
    PlaylistName {
        id: u64,
        name: String,
    },
    DeletePlaylist {
        id: u64,
        name: String,
    },
    SavedArtists,
    SavedAlbums,
    Discover,
    Comments {
        id: u64,
        hot: bool,
    },
    ReadComment(std::sync::Arc<crate::netease::Comment>),
    Charts,
    Tags,
    Popular {
        tag: Option<String>,
    },
    TopArtists,
    Regions,
    Releases {
        area: &'static str,
        label: &'static str,
    },
    Credits(Vec<crate::netease::Credit>),
    Artist {
        id: u64,
        name: String,
    },
    Top {
        id: u64,
        name: String,
    },
    Album {
        id: u64,
        name: String,
    },
    Login,
    Actions {
        id: u64,
        name: String,
    },
    AddTo {
        id: u64,
    },
    ConfirmRemove {
        id: u64,
        playlist: u64,
        name: String,
    },
    Similar {
        id: u64,
    },
    Liked,
    Daily,
    Recommended,
    Fm,
    Recent,
    Listening,
    Ranking {
        weekly: bool,
    },
    Playlists,
    Tracks {
        id: u64,
        name: String,
        editable: bool,
    },
    Queue,
}

#[cfg(not(any(target_os = "ios", feature = "mobile")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PodcastPage {
    Home,
    Feed(i64),
    Latest,
    Downloads,
    Continue,
    Episode(i64),
    Playing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    Statistics(StatisticsPage),
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    StatisticsDetail {
        group: StatisticsGroup,
        page: StatisticsDetailPage,
    },
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    NetEase(NetEasePage),
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    Podcasts(PodcastPage),
    Home,
    Music,
    Videos,
    VideoPlaying,
    Groups(Group),
    Artist(String),
    Songs(Filter),
    Search,
    NowPlaying,
    Settings,
    SettingsSection(SettingsSection),
    Shortcuts,
    Lyrics(usize),
    LyricSongs,
    LyricsSearch(usize),
    Languages,
    Fonts,
    Placeholder(String),
}

impl Screen {
    /// Normalize search input once per list. Each frontend retains its own ordering.
    pub(crate) fn track_filter(&self, query: &str) -> impl Fn(&crate::library::Track) -> bool + '_ {
        let query = if matches!(self, Self::Search) {
            query.trim().to_lowercase()
        } else {
            String::new()
        };
        move |track| match self {
            Self::Search => track.matches_normalized(&query),
            Self::Artist(name) => track.artist == *name,
            Self::Songs(Filter::Album { name, artist }) => {
                track.album == *name && artist.as_ref().is_none_or(|artist| track.artist == *artist)
            }
            Self::Songs(Filter::Genre(genre)) => track.genre == *genre,
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::Songs(Filter::Statistics { paths, .. }) => paths.contains(&track.path),
            _ => true,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::Statistics(page) => page.title(),
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::StatisticsDetail { group, page } => match page {
                StatisticsDetailPage::Summary => {
                    if group.artist.is_some() {
                        "Album Details"
                    } else {
                        "Artist Details"
                    }
                }
                StatisticsDetailPage::Albums => "Albums",
                StatisticsDetailPage::Tracks => "Top Tracks",
            },
            Self::Home => "iPod",
            Self::Music => "Music",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::NetEase(page) => match page {
                NetEasePage::Home => "NetEase Music",
                NetEasePage::Search => "Search songs",
                NetEasePage::SearchArtists => "Search artists",
                NetEasePage::SearchAlbums => "Search albums",
                NetEasePage::SearchPlaylists => "Search playlists",
                NetEasePage::Comments { hot: false, .. } => "Latest comments",
                NetEasePage::Comments { hot: true, .. } => "Popular comments",
                NetEasePage::ReadComment(_) => "Comment",
                NetEasePage::Manage => "Manage playlists",
                NetEasePage::PlaylistName { id: 0, .. } => "New cloud playlist",
                NetEasePage::PlaylistName { .. } => "Edit playlist name",
                NetEasePage::DeletePlaylist { .. } => "Delete cloud playlist",
                NetEasePage::SavedArtists => "Saved artists",
                NetEasePage::SavedAlbums => "Saved albums",
                NetEasePage::Discover => "Discover music",
                NetEasePage::Charts => "Charts",
                NetEasePage::Tags => "Popular playlists",
                NetEasePage::Popular { tag } => tag.as_deref().unwrap_or("All playlists"),
                NetEasePage::TopArtists => "Popular artists",
                NetEasePage::Regions => "New releases",
                NetEasePage::Releases { label, .. } => label,
                NetEasePage::Credits(_) => "Artists",
                NetEasePage::Artist { name, .. }
                | NetEasePage::Album { name, .. }
                | NetEasePage::Top { name, .. } => name,
                NetEasePage::Login => "Scan to sign in",
                NetEasePage::Actions { name, .. } => name,
                NetEasePage::AddTo { .. } => "Add to playlist",
                NetEasePage::ConfirmRemove { .. } => "Remove from playlist",
                NetEasePage::Similar { .. } => "Similar songs",
                NetEasePage::Liked => "Liked Songs",
                NetEasePage::Daily => "Daily songs",
                NetEasePage::Recommended => "Daily playlists",
                NetEasePage::Fm => "Personal FM",
                NetEasePage::Listening => "NetEase listening",
                NetEasePage::Ranking { weekly: true } => "Weekly ranking",
                NetEasePage::Ranking { weekly: false } => "All-time ranking",
                NetEasePage::Recent => "Recently Played",
                NetEasePage::Playlists => "My playlists",
                NetEasePage::Tracks { name, .. } => name,
                NetEasePage::Queue => "Play Queue",
            },
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::Podcasts(page) => match page {
                PodcastPage::Home | PodcastPage::Feed(_) => "Podcasts",
                PodcastPage::Latest => "Latest Episodes",
                PodcastPage::Downloads => "Downloaded Episodes",
                PodcastPage::Continue => "Continue Listening",
                PodcastPage::Episode(_) => "Episode Details",
                PodcastPage::Playing => "Now Playing",
            },
            Self::Videos => "Videos",
            Self::VideoPlaying => "Now Playing",
            Self::Groups(Group::Artists) => "Artists",
            Self::Groups(Group::Albums) => "Albums",
            Self::Groups(Group::Genres) => "Genres",
            Self::Groups(Group::Playlists) => "Playlists",
            Self::Artist(name) | Self::Placeholder(name) => name,
            Self::Songs(Filter::All) => "Songs",
            Self::Songs(Filter::TopRated) => "My Top Rated",
            Self::Songs(Filter::Album { name, .. }) => name,
            Self::Songs(Filter::Genre(name)) => name,
            Self::Songs(Filter::Playlist { name, .. }) => name,
            Self::Songs(Filter::SmartPlaylist(kind)) => kind.label(),
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::Songs(Filter::Statistics { name, .. }) => name,
            Self::Search => "Search",
            Self::NowPlaying => "Now Playing",
            Self::Settings => "Settings",
            Self::SettingsSection(section) => match section {
                SettingsSection::Display => "Appearance",
                SettingsSection::DisplayMode => "Window Style",
                SettingsSection::WindowSize => "Window Size",
                SettingsSection::Playback => "Playback",
                SettingsSection::ReplayGain => "Volume Leveling",
                SettingsSection::ReplayGainPreamp => "Volume Boost",
                SettingsSection::Lyrics => "Lyrics",
                SettingsSection::Translation => "Song Translation",
                SettingsSection::TranslationLanguage => "Translate To",
            },
            Self::Shortcuts => "Shortcuts",
            Self::Lyrics(_) => "Lyrics for Track",
            Self::LyricSongs => "Choose Song",
            Self::LyricsSearch(_) => "Find Lyrics",
            Self::Languages => "Language",
            Self::Fonts => "Font",
        }
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub fn is_netease_search(&self) -> bool {
        matches!(
            self,
            Self::NetEase(
                NetEasePage::Search
                    | NetEasePage::SearchArtists
                    | NetEasePage::SearchAlbums
                    | NetEasePage::SearchPlaylists
                    | NetEasePage::PlaylistName { .. }
            )
        )
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub fn is_statistics(&self) -> bool {
        matches!(self, Self::Statistics(_) | Self::StatisticsDetail { .. })
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub fn statistics_kind(&self) -> i32 {
        match self {
            Self::Statistics(page) => match page {
                StatisticsPage::Home => 0,
                StatisticsPage::Overview => 1,
                StatisticsPage::Artists => 2,
                StatisticsPage::Albums => 3,
                StatisticsPage::Tracks => 4,
                StatisticsPage::Recent => 5,
                StatisticsPage::Daily => 6,
                StatisticsPage::Range => 7,
                StatisticsPage::ArtistImages => 10,
            },
            Self::StatisticsDetail { group, page } => match page {
                StatisticsDetailPage::Summary => {
                    if group.artist.is_some() {
                        9
                    } else {
                        8
                    }
                }
                StatisticsDetailPage::Albums => 3,
                StatisticsDetailPage::Tracks => 4,
            },
            _ => 0,
        }
    }
}

#[derive(Debug)]
pub struct Entry {
    // Each online list owns its pages, selection and in-flight request.
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) catalog: Option<Box<crate::app::netease_state::Catalog>>,
    pub screen: Screen,
    pub selected: usize,
}

#[derive(Debug)]
pub struct Navigation {
    stack: Vec<Entry>,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            stack: vec![Entry {
                #[cfg(not(any(target_os = "ios", feature = "mobile")))]
                catalog: None,
                screen: Screen::Home,
                selected: 0,
            }],
        }
    }
}

impl Navigation {
    pub fn depth(&self) -> usize {
        self.stack.len()
    }
    pub fn current(&self) -> &Entry {
        &self.stack[self.stack.len() - 1]
    }
    pub fn selected(&self) -> usize {
        self.current().selected
    }
    pub fn select(&mut self, selected: usize) {
        if let Some(entry) = self.stack.last_mut() {
            entry.selected = selected;
        }
    }
    pub fn open(&mut self, screen: Screen) {
        if self.current().screen != screen {
            self.stack.push(Entry {
                #[cfg(not(any(target_os = "ios", feature = "mobile")))]
                catalog: matches!(screen, Screen::NetEase(_)).then(Box::default),
                screen,
                selected: 0,
            });
        }
    }
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn catalog_mut(&mut self) -> Option<&mut crate::app::netease_state::Catalog> {
        self.stack.last_mut()?.catalog.as_deref_mut()
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn catalog_response(
        &mut self,
        token: u64,
    ) -> Option<&mut crate::app::netease_state::Catalog> {
        self.stack
            .iter_mut()
            .rev()
            .filter_map(|e| e.catalog.as_deref_mut())
            .find(|c| c.pending == Some(token))
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn update_cloud_list(
        &mut self,
        playlist: Option<u64>,
        song: &crate::netease::Song,
        enabled: bool,
    ) {
        for entry in &mut self.stack {
            let Some(catalog) = entry.catalog.as_mut() else {
                continue;
            };
            match (&entry.screen, playlist) {
                (Screen::NetEase(NetEasePage::Liked), None) => {}
                (Screen::NetEase(NetEasePage::Tracks { id, .. }), Some(list)) if *id == list => {}
                (
                    Screen::NetEase(NetEasePage::Playlists | NetEasePage::AddTo { .. }),
                    Some(list),
                ) => {
                    if let Some(p) = catalog.playlists.iter_mut().find(|p| p.id == list) {
                        p.count = if enabled {
                            p.count.saturating_add(1)
                        } else {
                            p.count.saturating_sub(1)
                        };
                    }
                    continue;
                }
                _ => continue,
            }
            if enabled && !catalog.songs.iter().any(|s| s.id == song.id) {
                catalog.songs.insert(0, song.clone());
                if let Some(offset) = catalog.more.as_mut() {
                    *offset += 1;
                }
            } else if !enabled
                && let Some(index) = catalog.songs.iter().position(|s| s.id == song.id)
            {
                catalog.songs.remove(index);
                if let Some(offset) = catalog.more.as_mut() {
                    *offset = offset.saturating_sub(1);
                }
                entry.selected = entry.selected.min(catalog.songs.len().saturating_sub(1));
            }
        }
    }

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub(crate) fn invalidate_cloud_page(&mut self, page: NetEasePage) {
        for entry in &mut self.stack {
            if entry.screen == Screen::NetEase(page.clone())
                && let Some(c) = entry.catalog.as_mut()
            {
                c.stale = true;
            }
        }
    }

    pub fn rename_playlist(&mut self, id: i64, name: &str) {
        for entry in &mut self.stack {
            if let Screen::Songs(Filter::Playlist {
                id: entry_id,
                name: entry_name,
            }) = &mut entry.screen
                && *entry_id == id
            {
                *entry_name = name.to_owned();
            }
        }
    }
    pub fn back(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
    }
    pub fn home(&mut self) {
        self.stack.truncate(1);
        self.select(0);
    }
}
