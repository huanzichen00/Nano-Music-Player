//! Platform-independent application contracts, shared by desktop and mobile.
// Keep the original source locations so their catalogs and resource audits
// remain unchanged, while both frontends use exactly the same implementations.
#[path = "../app/action.rs"]
pub mod action;
pub(crate) mod artwork;
#[path = "../app/config.rs"]
pub mod config;
pub(crate) mod diagnostics;
#[path = "../app/i18n.rs"]
pub mod i18n;
#[cfg(not(any(target_os = "ios", feature = "mobile")))]
pub(crate) mod lyric_highlight;
#[path = "../app/navigation.rs"]
pub mod navigation;
pub(crate) mod playlist_draft;
pub mod settings;
#[cfg_attr(any(target_os = "ios", feature = "mobile"), allow(dead_code))]
pub(crate) mod thumbnails;
#[path = "../app/typography.rs"]
pub mod typography;
