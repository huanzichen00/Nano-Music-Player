use super::*;
use crate::{
    library::lyrics::Lyrics,
    netease::{Playlist, Song},
};
use slint::platform::WindowEvent;
use std::{io::Write, sync::mpsc::Receiver};

type TestController = Rc<RefCell<Controller>>;

fn fixture() -> (
    tempfile::TempDir,
    AppWindow,
    TestController,
    Receiver<(u64, Request)>,
) {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            renderer_name: Some("software".into()),
            mock_time: true,
            ..Default::default()
        },
    )))
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let ui = AppWindow::new().unwrap();
    let mut controller = Controller::new(dir.path().into());
    controller.state.device_mode = false;
    controller.state.smooth_slides = false;
    controller.state.language = Language::SimplifiedChinese;
    let (service, rx) = Service::fixture();
    controller.netease.service = Some(service);
    let c = Rc::new(RefCell::new(controller));
    connect(&ui, &c);
    c.borrow_mut().initialize(&ui);
    ui.show().unwrap();
    ui.window().set_size(slint::LogicalSize::new(480., 892.));
    ui.invoke_item_clicked(0);
    let index = ui
        .get_rows()
        .iter()
        .position(|r| r.title == "网易云音乐")
        .unwrap();
    ui.invoke_item_clicked(index as i32);
    (dir, ui, c, rx)
}

fn snapshot(ui: &AppWindow, name: &str) {
    let shot = ui.window().take_snapshot().unwrap();
    if let Some(dir) = std::env::var_os("NANO_NETEASE_TEST_IMAGES") {
        image::save_buffer(
            PathBuf::from(dir).join(name),
            shot.as_bytes(),
            shot.width(),
            shot.height(),
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

fn song(id: u64) -> Song {
    Song {
        id,
        title: format!("测试曲 {id}"),
        artist: "示例乐队".into(),
        album: "练习曲".into(),
        ms: 250,
        art: String::new(),
    }
}

fn receive(c: &TestController, ui: &AppWindow, token: u64, event: Event) {
    let mut c = c.borrow_mut();
    c.netease_event(ui, token, event);
    c.sync(ui);
}

fn search(ui: &AppWindow, c: &TestController, rx: &Receiver<(u64, Request)>) {
    c.borrow_mut().state.query = "private local text".into();
    ui.invoke_item_clicked(0);
    assert_eq!(ui.get_search_text(), "");
    assert!(ui.get_search_focused());
    ui.set_search_text("钢琴".into());
    ui.invoke_query_changed("钢琴".into());
    assert!(rx.try_recv().is_err());
    let text: slint::SharedString = slint::platform::Key::Return.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Search{query,offset:0} if query=="钢琴"));
    assert_eq!(c.borrow().state.query, "private local text");
    receive(
        c,
        ui,
        token,
        Event::Result(Reply::Songs {
            songs: vec![song(1), song(2)],
            more: true,
            offset: None,
        }),
    );
    assert_eq!(ui.get_rows().row_count(), 3);
    assert_eq!(ui.get_rows().row_data(2).unwrap().title, "加载更多");
}

#[test]
fn desktop_search_queue_and_late_media_respect_the_selected_song() {
    let (_dir, ui, c, rx) = fixture();
    snapshot(&ui, "home.png");
    search(&ui, &c, &rx);
    snapshot(&ui, "search.png");
    ui.invoke_item_clicked(2);
    let (more, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Search { offset: 2, .. }));
    receive(
        &c,
        &ui,
        more,
        Event::Result(Reply::Songs {
            songs: vec![song(3)],
            more: false,
            offset: None,
        }),
    );
    ui.invoke_item_clicked(0);
    let (old, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Play { id: 1, .. }));
    assert_eq!(ui.get_screen(), 2);
    assert_eq!(ui.get_track_title(), "测试曲 1");
    assert!(c.borrow().state.tracks.is_empty());
    assert!(c.borrow().state.gapless_successor().is_none());
    c.borrow_mut().execute(&ui, Action::Back);
    ui.invoke_query_changed("新搜索".into());
    c.borrow_mut().execute(&ui, Action::NextTrack);
    let (active, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Play { id: 2, .. }));
    receive(&c, &ui, old, Event::Failed("late error"));
    receive(
        &c,
        &ui,
        old,
        Event::Audio(tempfile::NamedTempFile::new().unwrap()),
    );
    assert!(c.borrow().netease.buffering());
    assert_eq!(c.borrow().state.status, PlaybackStatus::Loading);
    c.borrow_mut().execute(&ui, Action::NowPlaying);
    assert_eq!(ui.get_track_title(), "测试曲 2");
    assert_eq!(ui.get_track_artist(), "示例乐队");
    assert_eq!(ui.get_track_album(), "练习曲");
    assert_eq!(c.borrow().state.duration(), 0.25);
    receive(
        &c,
        &ui,
        active,
        Event::Lyrics {
            original: Lyrics::parse("[00:00.00]同步歌词"),
            annotations: Default::default(),
        },
    );
    assert_eq!(ui.get_lyric_lines().row_data(0).unwrap(), "同步歌词");
    let mut art = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(120, 120, image::Rgb([51, 118, 168]))
        .write_to(&mut art, image::ImageFormat::Png)
        .unwrap();
    receive(&c, &ui, active, Event::Artwork(art.into_inner()));
    let deadline = Instant::now() + Duration::from_secs(3);
    while ui.get_artwork().size().width == 0 && Instant::now() < deadline {
        c.borrow_mut().poll(&ui);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ui.get_artwork().size().width > 0);
    c.borrow_mut().execute(&ui, Action::TogglePlay);
    ui.invoke_seek_changed(0.5);
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(include_bytes!("../../../tests/fixtures/quiet.wav"))
        .unwrap();
    let path = file.path().to_owned();
    receive(&c, &ui, active, Event::Audio(file));
    assert_eq!(c.borrow().pending_seek, Some(0.125));
    assert!(c.borrow().state.paused && path.is_file());
    assert!(matches!(
        c.borrow().pending_media,
        Some(PendingMedia::Music {
            command: AudioCommand::LoadWithGain { paused: true, .. },
            ..
        })
    ));
    snapshot(&ui, "playing.png");
    c.borrow_mut().execute(&ui, Action::TrackList);
    assert_eq!(ui.get_screen_title(), "播放队列");
    assert_eq!(ui.get_rows().row_count(), 3);
    assert_eq!(ui.get_selected(), 1);
    ui.invoke_item_clicked(2);
    assert!(!path.exists());
    let (next, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Play { id: 3, .. }));
    receive(
        &c,
        &ui,
        next,
        Event::Failed("Full playback unavailable for this account"),
    );
    assert_eq!(c.borrow().state.status, PlaybackStatus::Error);
    assert_eq!(ui.get_notice(), "当前账号无法播放完整版");
    c.borrow_mut().execute(&ui, Action::TogglePlay);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 3, .. }
    ));
}

