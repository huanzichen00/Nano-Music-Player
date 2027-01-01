use serde::{Deserialize, Serialize};

/// Semantic commands shared by keyboard, menu and pointer interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    SelectPrevious,
    SelectNext,
    Activate,
    Back,
    Home,
    Left,
    Right,
    NavigateLeft,
    NavigateRight,
    TogglePlay,
    NextTrack,
    PreviousTrack,
    SkipToPrevious,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleShuffle,
    ShuffleList,
    ShuffleAll,
    CycleRepeat,
    NowPlaying,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    DeviceInformation,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    TrackDetails,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    PracticeMode,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    PracticeAddMarker,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    PracticePreviousMarker,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    PracticeNextMarker,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    PracticeRestart,
    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    PresentationMode,
    ImportFolder,
    RefreshLibrary,
    ImportVideos,
    Search,
    DeviceMode,
    ScreenMode,
    ToggleAlwaysOnTop,
    #[cfg(all(target_os = "macos", not(feature = "mobile")))]
    ToggleCoverWallpaper,
    ToggleSmoothSlides,
    ZoomIn,
    ZoomOut,
    ShowShortcuts,
    CloseShortcuts,
    FinishSearchEditing,
    SeekBackwardOne,
    SeekForwardTen,
    SeekBackward,
    SeekForward,
    ToggleLyrics,
    ToggleSubtitles,
    ToggleOverlay,
    Settings,
    Shortcuts,
    RestoreShortcuts,
    TrackList,
    ManageLyrics,
    FindOnlineLyrics,
    ImportLyrics,
    RemoveLyrics,
    AutomaticLyrics,
    GenerateRomaji,
    CancelRomaji,
    RemoveRomaji,
    ToggleRomaji,
    ToggleTranslation,
    ConfigureDeepSeek,
    JumpToLetter,
    NewPlaylist,
    EditPlaylist,
    CycleReplayGain,
    CycleReplayGainPreamp,
    ToggleReplayGainClipping,
    ToggleGaplessPlayback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Playback,
    Navigation,
    Application,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Self::Playback => "Global playback",
            Self::Navigation => "Screen navigation",
            Self::Application => "Application management",
        }
    }
}

impl Action {
    pub fn category(self) -> Category {
        match self {
            Self::TogglePlay
            | Self::NextTrack
            | Self::PreviousTrack
            | Self::SkipToPrevious
            | Self::VolumeUp
            | Self::VolumeDown
            | Self::ToggleMute
            | Self::ToggleShuffle
            | Self::ShuffleList
            | Self::ShuffleAll
            | Self::CycleRepeat
            | Self::NowPlaying
            | Self::SeekBackwardOne
            | Self::SeekForwardTen
            | Self::SeekBackward
            | Self::SeekForward
            | Self::ToggleLyrics => Category::Playback,
            Self::ToggleRomaji | Self::ToggleTranslation => Category::Playback,
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::DeviceInformation | Self::TrackDetails => Category::Navigation,
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PracticeMode
            | Self::PracticeAddMarker
            | Self::PracticePreviousMarker
            | Self::PracticeNextMarker
            | Self::PracticeRestart => Category::Playback,
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PresentationMode => Category::Application,
            #[cfg(all(target_os = "macos", not(feature = "mobile")))]
            Self::ToggleCoverWallpaper => Category::Application,
            Self::ToggleOverlay | Self::TrackList | Self::ToggleSubtitles => Category::Playback,
            Self::ImportFolder
            | Self::RefreshLibrary
            | Self::ImportVideos
            | Self::Search
            | Self::DeviceMode
            | Self::ScreenMode
            | Self::ToggleAlwaysOnTop
            | Self::ToggleSmoothSlides
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::ShowShortcuts
            | Self::CloseShortcuts => Category::Application,
            Self::NewPlaylist
            | Self::EditPlaylist
            | Self::CycleReplayGain
            | Self::CycleReplayGainPreamp
            | Self::ToggleReplayGainClipping
            | Self::ToggleGaplessPlayback => Category::Application,
            Self::Settings
            | Self::Shortcuts
            | Self::RestoreShortcuts
            | Self::ManageLyrics
            | Self::FindOnlineLyrics
            | Self::ImportLyrics
            | Self::RemoveLyrics
            | Self::AutomaticLyrics => Category::Application,
            Self::GenerateRomaji
            | Self::CancelRomaji
            | Self::RemoveRomaji
            | Self::ConfigureDeepSeek => Category::Application,
            _ => Category::Navigation,
        }
    }

