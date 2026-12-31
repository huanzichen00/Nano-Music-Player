//! One private NetEase session per helper. Only this worker talks to
//! the SDK. Media requests use an independent client without account cookies.
mod covers;
mod lyrics;
use crate::library::lyrics::Lyrics;
pub(crate) use covers::DetailCovers;
pub use lyrics::{Annotations, LyricTracks};
use reqwest::{Url, blocking::Client};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Credit {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Artist {
    pub id: u64,
    pub name: String,
    pub alias: String,
    pub albums: usize,
}

#[derive(Debug, Deserialize)]
pub struct Album {
    pub id: u64,
    pub name: String,
    pub artist: String,
    pub date: String,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum SongSource {
    Playlist(u64),
    Album(u64),
    Daily,
    Fm,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Song {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(default)]
    pub album_id: u64,
    #[serde(default)]
    pub credits: Vec<Credit>,
    pub art: String,
    pub ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SongSource>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct Comment {
    pub id: u64,
    pub author: String,
    pub text: String,
    pub date: String,
    pub upvotes: usize,
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    pub quoted_author: String,
}

#[derive(Debug, Deserialize)]
pub struct Playlist {
    #[serde(default)]
    pub info: String,
    #[serde(default)]
    pub editable: bool,
    pub id: u64,
    pub name: String,
    #[serde(rename = "trackCount")]
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Request {
    Report {
        uid: u64,
        id: u64,
        phase: &'static str,
        seconds: u64,
        started_ms: i64,
        event_ms: i64,
        duration_ms: u64,
        bitrate_kbps: u32,
        source: &'static str,
        source_id: u64,
        version: &'static str,
    },
    Ranking {
        query: &'static str,
    },
    Search {
        query: String,
        offset: usize,
    },
    Artists {
        query: String,
        offset: usize,
    },
    Albums {
        query: String,
        offset: usize,
    },
    SearchPlaylists {
        query: String,
        offset: usize,
    },
    Comments {
        id: u64,
        offset: usize,
    },
    HotComments {
        id: u64,
        offset: usize,
    },
    CreatePlaylist {
        query: String,
        public: bool,
    },
    RenamePlaylist {
        id: u64,
        query: String,
    },
    DeletePlaylist {
        id: u64,
    },
    SavedArtists {
        offset: usize,
    },
    SavedAlbums {
        offset: usize,
    },
    Favorite {
        query: &'static str,
        id: u64,
        enabled: Option<bool>,
    },
    Charts,
    Tags,
    Popular {
        query: String,
        offset: usize,
    },
    TopArtists {
        offset: usize,
    },
    Releases {
        query: String,
        offset: usize,
    },
    Discography {
        id: u64,
        offset: usize,
    },
    Album {
        id: u64,
    },
    Top {
        id: u64,
    },
    Playlists {
        offset: usize,
    },
    Tracks {
        id: u64,
        offset: usize,
    },
    Liked {
        offset: usize,
    },
    Edit {
        id: u64,
        playlist: u64,
        enabled: bool,
    },
    Likes,
    Like {
        id: u64,
        enabled: bool,
    },
    Similar {
        id: u64,
    },
    Daily,
    Recommended,
    Fm,
    Recent,
    Restore,
    Logout,
    Login,
    Check,
    #[serde(rename = "url")]
    Play {
        id: u64,
        #[serde(skip)]
        art: String,
    },
    Lyrics {
        id: u64,
    },
}

#[derive(Debug, Deserialize)]
pub struct RankedSong {
    pub song: Song,
    pub plays: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportFailure {
    Receipt,
    Invalid,
    Session,
    Transport,
    Response,
    Service,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    ReportFailed {
        report_failure: ReportFailure,
        code: Option<i32>,
    },
    Reported {
        reported: bool,
        code: Option<i32>,
    },
    Ranking {
        ranking: Vec<RankedSong>,
    },
    Artists {
        artists: Vec<Artist>,
        more: bool,
        offset: usize,
    },
    Albums {
        albums: Vec<Album>,
        more: bool,
        offset: usize,
    },
    // Match before Songs, which accepts extra fields from the helper.
    Recent {
        songs: Vec<Song>,
        play_times: Vec<(u64, i64)>,
    },
    Songs {
        songs: Vec<Song>,
        more: bool,
        offset: Option<usize>,
    },
    Comments {
        comments: Vec<Comment>,
        offset: usize,
        more: bool,
    },
    Tags {
        tags: Vec<String>,
    },
    Playlists {
        lists: Vec<Playlist>,
        offset: Option<usize>,
        more: bool,
    },
    Likes {
        likes: Vec<u64>,
    },
    Managed {
        managed: u64,
    },
    Favorite {
        favorite: u64,
        saved: bool,
    },
    Changed {
        changed: u64,
        enabled: bool,
    },
    Qr {
        qr: Vec<Vec<bool>>,
    },
    Login {
        status: u16,
        #[serde(default)]
        remembered: bool,
        #[serde(default)]
        uid: u64,
        user: Option<String>,
    },
    Lyrics(LyricTracks),
    Url {
        url: String,
        #[serde(default)]
        bitrate_kbps: u32,
    },
    Error {
        error: String,
    },
}

#[derive(Debug)]
pub enum Event {
    Result(Reply),
    Audio(NamedTempFile, u32),
    Artwork(Vec<u8>),
    Lyrics {
        original: Lyrics,
        annotations: Annotations,
    },
    Failed(&'static str),
}

const HELPER: &str = "NetEase helper unavailable";
const API: &str = "NetEase request failed";
const MEDIA: &str = "Cannot load NetEase audio";
const UNAVAILABLE: &str = "Full playback unavailable for this account";
const MAX_AUDIO: u64 = 64 * 1024 * 1024;
const MAX_ART: u64 = 3 * 1024 * 1024;

struct Bridge {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Bridge {
    fn open() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        // Cargo places unit test executables in the profile's deps/ directory.
        #[cfg(test)]
        let exe = exe.parent().ok_or(io::ErrorKind::NotFound)?;
        let path = exe.with_file_name(format!("nano-netease{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        })
    }

    fn call(&mut self, request: &Request) -> io::Result<Reply> {
        serde_json::to_writer(&mut self.input, request)?;
        self.input.write_all(b"\n")?;
        self.input.flush()?;
        let mut line = Vec::new();
        self.output
            .by_ref()
            .take(8 * 1024 * 1024)
            .read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(serde_json::from_slice(&line)?)
    }
}

// A successor may finish downloading before its lyrics or artwork arrive.
// Promote both slots under one lock so those requests never see a false cancellation.
#[derive(Default)]
struct MediaRequests {
    active: Option<u64>,
    next: Option<u64>,
}

impl MediaRequests {
    fn live(&self, token: u64) -> bool {
        self.active == Some(token) || self.next == Some(token)
    }
}

pub struct Service {
    work: Sender<(u64, Request)>,
    events: Receiver<(u64, Event)>,
    media: Arc<Mutex<MediaRequests>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        self.cancel_media();
    }
}

impl Service {
    #[cfg(test)]
    pub(crate) fn fixture() -> (Self, Receiver<(u64, Request)>) {
        let (work, requests) = mpsc::channel();
        let (_, events) = mpsc::channel();
        (
            Self {
                work,
                events,
                media: Default::default(),
            },
            requests,
        )
    }

    pub fn start() -> Self {
        let (work, requests) = mpsc::channel::<(u64, Request)>();
        let (send, events) = mpsc::channel();
        let media = Arc::new(Mutex::new(MediaRequests::default()));
        let active = media.clone();
        thread::spawn(move || {
            let mut bridge = None;
            while let Ok((token, request)) = requests.recv() {
                if matches!(request, Request::Play { .. }) && !active.lock().unwrap().live(token) {
                    continue;
                }
                if bridge.is_none() {
                    bridge = Bridge::open().ok();
                }
                let Some(api) = bridge.as_mut() else {
                    let _ = send.send((token, Event::Failed(HELPER)));
                    continue;
                };
                let result = match api.call(&request) {
                    Err(_) => {
                        bridge = None;
                        Event::Failed(HELPER)
                    }
                    Ok(Reply::Error { error }) => Event::Failed(match error.as_str() {
                        "expired" => "QR code expired",
                        "verification" => {
                            "NetEase requires verification. Refresh the QR code later."
                        }
                        "unavailable" => UNAVAILABLE,
                        "verifyaccount" => "Account verification required",
                        "readonly" => "Playlist cannot be edited",
                        "login" => "Sign in again",
                        "keychain" => "Cannot read saved login",
                        "forget" => "Cannot remove saved login",
                        _ => API,
                    }),
                    Ok(Reply::Url { url, bitrate_kbps }) => {
                        let Request::Play { id, art } = request else {
                            continue;
                        };
                        if !active.lock().unwrap().live(token) {
                            continue;
                        }
                        let sender = send.clone();
                        let current = active.clone();
                        thread::spawn(move || {
                            let live = || current.lock().unwrap().live(token);
                            let result = buffer_audio(&url, live)
                                .map(|file| Event::Audio(file, bitrate_kbps))
                                .unwrap_or(Event::Failed(MEDIA));
                            if live() {
                                let _ = sender.send((token, result));
                            }
                        });
                        if !art.is_empty() {
                            let sender = send.clone();
                            let current = active.clone();
                            thread::spawn(move || {
                                if let Ok(data) = cover(&art)
                                    && current.lock().unwrap().live(token)
                                {
                                    let _ = sender.send((token, Event::Artwork(data)));
                                }
                            });
                        }
                        let live = || active.lock().unwrap().live(token);
                        let event = lyrics::fetch(
                            || match api.call(&Request::Lyrics { id }) {
                                Ok(Reply::Lyrics(tracks)) => Some(tracks),
                                _ => None,
                            },
                            live,
                        );
                        if let Some(event) = event
                            && live()
                        {
                            let _ = send.send((token, event));
                        }
                        continue;
                    }
                    Ok(mut reply) => {
                        // Preserve the origin even when the user navigates away or
                        // appends a song to another queue before playing it.
                        if let Reply::Songs { songs, .. } = &mut reply {
                            let source = match request {
                                Request::Tracks { id, .. } => Some(SongSource::Playlist(id)),
                                Request::Album { id } => Some(SongSource::Album(id)),
                                Request::Daily => Some(SongSource::Daily),
                                Request::Fm => Some(SongSource::Fm),
                                _ => None,
                            };
                            for song in songs {
                                song.source = source;
                            }
                        }
                        Event::Result(reply)
                    }
                };
                if send.send((token, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            work,
            events,
            media,
        }
    }

    pub fn send(&self, token: u64, request: Request) -> Result<(), &'static str> {
        if matches!(request, Request::Play { .. }) {
            *self.media.lock().unwrap() = MediaRequests {
                active: Some(token),
                next: None,
            };
        }
        self.work.send((token, request)).map_err(|_| HELPER)
    }

    pub(crate) fn wait_for_report(&self, token: u64) {
        // Only called after the UI loop stops. Discard unrelated late results.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while let Ok((received, _)) = self
            .events
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        {
            if received == token {
                break;
            }
        }
    }

    pub fn poll(&self) -> Option<(u64, Event)> {
        self.events.try_recv().ok()
    }

    pub(crate) fn prefetch(&self, token: u64, song: &Song) -> Result<(), &'static str> {
        self.media.lock().unwrap().next = Some(token);
        let request = Request::Play {
            id: song.id,
            art: song.art.clone(),
        };
        self.work.send((token, request)).map_err(|_| {
            self.cancel_prefetch(token);
            HELPER
        })
    }

    pub(crate) fn cancel_prefetch(&self, token: u64) {
        let mut media = self.media.lock().unwrap();
        if media.next == Some(token) {
            media.next = None;
        }
    }

    pub(crate) fn promote_prefetch(&self, token: u64) {
        let mut media = self.media.lock().unwrap();
        if media.next == Some(token) {
            media.active = media.next.take();
        }
    }

    pub fn cancel_media(&self) {
        *self.media.lock().unwrap() = MediaRequests::default();
    }
}

fn cdn_url(raw: &str) -> Result<Url, ()> {
    let mut url = Url::parse(raw).map_err(|_| ())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !url.host_str().is_some_and(|host| {
            host.ends_with(".music.126.net") || host.ends_with(".music.163.com")
        })
    {
        return Err(());
    }
    url.set_scheme("https").map_err(|_| ())?;
    Ok(url)
}

fn fetch(url: Url, seconds: u64) -> Result<reqwest::blocking::Response, ()> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(seconds))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 4
                && attempt.url().scheme() == "https"
                && cdn_url(attempt.url().as_str()).is_ok()
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| ())?;
    let response = client
        .get(url)
        .header("Referer", "https://music.163.com/")
        .send()
        .map_err(|_| ())?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(());
    }
    Ok(response)
}

fn cover(raw: &str) -> Result<Vec<u8>, ()> {
    let mut url = cdn_url(raw)?;
    url.query_pairs_mut().append_pair("param", "600y600");
    let mut data = Vec::new();
    fetch(url, 10)?
        .take(MAX_ART + 1)
        .read_to_end(&mut data)
        .map_err(|_| ())?;
    if data.len() as u64 > MAX_ART {
        return Err(());
    }
    let (w, h) = image::ImageReader::new(io::Cursor::new(&data))
        .with_guessed_format()
        .map_err(|_| ())?
        .into_dimensions()
        .map_err(|_| ())?;
    if w > 2048 || h > 2048 {
        return Err(());
    }
    Ok(data)
}

fn buffer_audio(raw: &str, live: impl Fn() -> bool) -> Result<NamedTempFile, ()> {
    let response = fetch(cdn_url(raw)?, 50)?;
    if response.content_length().is_some_and(|n| n > MAX_AUDIO) {
        return Err(());
    }
    spool(response, MAX_AUDIO, live)
}

// The existing decoder requires a seekable file. A failed, cancelled, or
// superseded request drops the file without adding anything to the library.
fn spool(mut input: impl Read, limit: u64, live: impl Fn() -> bool) -> Result<NamedTempFile, ()> {
    let mut file = NamedTempFile::new().map_err(|_| ())?;
    let mut buf = [0; 32768];
    let mut bytes = 0;
    while live() {
        let n = input.read(&mut buf).map_err(|_| ())?;
        if n == 0 {
            return (bytes > 0).then_some(file).ok_or(());
        }
        bytes += n as u64;
        if bytes > limit {
            return Err(());
        }
        file.write_all(&buf[..n]).map_err(|_| ())?;
    }
    Err(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_prefetch_does_not_cancel_the_active_download_or_late_metadata() {
        let (service, requests) = Service::fixture();
        let song: Song = serde_json::from_str(
            r#"{"id":2,"title":"test","artist":"","album":"","art":"","ms":250}"#,
        )
        .unwrap();
        let live = |token| service.media.lock().unwrap().live(token);
        let play = || Request::Play {
            id: 1,
            art: String::new(),
        };
        service.send(1, play()).unwrap();
        service.prefetch(2, &song).unwrap();
        assert!(live(1) && live(2));
        assert!(matches!(
            requests.try_iter().nth(1),
            Some((2, Request::Play { id: 2, .. }))
        ));
        service.prefetch(3, &song).unwrap();
        service.cancel_prefetch(2);
        service.promote_prefetch(2);
        assert!(live(1) && !live(2) && live(3));
        service.promote_prefetch(3);
        service.cancel_prefetch(3);
        assert!(!live(1) && live(3));
        service.prefetch(4, &song).unwrap();
        service.cancel_prefetch(4);
        assert!(live(3) && !live(4));
        service.prefetch(5, &song).unwrap();
        service.send(6, play()).unwrap();
        assert!(!live(3) && !live(5) && live(6));
        service.cancel_media();
        assert!(!live(6));
    }

    #[test]
    fn cdn_is_https_only_and_host_bounded() {
        assert_eq!(
            cdn_url("http://p1.music.126.net/a").unwrap().scheme(),
            "https"
        );
        for url in [
            "file:///etc/passwd",
            "http://localhost:8888/x",
            "https://x.music.126.net.evil.com",
            "https://a@b.music.126.net/",
        ] {
            assert!(cdn_url(url).is_err());
        }
    }

    #[test]
    fn temporary_buffer_is_seekable_bounded_and_removed() {
        let fixture = include_bytes!("../tests/fixtures/quiet.wav");
        let file = spool(fixture.as_slice(), fixture.len() as u64, || true).unwrap();
        let path = file.path().to_owned();
        let decoder = rodio::Decoder::try_from(std::fs::File::open(&path).unwrap()).unwrap();
        assert!(decoder.count() > 0);
        drop(file);
        assert!(!path.exists());
        assert!(spool(fixture.as_slice(), 5, || true).is_err());
        assert!(spool(fixture.as_slice(), u64::MAX, || false).is_err());
        assert!(spool(io::empty(), 5, || true).is_err());
    }

    #[test]
    fn original_only_replies_from_older_helpers_remain_readable() {
        let Reply::Lyrics(tracks) = serde_json::from_str(r#"{"lyrics":"[00:00]A"}"#).unwrap()
        else {
            panic!()
        };
        assert_eq!(tracks.lyrics, "[00:00]A");
        assert!(tracks.translation.is_empty() && tracks.romaji.is_empty() && tracks.yrc.is_empty());
    }

    #[test]
    #[ignore = "requires the built helper and live text-only lyric API"]
    fn live_line_tracks_are_aligned() {
        let mut api = Bridge::open().unwrap();
        let Reply::Lyrics(tracks) = api.call(&Request::Lyrics { id: 632579 }).unwrap() else {
            panic!()
        };
        let Event::Lyrics {
            original,
            annotations,
        } = tracks.into_event()
        else {
            panic!()
        };
        let count = original
            .timed
            .iter()
            .filter(|line| !line.text.trim().is_empty())
            .count();
        assert!(count > 0);
        for lines in [&annotations.translation, &annotations.romaji] {
            assert_eq!(lines.len(), original.timed.len());
            assert_eq!(lines.iter().filter(|line| !line.is_empty()).count(), count);
        }
    }

    #[test]
    #[ignore = "requires the built helper and live metadata API"]
    fn live_catalog_routes_return_linked_metadata() {
        let mut api = Bridge::open().unwrap();
        let query = "坂本龙一".to_owned();
        let Reply::Artists { artists, .. } = api
            .call(&Request::Artists {
                query: query.clone(),
                offset: 0,
            })
            .unwrap()
        else {
            panic!()
        };
        let id = artists.iter().find(|a| a.albums > 0).unwrap().id;
        let Reply::Albums { albums, .. } = api.call(&Request::Albums { query, offset: 0 }).unwrap()
        else {
            panic!()
        };
        assert!(albums.iter().any(|a| a.count > 0 && !a.artist.is_empty()));
        let Reply::Albums {
            albums,
            more,
            offset,
        } = api.call(&Request::Discography { id, offset: 0 }).unwrap()
        else {
            panic!()
        };
        let album = albums.iter().find(|a| a.count > 0).unwrap();
        if more {
            let Reply::Albums { albums: next, .. } =
                api.call(&Request::Discography { id, offset }).unwrap()
            else {
                panic!()
            };
            assert!(offset > 0 && next[0].id != albums[0].id);
        }
        let Reply::Songs { songs, .. } = api.call(&Request::Album { id: album.id }).unwrap() else {
            panic!()
        };
        assert!(
            songs
                .iter()
                .any(|s| s.album_id == album.id && !s.credits.is_empty())
        );
        let Reply::Songs { songs, .. } = api.call(&Request::Top { id }).unwrap() else {
            panic!()
        };
        assert!(songs.iter().any(|s| s.credits.iter().any(|a| a.id == id)));
    }

    #[test]
    #[ignore = "requires the built helper and live metadata API"]
    fn live_search_and_qr_without_signing_in() {
        let mut api = Bridge::open().unwrap();
        let Reply::Songs { songs, .. } = api
            .call(&Request::Search {
                query: "钢琴".into(),
                offset: 0,
            })
            .unwrap()
        else {
            panic!()
        };
        assert!(
            songs
                .iter()
                .any(|s| s.ms > 0 && !s.artist.is_empty() && cdn_url(&s.art).is_ok())
        );
        let Reply::Qr { qr } = api.call(&Request::Login).unwrap() else {
            panic!()
        };
        assert!(qr.len() > 20 && qr.iter().all(|row| row.len() == qr.len()));
        assert!(matches!(
            api.call(&Request::Check).unwrap(),
            Reply::Login { status: 801, .. }
        ));
    }
}