#[test]
fn qr_confirmation_playlists_and_signout() {
    let (_dir, ui, c, rx) = fixture();
    ui.invoke_item_clicked(1);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Login));
    let matrix = (0..57)
        .map(|i| (0..57).map(|j| (i + j) % 3 == 0).collect())
        .collect();
    receive(&c, &ui, token, Event::Result(Reply::Qr { qr: matrix }));
    assert_eq!(ui.get_netease_qr().size().width, 57);
    snapshot(&ui, "login.png");
    for status in [802, 803] {
        c.borrow_mut().netease.check_at = Some(Instant::now());
        c.borrow_mut().poll_netease(&ui);
        let (token, req) = rx.try_recv().unwrap();
        assert!(matches!(req, Request::Check));
        receive(
            &c,
            &ui,
            token,
            Event::Result(Reply::Login {
                status,
                user: (status == 803).then(|| "test".into()),
            }),
        );
    }
    assert_eq!(ui.get_netease_qr().size().width, 0);
    assert_eq!(ui.get_rows().row_data(1).unwrap().title, "我的歌单");
    ui.invoke_item_clicked(1);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Playlists { offset: 0 }));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Playlists {
            lists: vec![Playlist {
                id: 42,
                name: "Home".into(),
                count: 2,
            }],
            more: false,
        }),
    );
    ui.invoke_item_clicked(0);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Tracks { id: 42, offset: 0 }));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Songs {
            songs: vec![song(1), song(2)],
            more: false,
            offset: None,
        }),
    );
    assert_eq!(ui.get_screen_title(), "Home");
    ui.invoke_item_clicked(0);
    for _ in 0..3 {
        c.borrow_mut().execute(&ui, Action::Back);
    }
    ui.invoke_item_clicked(2);
    assert!(c.borrow().netease.service.is_none());
    assert!(c.borrow().state.current.is_none());
    assert_eq!(ui.get_rows().row_data(1).unwrap().title, "扫码登录");
}

#[test]
#[ignore = "requires native audio output, uses only the repository WAV"]
fn native_cloud_queue_finishes_two_local_fixtures() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    for id in 1..=2 {
        let deadline = Instant::now() + Duration::from_secs(5);
        let (token, req) = rx.try_recv().unwrap();
        assert!(matches!(req, Request::Play{id:n,..} if n==id));
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(include_bytes!("../../../tests/fixtures/quiet.wav"))
            .unwrap();
        receive(&c, &ui, token, Event::Audio(file));
        let mut played = false;
        while Instant::now() < deadline {
            c.borrow_mut().poll(&ui);
            let s = &c.borrow().state;
            played |= s.status == PlaybackStatus::Playing;
            if s.queue.position == id as usize || s.status == PlaybackStatus::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(played);
    }
    assert_eq!(c.borrow().state.status, PlaybackStatus::Stopped);
    assert_eq!(c.borrow().state.queue.position, 1);
    assert!(c.borrow().playback_session.is_none());
}