    pub fn repeatable(self) -> bool {
        matches!(
            self,
            Self::SelectPrevious
                | Self::SelectNext
                | Self::Left
                | Self::Right
                | Self::NavigateLeft
                | Self::NavigateRight
                | Self::VolumeUp
                | Self::VolumeDown
                | Self::SeekBackwardOne
                | Self::SeekForwardTen
                | Self::SeekBackward
                | Self::SeekForward
                | Self::ZoomIn
                | Self::ZoomOut
        )
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::SelectPrevious => "Move selection up",
            Self::SelectNext => "Move selection down",
            Self::Activate => "Activate selected item",
            Self::Back => "Navigate back",
            Self::Home => "Physical Home button",
            Self::Left => "Left arrow / seek back",
            Self::Right => "Right arrow / seek forward",
            Self::NavigateLeft => "Left / parent screen",
            Self::NavigateRight => "Right / open item",
            Self::TogglePlay => "Play / Pause",
            Self::NextTrack => "Next track",
            Self::SkipToPrevious => "Go directly to previous track",
            Self::PreviousTrack => "Previous track",
            Self::VolumeUp => "Increase volume (hold to repeat)",
            Self::VolumeDown => "Decrease volume (hold to repeat)",
            Self::ToggleMute => "Toggle mute",
            Self::ToggleShuffle => "Toggle shuffle",
            Self::ShuffleList => "Shuffle this list",
            Self::ShuffleAll => "Shuffle all songs",
            Self::CycleRepeat => "Repeat: Off / All / One",
            Self::NowPlaying => "Open Now Playing",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::DeviceInformation => "Device Information",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::TrackDetails => "Track Details",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PracticeMode => "Practice Mode",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PracticeAddMarker => "Add Practice Marker",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PracticePreviousMarker => "Previous Practice Marker",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PracticeNextMarker => "Next Practice Marker",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PracticeRestart => "Restart Practice",
            #[cfg(not(any(target_os = "ios", feature = "mobile")))]
            Self::PresentationMode => "Landscape Lyrics",
            Self::ImportFolder => "Import music folder",
            Self::RefreshLibrary => "Refresh Library",
            Self::ImportVideos => "Import Videos…",
            Self::Search => "Search library",
            Self::DeviceMode => "Device Mode",
            Self::ScreenMode => "Screen Mode",
            Self::ToggleAlwaysOnTop => "Always on Top",
            #[cfg(all(target_os = "macos", not(feature = "mobile")))]
            Self::ToggleCoverWallpaper => "Song Cover Wallpaper",
            Self::ToggleSmoothSlides => "Smooth Slides",
            Self::NewPlaylist => "New Playlist…",
            Self::EditPlaylist => "Edit Playlist…",
            Self::CycleReplayGain => "ReplayGain: Off / Track / Album",
            Self::CycleReplayGainPreamp => "ReplayGain Preamp",
            Self::ToggleReplayGainClipping => "ReplayGain Clipping Prevention",
            Self::ToggleGaplessPlayback => "Gapless Playback",
            Self::ZoomIn => "Zoom in",
            Self::ZoomOut => "Zoom out",
            Self::ShowShortcuts => "Keyboard shortcuts",
            Self::CloseShortcuts => "Close keyboard shortcuts",
            Self::FinishSearchEditing => "Browse search results",
            Self::SeekBackwardOne => "Seek back 1 second",
            Self::SeekForwardTen => "Seek forward 10 seconds",
            Self::SeekBackward => "Seek back 5 seconds",
            Self::SeekForward => "Seek forward 5 seconds",
            Self::ToggleLyrics => "Show / hide lyrics",
            Self::ToggleSubtitles => "Subtitles",
            Self::ToggleOverlay => "Show / hide cover controls",
            Self::Settings => "Open Settings",
            Self::Shortcuts => "Customize shortcuts",
            Self::RestoreShortcuts => "Restore default shortcuts",
            Self::ManageLyrics => "Lyrics for Track",
            Self::FindOnlineLyrics => "Find Lyrics Online",
            Self::ImportLyrics => "Import / Replace Lyrics…",
            Self::RemoveLyrics => "Remove Lyrics",
            Self::AutomaticLyrics => "Use Automatic Lyrics",
            Self::GenerateRomaji => "Generate Romaji",
            Self::CancelRomaji => "Cancel Romaji Generation",
            Self::RemoveRomaji => "Remove Romaji",
            Self::ToggleRomaji => "Show / Hide Romaji",
            Self::ToggleTranslation => "Show / Hide Translation",
            Self::ConfigureDeepSeek => "DeepSeek API…",
            Self::TrackList => "Album track list",
            Self::JumpToLetter => "Jump to letter",
        }
    }

    pub const CUSTOMIZABLE: &'static [Self] = &[
        Self::SelectPrevious,
        Self::SelectNext,
        Self::NavigateLeft,
        Self::NavigateRight,
        Self::Back,
        Self::Activate,
        Self::Home,
        Self::Left,
        Self::Right,
        Self::TogglePlay,
        Self::NextTrack,
        Self::PreviousTrack,
        Self::SkipToPrevious,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::ToggleMute,
        Self::ToggleShuffle,
        Self::ShuffleList,
        Self::ShuffleAll,
        Self::CycleRepeat,
        Self::NowPlaying,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::DeviceInformation,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::TrackDetails,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::PracticeMode,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::PracticeAddMarker,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::PracticePreviousMarker,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::PracticeNextMarker,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::PracticeRestart,
        Self::ToggleLyrics,
        Self::ToggleOverlay,
        Self::TrackList,
        Self::SeekBackwardOne,
        Self::SeekForwardTen,
        Self::SeekBackward,
        Self::SeekForward,
        Self::ImportFolder,
        Self::RefreshLibrary,
        Self::ImportVideos,
        Self::Search,
        Self::JumpToLetter,
        Self::Settings,
        Self::ManageLyrics,
        Self::FindOnlineLyrics,
        Self::ImportLyrics,
        Self::RemoveLyrics,
        Self::AutomaticLyrics,
        Self::GenerateRomaji,
        Self::CancelRomaji,
        Self::RemoveRomaji,
        Self::ToggleRomaji,
        Self::ToggleTranslation,
        Self::ConfigureDeepSeek,
        Self::DeviceMode,
        Self::ScreenMode,
        #[cfg(not(any(target_os = "ios", feature = "mobile")))]
        Self::PresentationMode,
        Self::ToggleAlwaysOnTop,
        #[cfg(all(target_os = "macos", not(feature = "mobile")))]
        Self::ToggleCoverWallpaper,
        Self::NewPlaylist,
        Self::EditPlaylist,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::ShowShortcuts,
    ];

    #[cfg(not(any(target_os = "ios", feature = "mobile")))]
    pub const PRACTICE: &'static [Self] = &[
        Self::PracticeMode,
        Self::PracticeAddMarker,
        Self::PracticePreviousMarker,
        Self::PracticeNextMarker,
        Self::PracticeRestart,
    ];

    pub fn parse(value: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(value.to_owned())).ok()
    }
}
