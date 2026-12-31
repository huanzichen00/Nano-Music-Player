use super::*;
use crate::{
    library::lyrics::Lyrics,
    netease::{Annotations, Playlist, Song},
};
use slint::platform::WindowEvent;
use std::{io::Write, sync::mpsc::Receiver};

#[path = "netease_gapless_tests.rs"]
mod gapless_tests;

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
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Restore));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Login {
            uid: 0,
            status: 0,
            user: None,
            remembered: false,
        }),
    );
    (dir, ui, c, rx)
}

fn snapshot(ui: &AppWindow, name: &str) {
    if ui.get_presentation_mode() {
        // Lay out the wrapped rows and allow the deferred follow animation to finish.
        ui.window().take_snapshot().unwrap();
        for _ in 0..20 {
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
        }
    }
    let shot = ui.window().take_snapshot().unwrap();
    if ui.get_presentation_mode() {
        assert!(
            (ui.get_presentation_active_center() - ui.get_presentation_viewport_height() / 2.0)
                .abs()
                < 1.0
        );
    }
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
        album_id: 55,
        credits: vec![crate::netease::Credit {
            id: 66,
            name: "示例乐队".into(),
        }],
        ms: 250,
        source: None,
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

fn lines(translation: &str, romaji: &str) -> Event {
    let original = Lyrics::parse("[00:00]青い箱\n[00:01]赤い箱\n[00:02]白い箱");
    Event::Lyrics {
        annotations: Annotations::aligned(&original, translation, romaji),
        original,
    }
}

fn press(ui: &AppWindow, text: &str) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.into() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: text.into() });
}

fn romaji_key(ui: &AppWindow) {
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Shift.into(),
    });
    press(ui, "R");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: slint::platform::Key::Shift.into(),
    });
}

fn click_annotation(ui: &AppWindow, x: f32) {
    click_at(ui, x, 26.0 + 56.0 + 60.0 + 21.0);
}

fn click_at(ui: &AppWindow, x: f32, y: f32) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let scale = ui.get_display_scale();
    let top =
        size.height - ui.get_content_height() + (ui.get_content_height() - 432.0 * scale) / 2.0;
    let position =
        slint::LogicalPosition::new(size.width / 2.0 + (x - 120.0) * scale, top + y * scale);
    let button = slint::platform::PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
}

#[test]
fn provider_buttons_keys_and_presentation_leave_local_preferences_alone() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let (token, _) = rx.try_recv().unwrap();
    assert!(ui.get_lyrics_visible());
    assert_eq!(ui.get_empty_lyrics_message(), "正在加载歌词…");
    c.borrow_mut().state.notice.clear();
    receive(
        &c,
        &ui,
        token,
        lines(
            "[00:00]蓝色的盒子\n[00:02]白色的盒子",
            "[00:00]aoi hako\n[00:01]akai hako\n[00:02]shiroi hako",
        ),
    );
    assert!(ui.get_translation_visible());
    assert_eq!(ui.get_translated_lines().row_data(1).unwrap(), "");
    assert_eq!(ui.get_translated_lines().row_data(2).unwrap(), "白色的盒子");
    assert_eq!(ui.get_romaji_lines().row_data(1).unwrap(), "akai hako");
    snapshot(&ui, "translation.png");
    c.borrow_mut().state.navigation.select(4);
    for id in [7, 8, 6, 0, 1, 2, 3, 5, 4, 7, 8] {
        press(&ui, "j");
        assert_eq!(ui.get_selected(), id);
    }
    press(&ui, "l");
    assert!(ui.get_romaji_displayed());
    press(&ui, "k");
    press(&ui, "l");
    assert!(ui.get_translation_visible());
    click_annotation(&ui, 168.0);
    assert!(ui.get_romaji_displayed());
    snapshot(&ui, "romaji.png");
    click_annotation(&ui, 120.0);
    assert!(ui.get_translation_visible());
    press(&ui, "t");
    assert!(!ui.get_translation_visible() && !ui.get_romaji_displayed());
    romaji_key(&ui);
    assert!(ui.get_romaji_displayed());
    press(&ui, "y");
    assert!(!ui.get_lyrics_visible());
    romaji_key(&ui);
    assert!(ui.get_lyrics_visible() && ui.get_romaji_displayed());
    press(&ui, "q");
    assert!(ui.get_presentation_mode());
    ui.window().set_size(slint::LogicalSize::new(1080., 360.));
    snapshot(&ui, "presentation-romaji.png");
    let double_height = ui.get_presentation_lyric_content_height();
    romaji_key(&ui);
    snapshot(&ui, "presentation-plain.png");
    assert!(ui.get_presentation_lyric_content_height() < double_height);
    press(&ui, "t");
    assert!(ui.get_presentation_mode() && ui.get_translation_visible());
    snapshot(&ui, "presentation-translation.png");
    c.borrow_mut().state.position = 2.;
    c.borrow_mut().sync(&ui);
    assert_eq!(ui.get_active_lyric(), 2);
    snapshot(&ui, "presentation-last.png");
    assert!(!c.borrow().lyrics.visible() && c.borrow().state.romaji_visible);
    assert!(c.borrow().state.romaji_generating.is_none());
    assert!(rx.try_recv().is_err());
}

#[test]
fn sparse_cloud_annotations_respect_hidden_lyrics_and_track_changes() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let (old, _) = rx.try_recv().unwrap();
    press(&ui, "y");
    receive(&c, &ui, old, lines("", "[00:01]akai hako"));
    assert!(!ui.get_lyrics_visible());
    ui.invoke_command("toggle_translation".into());
    assert_eq!(ui.get_notice(), "暂无译文");
    assert!(ui.get_lyrics_visible() && ui.get_romaji_displayed());
    c.borrow_mut().execute(&ui, Action::NextTrack);
    let (new, _) = rx.try_recv().unwrap();
    assert_eq!(ui.get_romaji_lines().row_count(), 0);
    receive(&c, &ui, old, lines("[00:00]旧译文", ""));
    assert_eq!(ui.get_lyric_lines().row_count(), 0);
    receive(&c, &ui, new, lines("[00:00]新译文", ""));
    assert!(ui.get_translation_visible());
    ui.invoke_command("toggle_romaji".into());
    assert_eq!(ui.get_notice(), "暂无罗马音");
    assert!(ui.get_translation_visible());
    assert_eq!(ui.get_translated_lines().row_data(0).unwrap(), "新译文");
    assert!(rx.try_recv().is_err());
}

#[test]
fn netease_settings_show_provider_choices_without_generation_actions() {
    use crate::app::navigation::SettingsSection;
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, lines("[00:00]蓝色", "[00:00]aoi"));
    c.borrow_mut().execute(&ui, Action::Settings);
    assert!(!ui.get_rows().iter().any(|r| r.title == "翻译当前歌曲"));
    c.borrow_mut()
        .state
        .navigation
        .open(Screen::SettingsSection(SettingsSection::Lyrics));
    c.borrow_mut().sync(&ui);
    assert_eq!(ui.get_rows().row_count(), 3);
    assert_eq!(
        ui.get_rows().row_data(0).unwrap().subtitle,
        "歌词由网易云音乐提供"
    );
    ui.invoke_item_clicked(1);
    assert!(ui.get_romaji_displayed());
    ui.invoke_item_clicked(0);
    assert!(ui.get_translation_visible());
    assert!(rx.try_recv().is_err());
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
        Event::Audio(tempfile::NamedTempFile::new().unwrap(), 128),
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
    receive(&c, &ui, active, Event::Audio(file, 128));
    assert!(c.borrow().state.paused && path.is_file());
    assert!(matches!(
        c.borrow().pending_media,
        Some(PendingMedia::Music {
            command: AudioCommand::LoadWithGain { paused: true, .. },
            seek: Some(0.125),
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
    click_row(&ui, "扫码登录");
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
                uid: 23,
                status,
                remembered: true,
                user: (status == 803).then(|| "test".into()),
            }),
        );
    }
    assert_eq!(ui.get_netease_qr().size().width, 0);
    click_row(&ui, "我的歌单");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Playlists { offset: 0 }));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Playlists {
            offset: None,
            lists: vec![Playlist {
                info: String::new(),
                editable: false,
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
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 1, .. }
    ));
    for _ in 0..3 {
        c.borrow_mut().execute(&ui, Action::Back);
    }
    click_row(&ui, "退出登录");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Logout));
    assert!(c.borrow().state.netease.user.is_some());
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Login {
            uid: 0,
            status: 0,
            user: None,
            remembered: false,
        }),
    );
    assert!(c.borrow().netease.service.is_none());
    assert!(c.borrow().state.current.is_none());
    assert!(ui.get_rows().iter().any(|r| r.title == "扫码登录"));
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
        receive(&c, &ui, token, Event::Audio(file, 128));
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

fn submit(ui: &AppWindow, query: &str) {
    ui.set_search_text(query.into());
    ui.invoke_query_changed(query.into());
    press(ui, &slint::SharedString::from(slint::platform::Key::Return));
}

fn albums(id: u64, more: bool) -> Event {
    Event::Result(Reply::Albums {
        albums: vec![crate::netease::Album {
            id,
            name: format!("练习曲 {id}"),
            artist: "示例乐队".into(),
            date: "2025-10-01".into(),
            count: 2,
        }],
        more,
        offset: if more { 50 } else { 51 },
    })
}

fn tracks() -> Event {
    Event::Result(Reply::Songs {
        songs: vec![song(1), song(2)],
        more: false,
        offset: None,
    })
}

#[test]
fn artist_discography_top_songs_paging_and_back_keep_their_own_results() {
    let (_dir, ui, c, rx) = fixture();
    ui.invoke_item_clicked(1);
    assert!(ui.get_search_focused());
    assert_eq!(ui.get_screen_title(), "搜索艺人");
    submit(&ui, "示例");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::Artists{query,offset:0} if query=="示例"));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Artists {
            artists: vec![crate::netease::Artist {
                id: 66,
                name: "示例乐队".into(),
                albums: 51,
                alias: "Example".into(),
            }],
            more: false,
            offset: 1,
        }),
    );
    assert_eq!(
        ui.get_rows().row_data(0).unwrap().subtitle,
        "51 张专辑 · Example"
    );
    snapshot(&ui, "artists.png");
    ui.invoke_item_clicked(0);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Discography { id: 66, offset: 0 }));
    receive(&c, &ui, token, albums(55, true));
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "热门歌曲");
    ui.invoke_item_clicked(0);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Top { id: 66 }));
    receive(&c, &ui, token, tracks());
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_rows().row_data(2).unwrap().title, "加载更多");
    ui.invoke_item_clicked(2);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Discography { id: 66, offset: 50 }));
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    assert_eq!(ui.get_rows().row_data(2).unwrap().title, "重试");
    ui.invoke_item_clicked(2);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Discography { id: 66, offset: 50 }));
    receive(&c, &ui, token, albums(56, false));
    snapshot(&ui, "discography.png");
    ui.invoke_item_clicked(2);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Album { id: 56 }));
    receive(&c, &ui, token, tracks());
    assert_eq!(ui.get_screen_title(), "练习曲 56");
    snapshot(&ui, "album.png");
    ui.invoke_item_clicked(1);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 2, .. }
    ));
    assert_eq!(c.borrow().state.queue.order.len(), 2);
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_selected(), 1);
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_selected(), 2);
    assert_eq!(ui.get_rows().row_data(2).unwrap().title, "练习曲 56");
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_search_text(), "示例");
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "示例乐队");
    assert!(rx.try_recv().is_err());
}

#[test]
fn album_search_discards_old_queries_and_popped_track_lists() {
    let (_dir, ui, c, rx) = fixture();
    ui.invoke_item_clicked(2);
    assert!(ui.get_search_focused());
    submit(&ui, "first");
    let (old, _) = rx.try_recv().unwrap();
    ui.invoke_focus_search();
    submit(&ui, "second");
    let (new, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::Albums{query,offset:0} if query=="second"));
    receive(&c, &ui, old, albums(10, false));
    receive(&c, &ui, new, albums(55, false));
    assert_eq!(ui.get_rows().row_count(), 1);
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "练习曲 55");
    snapshot(&ui, "albums.png");
    ui.invoke_item_clicked(0);
    let (gone, _) = rx.try_recv().unwrap();
    c.borrow_mut().execute(&ui, Action::Back);
    ui.invoke_item_clicked(0);
    let (current, _) = rx.try_recv().unwrap();
    receive(&c, &ui, gone, tracks());
    assert_eq!(ui.get_rows().row_count(), 1);
    receive(&c, &ui, current, tracks());
    assert_eq!(ui.get_rows().row_count(), 2);
    assert!(c.borrow().state.current.is_none());
}

#[test]
fn home_shortcut_opens_netease_and_back_returns_to_the_same_icon() {
    let (_dir, ui, c, rx) = fixture();
    c.borrow_mut().execute(&ui, Action::Home);
    snapshot(&ui, "launcher.png");
    ui.invoke_item_clicked(2);
    assert_eq!(ui.get_screen_title(), "网易云音乐");
    assert_eq!(ui.get_rows().row_data(1).unwrap().title, "搜索艺人");
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_screen(), 0);
    assert_eq!(ui.get_selected(), 2);
    assert!(rx.try_recv().is_err());
}

#[test]
fn details_open_without_playing_and_link_to_album_or_artist() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    snapshot(&ui, "song-results.png");
    click_at(&ui, 224., 180.);
    assert!(ui.get_track_details_open());
    assert_eq!(ui.get_details_title(), "测试曲 2");
    assert!(ui.get_details_extra().ends_with("ID 2"));
    assert!(ui.get_details_artist_link() && ui.get_details_album_link());
    snapshot(&ui, "details.png");
    click_at(&ui, 170., 241.);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Discography { id: 66, offset: 0 }));
    assert!(!ui.get_track_details_open());
    receive(&c, &ui, token, albums(55, false));
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_selected(), 1);
    press(&ui, "d");
    assert!(ui.get_track_details_open());
    press(&ui, "j");
    assert_eq!(ui.get_details_selection(), 1);
    press(
        &ui,
        &slint::SharedString::from(slint::platform::Key::Return),
    );
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Album { id: 55 }));
    receive(&c, &ui, token, tracks());
    assert!(c.borrow().state.current.is_none());
    press(&ui, "d");
    assert_eq!(ui.get_details_title(), "测试曲 1");
    press(&ui, "d");
    assert!(!ui.get_track_details_open());
    assert!(rx.try_recv().is_err());
}

#[test]
fn details_follow_queue_order_and_can_browse_each_collaborator() {
    let (_dir, ui, c, rx) = fixture();
    ui.invoke_item_clicked(0);
    submit(&ui, "曲");
    let (token, _) = rx.try_recv().unwrap();
    let mut duet = song(1);
    duet.artist.push_str(" / 合作艺人");
    duet.credits.push(crate::netease::Credit {
        id: 77,
        name: "合作艺人".into(),
    });
    duet.ms = 204000;
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Songs {
            songs: vec![duet, song(2)],
            more: false,
            offset: None,
        }),
    );
    ui.invoke_item_clicked(0);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 1, .. }
    ));
    let id = c.borrow().state.current;
    press(&ui, "d");
    assert_eq!(ui.get_details_extra(), "3:24  ·  ID 1");
    snapshot(&ui, "duet-details.png");
    ui.invoke_details_link(0);
    assert_eq!(ui.get_rows().row_count(), 2);
    assert_eq!(ui.get_rows().row_data(1).unwrap().title, "合作艺人");
    ui.invoke_item_clicked(1);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Discography { id: 77, offset: 0 }));
    receive(&c, &ui, token, albums(77, false));
    assert_eq!(c.borrow().state.current, id);
    c.borrow_mut().state.queue.order.reverse();
    c.borrow_mut().state.queue.position = 1;
    c.borrow_mut().execute(&ui, Action::TrackList);
    c.borrow_mut().state.navigation.select(0);
    press(&ui, "d");
    assert_eq!(ui.get_details_title(), "测试曲 2");
    press(
        &ui,
        &slint::SharedString::from(slint::platform::Key::Escape),
    );
    assert!(!ui.get_track_details_open());
    assert_eq!(c.borrow().state.current, id);
    assert!(rx.try_recv().is_err());
}

#[test]
#[ignore = "requires the built helper and live artist and album metadata"]
fn live_artist_to_album_ui_browses_without_playback() {
    let (_dir, ui, c, _rx) = fixture();
    c.borrow_mut().netease.service = None;
    let wait_for_catalog = || {
        let deadline = Instant::now() + Duration::from_secs(25);
        loop {
            {
                let mut controller = c.borrow_mut();
                controller.poll_netease(&ui);
                let list = controller
                    .state
                    .navigation
                    .current()
                    .catalog
                    .as_ref()
                    .unwrap();
                assert_eq!(list.error, None);
                if list.pending.is_none() {
                    controller.sync(&ui);
                    break;
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    ui.invoke_item_clicked(1);
    submit(&ui, "坂本龙一");
    wait_for_catalog();
    assert!(ui.get_rows().row_data(0).unwrap().chevron);
    snapshot(&ui, "live-artists.png");
    ui.invoke_item_clicked(0);
    wait_for_catalog();
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "热门歌曲");
    assert!(ui.get_rows().row_data(1).unwrap().chevron);
    snapshot(&ui, "live-discography.png");
    ui.invoke_item_clicked(1);
    wait_for_catalog();
    assert_eq!(ui.get_rows().row_data(0).unwrap().icon, 12);
    snapshot(&ui, "live-album.png");
    assert!(c.borrow().state.current.is_none());
}

#[test]
fn saved_login_retries_and_keeps_the_account_until_logout_succeeds() {
    let (_dir, ui, c, rx) = fixture();
    c.borrow_mut().netease_command(&ui, Command::Restore);
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    click_row(&ui, "重试恢复登录");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Restore));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Login {
            uid: 23,
            status: 803,
            user: Some("User".into()),
            remembered: true,
        }),
    );
    assert_eq!(
        ui.get_rows()
            .iter()
            .find(|r| r.title == "我的歌单")
            .unwrap()
            .subtitle,
        "User"
    );
    click_row(&ui, "退出登录");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Logout));
    receive(&c, &ui, token, Event::Failed("Cannot remove saved login"));
    assert_eq!(c.borrow().state.netease.user.as_deref(), Some("User"));
}

fn click_row(ui: &AppWindow, label: &str) {
    let i = ui
        .get_rows()
        .iter()
        .position(|r| r.title == label)
        .unwrap_or_else(|| panic!("missing {label}"));
    ui.invoke_item_clicked(i as i32);
}

fn signed_in(c: &TestController, ui: &AppWindow) {
    let mut c = c.borrow_mut();
    c.state.netease.user = Some("示例用户".into());
    c.rows_dirty = true;
    c.sync(ui);
}

#[test]
fn personal_lists_and_fm_keep_requests_bound_to_their_queue() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    snapshot(&ui, "personal.png");
    for (name, op) in [
        ("我喜欢的音乐", "liked"),
        ("每日推荐歌曲", "daily"),
        ("最近播放", "recent"),
        ("每日推荐歌单", "recommended"),
    ] {
        click_row(&ui, name);
        let (token, req) = rx.try_recv().unwrap();
        assert_eq!(serde_json::to_value(req).unwrap()["op"], op);
        if op == "recommended" {
            receive(
                &c,
                &ui,
                token,
                Event::Result(Reply::Playlists {
                    offset: None,
                    lists: vec![Playlist {
                        info: String::new(),
                        editable: false,
                        id: 555,
                        name: "推荐清单".into(),
                        count: 32,
                    }],
                    more: false,
                }),
            );
            click_row(&ui, "推荐清单");
            assert!(matches!(
                rx.try_recv().unwrap().1,
                Request::Tracks { id: 555, .. }
            ));
            c.borrow_mut().execute(&ui, Action::Back);
        } else {
            receive(&c, &ui, token, tracks());
            assert_eq!(ui.get_rows().row_count(), 2);
        }
        c.borrow_mut().execute(&ui, Action::Back);
    }
    click_row(&ui, "私人 FM");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Fm));
    receive(&c, &ui, token, tracks());
    ui.invoke_item_clicked(0);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 1, .. }
    ));
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Fm));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Songs {
            songs: vec![song(2), song(3), song(4)],
            more: false,
            offset: None,
        }),
    );
    assert_eq!(c.borrow().state.queue.order.len(), 4);
    c.borrow_mut().state.queue.unshuffle();
    assert_eq!(c.borrow().state.queue.order.len(), 4);
    c.borrow_mut().refill_fm();
    let (late, _) = rx.try_recv().unwrap();
    for _ in 0..2 {
        c.borrow_mut().execute(&ui, Action::Back);
    }
    click_row(&ui, "最近播放");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, tracks());
    ui.invoke_item_clicked(1);
    receive(
        &c,
        &ui,
        late,
        Event::Result(Reply::Songs {
            songs: vec![song(9)],
            more: false,
            offset: None,
        }),
    );
    assert_eq!(c.borrow().state.queue.order.len(), 2);
    assert!(!c.borrow().state.netease.fm);
}

#[test]
fn actions_pin_likes_until_confirmed_and_keep_playback_intact() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    click_row(&ui, "我喜欢的音乐");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, tracks());
    ui.invoke_item_clicked(1);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 2, .. }
    ));
    let current = c.borrow().state.current;
    c.borrow_mut().execute(&ui, Action::Back);
    c.borrow_mut().state.navigation.select(0);
    press(&ui, "d");
    press(&ui, "j");
    press(&ui, "j");
    assert_eq!(ui.get_details_selection(), 2);
    press(
        &ui,
        &slint::SharedString::from(slint::platform::Key::Return),
    );
    assert_eq!(ui.get_screen_title(), "测试曲 1");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Likes));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Likes { likes: vec![1, 2] }),
    );
    snapshot(&ui, "actions.png");
    click_row(&ui, "取消喜欢");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Like {
            id: 1,
            enabled: false
        }
    ));
    assert!(
        c.borrow()
            .state
            .netease
            .likes
            .as_ref()
            .unwrap()
            .contains(&1)
    );
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    click_row(&ui, "取消喜欢");
    let (token, _) = rx.try_recv().unwrap();
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Changed {
            changed: 1,
            enabled: false,
        }),
    );
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "喜欢这首歌");
    click_row(&ui, "相似歌曲");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Similar { id: 1 }));
    receive(&c, &ui, token, tracks());
    for _ in 0..2 {
        c.borrow_mut().execute(&ui, Action::Back);
    }
    assert_eq!(ui.get_rows().row_count(), 1);
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "测试曲 2");
    assert_eq!(c.borrow().state.current, current);
    assert_eq!(c.borrow().state.queue.order.len(), 2);
}

#[test]
fn keyboard_and_details_button_edit_only_the_selected_queue_slot() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let _ = rx.try_recv().unwrap();
    let current = c.borrow().state.current;
    press(&ui, "a");
    assert_eq!(ui.get_screen_title(), "测试曲 1");
    click_row(&ui, "下一首播放");
    assert_eq!(c.borrow().state.queue.order.len(), 3);
    let inserted = c.borrow().state.queue.order[1];
    assert_ne!(current, Some(inserted));
    assert_eq!(c.borrow().state.netease.song(inserted).unwrap().id, 1);
    c.borrow_mut().execute(&ui, Action::TrackList);
    c.borrow_mut().state.navigation.select(1);
    press(&ui, "d");
    click_at(&ui, 120., 330.);
    assert!(!ui.get_track_details_open());
    click_row(&ui, "移出播放队列");
    assert!(!c.borrow().state.queue.order.contains(&inserted));
    c.borrow_mut().state.navigation.select(1);
    press(&ui, "a");
    click_row(&ui, "加入播放队列");
    c.borrow_mut().state.queue.shuffle();
    c.borrow_mut().state.queue.unshuffle();
    let c = c.borrow();
    assert_eq!(c.state.queue.current(), current);
    assert_eq!(
        c.state
            .queue
            .order
            .iter()
            .map(|id| c.state.netease.song(*id).unwrap().id)
            .collect::<Vec<_>>(),
        vec![1, 2, 2]
    );
    assert!(rx.try_recv().is_err());
}

#[test]
fn create_from_empty_picker_adds_selected_song_and_allows_retry() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    c.borrow_mut().state.netease.likes = Some(Default::default());
    click_row(&ui, "每日推荐歌曲");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, tracks());
    press(&ui, "a");
    click_row(&ui, "添加到歌单");
    let (token, _) = rx.try_recv().unwrap();
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Playlists {
            lists: vec![],
            more: false,
            offset: None,
        }),
    );
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "新建歌单");
    click_row(&ui, "新建歌单");
    assert!(ui.get_search_focused());
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "创建并添加歌曲");
    click_row(&ui, "可见范围 · 仅自己");
    assert_eq!(ui.get_rows().row_data(1).unwrap().title, "可见范围 · 公开");
    submit(&ui, " 新收藏 ");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::CreatePlaylist {query, public:true} if query == "新收藏"));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Managed { managed: 42 }),
    );
    let edit = || {
        let (token, req) = rx.try_recv().unwrap();
        assert!(matches!(
            req,
            Request::Edit {
                id: 1,
                playlist: 42,
                enabled: true
            }
        ));
        token
    };
    receive(&c, &ui, edit(), Event::Failed("NetEase request failed"));
    click_row(&ui, "新收藏");
    receive(
        &c,
        &ui,
        edit(),
        Event::Result(Reply::Changed {
            changed: 1,
            enabled: true,
        }),
    );
    assert!(ui.get_rows().iter().any(|r| r.title == "添加到歌单"));
    assert!(rx.try_recv().is_err());
}

#[test]
fn owned_playlist_picker_and_explicit_removal_do_not_edit_subscriptions() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    let playlists = || {
        Event::Result(Reply::Playlists {
            offset: None,
            lists: vec![
                Playlist {
                    info: String::new(),
                    id: 7,
                    name: "我的收藏".into(),
                    count: 2,
                    editable: true,
                },
                Playlist {
                    info: String::new(),
                    id: 8,
                    name: "订阅".into(),
                    count: 33,
                    editable: false,
                },
                Playlist {
                    info: String::new(),
                    id: 9,
                    name: "另一歌单".into(),
                    count: 42,
                    editable: true,
                },
            ],
            more: false,
        })
    };
    click_row(&ui, "我的歌单");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, playlists());
    click_row(&ui, "我的收藏");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, tracks());
    press(&ui, "a");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Likes));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Likes { likes: vec![] }),
    );
    snapshot(&ui, "playlist-actions.png");
    click_row(&ui, "喜欢这首歌");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Like {
            id: 1,
            enabled: true
        }
    ));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Changed {
            changed: 1,
            enabled: true,
        }),
    );
    click_row(&ui, "添加到歌单");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Playlists { offset: 0 }));
    receive(&c, &ui, token, playlists());
    assert_eq!(ui.get_rows().row_count(), 3);
    assert!(!ui.get_rows().iter().any(|r| r.title == "订阅"));
    click_row(&ui, "另一歌单");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Edit {
            id: 1,
            playlist: 9,
            enabled: true
        }
    ));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Changed {
            changed: 1,
            enabled: true,
        }),
    );
    click_row(&ui, "从歌单移除");
    assert!(rx.try_recv().is_err());
    click_row(&ui, "取消");
    assert!(rx.try_recv().is_err());
    click_row(&ui, "从歌单移除");
    assert_eq!(ui.get_rows().row_data(1).unwrap().subtitle, "我的收藏");
    click_row(&ui, "确认移除");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Edit {
            id: 1,
            playlist: 7,
            enabled: false
        }
    ));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Changed {
            changed: 1,
            enabled: false,
        }),
    );
    assert_eq!(ui.get_screen_title(), "我的收藏");
    assert_eq!(ui.get_rows().row_count(), 1);
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "测试曲 2");
    assert!(
        c.borrow()
            .state
            .netease
            .likes
            .as_ref()
            .unwrap()
            .contains(&1)
    );
    c.borrow_mut().execute(&ui, Action::Back);
    click_row(&ui, "订阅");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, tracks());
    press(&ui, "a");
    assert!(!ui.get_rows().iter().any(|r| r.title == "从歌单移除"));
    assert!(rx.try_recv().is_err());
}

fn public_lists(id: u64, name: &str, more: bool) -> Event {
    Event::Result(
        serde_json::from_value(serde_json::json!({
            "lists":[{"id":id,"name":name,"trackCount":42,"info":"示例用户"}],
            "more":more,"offset":50
        }))
        .unwrap(),
    )
}

#[test]
fn public_playlist_search_preserves_paging_query_and_selection() {
    let (_dir, ui, c, rx) = fixture();
    snapshot(&ui, "discover-home.png");
    click_row(&ui, "搜索歌单");
    assert!(ui.get_search_focused());
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "输入歌单名");
    submit(&ui, "爵士");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::SearchPlaylists{query,offset:0} if query=="爵士"));
    receive(&c, &ui, token, public_lists(8, "爵士乐", true));
    assert!(
        ui.get_rows()
            .row_data(0)
            .unwrap()
            .subtitle
            .contains("示例用户")
    );
    click_row(&ui, "加载更多");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::SearchPlaylists { offset: 50, .. }));
    receive(&c, &ui, token, public_lists(9, "晚间爵士", false));
    click_row(&ui, "晚间爵士");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Tracks { id: 9, offset: 0 }));
    receive(&c, &ui, token, tracks());
    c.borrow_mut().execute(&ui, Action::Back);
    assert_eq!(ui.get_search_text(), "爵士");
    assert_eq!(ui.get_selected(), 1);
    assert_eq!(ui.get_rows().row_count(), 2);
    assert!(c.borrow().state.current.is_none());
}

#[test]
fn discovery_browses_charts_categories_artists_and_regional_releases() {
    let (_dir, ui, c, rx) = fixture();
    let back = || c.borrow_mut().execute(&ui, Action::Back);
    click_row(&ui, "发现音乐");
    snapshot(&ui, "discover.png");
    click_row(&ui, "排行榜");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Charts));
    receive(&c, &ui, token, public_lists(10, "飙升榜", false));
    click_row(&ui, "飙升榜");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Tracks { id: 10, .. }));
    receive(&c, &ui, token, tracks());
    back();
    back();
    click_row(&ui, "热门歌单");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Tags));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Tags {
            tags: vec!["轻音乐".into()],
        }),
    );
    click_row(&ui, "轻音乐");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::Popular{query,offset:0} if query=="轻音乐"));
    receive(&c, &ui, token, public_lists(8, "轻音乐合集", true));
    assert_eq!(ui.get_screen_title(), "轻音乐");
    back();
    back();
    click_row(&ui, "热门艺人");
    let (late, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::TopArtists { offset: 0 }));
    back();
    click_row(&ui, "新碟上架");
    click_row(&ui, "日本新碟");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::Releases{query,offset:0} if query=="JP"));
    receive(&c, &ui, late, Event::Failed("NetEase request failed"));
    receive(&c, &ui, token, albums(55, false));
    assert!(
        ui.get_rows()
            .row_data(0)
            .unwrap()
            .subtitle
            .contains("示例乐队")
    );
    click_row(&ui, "练习曲 55");
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Album { id: 55 }
    ));
    assert!(c.borrow().state.current.is_none());
}

#[test]
fn song_comments_preserve_context_and_page_without_touching_the_queue() {
    let (_dir, ui, c, rx) = fixture();
    let back = || c.borrow_mut().execute(&ui, Action::Back);
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(1);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 2, .. }
    ));
    let current = c.borrow().state.current;
    press(&ui, "a");
    click_row(&ui, "歌曲评论");
    assert_eq!(ui.get_screen_title(), "最新评论");
    let (recent, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Comments { id: 2, offset: 0 }));
    click_row(&ui, "热门评论");
    let (hot, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::HotComments { id: 2, offset: 0 }));
    let sample = |id: u64, text: &str| {
        serde_json::json!({
            "id":id,"text":text,"author":"听众甲","date":"2026-01-20 12:34","upvotes":16,
            "quoted_author":"听众乙","quote":"你喜欢哪一段？"
        })
    };
    let page = |comments, offset: usize, more: bool| {
        Event::Result(
            serde_json::from_value(serde_json::json!({
                "comments":comments,"offset":offset,"more":more
            }))
            .unwrap(),
        )
    };
    let short = sample(1, "最喜欢第二段。\n钢琴一响，车窗外的雨也停了。");
    receive(&c, &ui, recent, page(vec![short.clone()], 20, true));
    receive(&c, &ui, hot, page(vec![], 0, false));
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "暂无评论");
    back();
    assert_eq!(ui.get_rows().row_count(), 3);
    click_row(&ui, "加载更多");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Comments { id: 2, offset: 20 }));
    let long = "这是一条用来检查滚动和换行的测试评论。".repeat(36);
    receive(
        &c,
        &ui,
        token,
        page(vec![short, sample(2, &long)], 40, false),
    );
    assert_eq!(ui.get_rows().row_count(), 3);
    snapshot(&ui, "comments.png");
    ui.invoke_item_clicked(1);
    assert_eq!(ui.get_screen_title(), "评论详情");
    assert_eq!(ui.get_comment_data().quote, "你喜欢哪一段？");
    assert!(ui.get_comment_data().text.contains('\n'));
    snapshot(&ui, "comment-reader.png");
    back();
    assert_eq!(ui.get_selected(), 1);
    ui.invoke_item_clicked(2);
    assert_eq!(ui.get_comment_data().text, long);
    snapshot(&ui, "comment-long.png");
    press(&ui, "j");
    assert!(ui.get_comment_scroll() < 0.);
    press(&ui, "k");
    assert_eq!(ui.get_comment_scroll(), 0.);
    press(&ui, "j");
    back();
    assert_eq!(ui.get_selected(), 2);
    ui.invoke_item_clicked(1);
    assert_eq!(ui.get_comment_scroll(), 0.);
    assert_eq!(c.borrow().state.current, current);
    assert!(rx.try_recv().is_err());
}

#[test]
fn qr_challenge_stops_polling_until_manual_refresh() {
    let (_dir, ui, c, rx) = fixture();
    click_row(&ui, "扫码登录");
    let (token, _) = rx.try_recv().unwrap();
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Qr {
            qr: vec![vec![false; 25]; 25],
        }),
    );
    c.borrow_mut().netease.check_at = Some(Instant::now());
    c.borrow_mut().poll_netease(&ui);
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Check));
    receive(
        &c,
        &ui,
        token,
        Event::Failed("NetEase requires verification. Refresh the QR code later."),
    );
    assert!(ui.get_netease_message().contains("额外验证"));
    assert_eq!(ui.get_netease_qr().size().width, 0);
    assert!(c.borrow().netease.check_at.is_none());
    assert!(rx.try_recv().is_err());
    snapshot(&ui, "verification.png");
    ui.invoke_item_clicked(0);
    assert!(matches!(rx.try_recv().unwrap().1, Request::Login));
}

#[test]
fn saved_album_changes_wait_for_ack_and_keep_track_selection() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    click_row(&ui, "收藏的专辑");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::SavedAlbums { offset: 0 }));
    receive(&c, &ui, token, albums(55, true));
    click_row(&ui, "练习曲 55");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Album { id: 55 }));
    receive(&c, &ui, token, tracks());
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Favorite {
            query: "album",
            id: 55,
            enabled: None
        }
    ));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Favorite {
            favorite: 55,
            saved: true,
        }),
    );
    snapshot(&ui, "saved-album.png");
    c.borrow_mut().state.navigation.select(2);
    press(&ui, "d");
    assert_eq!(ui.get_details_title(), "测试曲 2");
    press(&ui, "d");
    click_row(&ui, "取消收藏专辑");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Favorite {
            enabled: Some(false),
            ..
        }
    ));
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    click_row(&ui, "取消收藏专辑");
    let (token, _) = rx.try_recv().unwrap();
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Favorite {
            favorite: 55,
            saved: false,
        }),
    );
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "收藏专辑");
    c.borrow_mut().execute(&ui, Action::Back);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::SavedAlbums { offset: 0 }
    ));
    assert!(c.borrow().state.current.is_none());
}

#[test]
fn artist_membership_is_separate_from_albums_and_can_be_retried() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    click_row(&ui, "收藏的艺人");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::SavedArtists { offset: 0 }));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Artists {
            artists: vec![],
            more: false,
            offset: 0,
        }),
    );
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "暂无收藏");
    c.borrow_mut().execute(&ui, Action::Back);
    click_row(&ui, "搜索艺人");
    submit(&ui, "示例");
    let (token, _) = rx.try_recv().unwrap();
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Artists {
            artists: vec![crate::netease::Artist {
                id: 55,
                name: "示例".into(),
                alias: String::new(),
                albums: 1,
            }],
            more: false,
            offset: 1,
        }),
    );
    click_row(&ui, "示例");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, albums(55, false));
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    click_row(&ui, "重新获取收藏状态");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Favorite {
            query: "artist",
            id: 55,
            enabled: None
        }
    ));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Favorite {
            favorite: 55,
            saved: false,
        }),
    );
    click_row(&ui, "收藏艺人");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(
        req,
        Request::Favorite {
            query: "artist",
            id: 55,
            enabled: Some(true)
        }
    ));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Favorite {
            favorite: 55,
            saved: true,
        }),
    );
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "取消收藏艺人");
}

#[test]
fn private_playlist_management_validates_names_and_confirms_deletion() {
    let (_dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    let reload = |name: &str| {
        let (token, req) = rx.try_recv().unwrap();
        assert!(matches!(req, Request::Playlists { offset: 0 }));
        receive(
            &c,
            &ui,
            token,
            Event::Result(Reply::Playlists {
                lists: vec![
                    Playlist {
                        editable: true,
                        id: 13,
                        info: String::new(),
                        name: name.into(),
                        count: 4,
                    },
                    Playlist {
                        editable: false,
                        id: 22,
                        info: String::new(),
                        name: "订阅歌单".into(),
                        count: 7,
                    },
                ],
                more: false,
                offset: None,
            }),
        );
        assert!(!ui.get_rows().iter().any(|r| r.title == "订阅歌单"));
    };
    click_row(&ui, "管理歌单");
    reload("原名");
    snapshot(&ui, "manage-cloud.png");
    click_row(&ui, "新建歌单");
    assert!(ui.get_search_focused());
    submit(&ui, "  ");
    assert!(rx.try_recv().is_err());
    submit(&ui, "  我的新歌单  ");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::CreatePlaylist{query,public:false} if query=="我的新歌单"));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Managed { managed: 24 }),
    );
    reload("原名");
    click_row(&ui, "原名");
    assert_eq!(ui.get_search_text(), "原名");
    assert!(ui.get_cloud_naming());
    snapshot(&ui, "rename-cloud.png");
    submit(&ui, "我的歌单");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req,Request::RenamePlaylist{id:13,query} if query=="我的歌单"));
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    assert_eq!(ui.get_search_text(), "我的歌单");
    click_row(&ui, "保存歌单名称");
    let (token, _) = rx.try_recv().unwrap();
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Managed { managed: 13 }),
    );
    reload("我的歌单");
    click_row(&ui, "我的歌单");
    click_row(&ui, "删除云端歌单");
    assert_eq!(ui.get_selected(), 0);
    assert_eq!(ui.get_rows().row_data(1).unwrap().subtitle, "我的歌单");
    click_row(&ui, "取消");
    assert!(rx.try_recv().is_err());
    click_row(&ui, "删除云端歌单");
    click_row(&ui, "确认永久删除歌单");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::DeletePlaylist { id: 13 }));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Managed { managed: 13 }),
    );
    assert_eq!(ui.get_screen_title(), "管理歌单");
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Playlists { offset: 0 }
    ));
}

#[test]
fn queue_resume_requires_same_account_and_explicit_play_and_keeps_slots() {
    let (directory, ui, c, rx) = fixture();
    let restore = |uid| {
        c.borrow_mut().netease_command(&ui, Command::Restore);
        let (token, req) = rx.try_recv().unwrap();
        assert!(matches!(req, Request::Restore));
        receive(
            &c,
            &ui,
            token,
            Event::Result(Reply::Login {
                uid,
                status: 803,
                user: Some("同名用户".into()),
                remembered: true,
            }),
        );
    };
    restore(23);
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(1);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 2, .. }
    ));
    {
        let mut controller = c.borrow_mut();
        let state = &mut controller.state;
        state.enqueue_netease(song(1), true);
        state.enqueue_netease(song(3), false);
        state.enqueue_netease(song(4), false);
        let removed = state.queue.order[3];
        assert!(state.queue.remove_other(removed));
        state.shuffle = true;
        state.queue =
            crate::audio::queue::Queue::from_permutation(&state.queue.order, vec![3, 1, 2, 0], 1);
        state.enqueue_netease(song(5), false);
        state.position = 0.125;
        controller.save_netease_queue();
        controller.leave_netease();
        controller.state.netease = Default::default();
        controller.state.queue = Default::default();
        controller.state.current = None;
        controller.state.position = 0.0;
        controller.state.shuffle = false;
        controller.state.status = PlaybackStatus::Stopped;
    }
    c.borrow_mut().execute(&ui, Action::Back);
    c.borrow_mut().execute(&ui, Action::Back);
    restore(24);
    assert!(!ui.get_rows().iter().any(|r| r.title == "继续上次播放"));
    restore(23);
    assert!(rx.try_recv().is_err());
    assert!(c.borrow().state.current.is_none());
    assert_eq!(
        ui.get_rows().row_data(0).unwrap().subtitle,
        "0:00 · 测试曲 2"
    );
    snapshot(&ui, "resume-cloud.png");
    click_row(&ui, "继续上次播放");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Play { id: 2, .. }));
    assert_eq!(ui.get_screen(), 2);
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(include_bytes!("../../../tests/fixtures/quiet.wav"))
        .unwrap();
    receive(&c, &ui, token, Event::Audio(file, 128));
    let mut controller = c.borrow_mut();
    assert!(matches!(
        controller.pending_media,
        Some(PendingMedia::Music {
            seek: Some(0.125),
            ..
        })
    ));
    let state = &mut controller.state;
    let ids = |s: &crate::app::state::State| {
        s.queue
            .order
            .iter()
            .map(|id| s.netease.song(*id).unwrap().id)
            .collect::<Vec<_>>()
    };
    assert!(state.shuffle);
    assert_eq!(state.queue.position, 1);
    assert_eq!(ids(state), [4, 2, 5, 1, 1]);
    state.enqueue_netease(song(6), false);
    assert_eq!(ids(state), [4, 2, 5, 6, 1, 1]);
    state.queue.unshuffle();
    assert_eq!(ids(state), [1, 2, 5, 6, 1, 4]);
    assert_eq!(state.queue.current(), state.current);
    controller.signed_out();
    assert!(!directory.path().join("netease-queue.json").exists());
}

#[test]
fn local_playback_keeps_guest_queue_and_corrupt_records_are_ignored() {
    let (directory, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let mut controller = c.borrow_mut();
    let state = &mut controller.state;
    state.position = 0.25;
    let mut local = state.playing_track().unwrap().clone();
    local.path = directory.path().join("local.wav");
    state.tracks.push(local);
    assert!(!state.shuffle);
    state.apply(Action::ShuffleAll);
    assert!(state.shuffle);
    assert_eq!(state.current, Some(0));
    state.save_netease_queue(directory.path()).unwrap();
    state.netease = Default::default();
    state.netease.load_resume(directory.path(), 0);
    assert!(!state.resume_netease().is_empty());
    assert!(
        !state.shuffle,
        "local shuffle must not change the saved cloud queue"
    );
    assert_eq!(state.position, 0.0);
    let path = directory.path().join("netease-queue.json");
    let data = std::fs::read(&path).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&data).unwrap();
    value["order"] = serde_json::json!([0, 0]);
    for invalid in [value.to_string(), "{".to_owned()] {
        std::fs::write(&path, invalid).unwrap();
        state.netease.load_resume(directory.path(), 0);
        assert!(state.resume_netease().is_empty());
    }
}

#[test]
fn search_history_replays_and_deletes_without_resubmitting() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    snapshot(&ui, "cloud-before-clear.png");
    click_at(&ui, 219., 85.);
    assert_eq!(ui.get_search_text(), "");
    assert!(ui.get_search_focused());
    assert_eq!(c.borrow().state.query, "private local text");
    assert!(rx.try_recv().is_err());
    click_row(&ui, "钢琴");
    assert_eq!(ui.get_search_text(), "钢琴");
    assert!(matches!(rx.try_recv().unwrap().1, Request::Search {query, offset:0} if query=="钢琴"));
    ui.set_search_text("".into());
    ui.invoke_query_changed("".into());
    assert_eq!(ui.get_rows().row_count(), 1);
    snapshot(&ui, "search-history.png");
    click_at(&ui, 225., 132.);
    assert!(!ui.get_rows().iter().any(|r| r.title == "钢琴"));
    assert_eq!(ui.get_search_text(), "");
    assert!(rx.try_recv().is_err());
}

#[test]
fn d_deletes_only_the_selected_search_history_row() {
    let (dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.set_search_text("".into());
    ui.invoke_query_changed("".into());
    press(&ui, "d");
    assert!(!ui.get_rows().iter().any(|row| row.title == "钢琴"));
    assert!(!ui.get_track_details_open());
    assert!(rx.try_recv().is_err());
    assert!(
        crate::app::search_history::SearchHistory::load(dir.path())
            .items(&c.borrow().state.navigation.current().screen)
            .is_empty()
    );

    c.borrow_mut().execute(&ui, Action::Search);
    submit(&ui, "first");
    press(&ui, "i");
    submit(&ui, "second");
    ui.set_search_text("".into());
    ui.invoke_query_changed("".into());
    press(&ui, "j");
    press(&ui, "d");
    assert_eq!(ui.get_rows().row_count(), 1);
    assert_eq!(ui.get_rows().row_data(0).unwrap().title, "second");
    assert_eq!(c.borrow().state.navigation.selected(), 0);
}

#[test]
fn local_search_history_restores_filter_and_keeps_cloud_separate() {
    let (_dir, ui, c, rx) = fixture();
    c.borrow_mut().execute(&ui, Action::Search);
    snapshot(&ui, "empty-library-search.png");
    submit(&ui, "local");
    snapshot(&ui, "local-before-clear.png");
    click_at(&ui, 219., 85.);
    assert!(ui.get_search_focused());
    assert_eq!(c.borrow().state.query, "");
    snapshot(&ui, "local-after-clear.png");
    click_row(&ui, "local");
    assert_eq!(ui.get_search_text(), "local");
    assert_eq!(c.borrow().state.query, "local");
    assert!(rx.try_recv().is_err());
}

#[test]
fn playlist_commands_open_local_and_account_lists() {
    let (_dir, ui, c, rx) = fixture();
    assert!(ui.invoke_run_command("playlist".into()));
    assert_eq!(
        c.borrow().state.navigation.current().screen,
        Screen::Groups(Group::Playlists)
    );
    assert!(ui.invoke_run_command("nlist".into()));
    assert_eq!(
        c.borrow().state.navigation.current().screen,
        Screen::NetEase(Page::Playlists)
    );
    assert!(ui.get_rows().iter().any(|row| row.title == "扫码登录"));
    assert!(rx.try_recv().is_err());
    signed_in(&c, &ui);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Playlists { offset: 0 }
    ));
    assert!(ui.invoke_run_command("playlist".into()));
    assert!(ui.invoke_run_command("nlist".into()));
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Playlists { offset: 0 }
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
fn listening_rankings_use_the_active_account_and_keep_song_identity() {
    let (_dir, ui, c, rx) = fixture();
    c.borrow_mut().state.navigation.open(Screen::Statistics(
        crate::app::navigation::StatisticsPage::Home,
    ));
    c.borrow_mut().sync(&ui);
    click_row(&ui, "网易云音乐");
    assert!(ui.get_rows().iter().any(|row| row.title == "扫码登录"));
    assert!(rx.try_recv().is_err());
    signed_in(&c, &ui);
    click_row(&ui, "最近一周排行");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Ranking { query: "week" }));
    receive(&c, &ui, token, Event::Failed("NetEase request failed"));
    ui.invoke_item_clicked(0);
    let (token, _) = rx.try_recv().unwrap();
    let result =
        serde_json::json!({"ranking":[{"song":song(2),"plays":23},{"song":song(1),"plays":null}]});
    receive(
        &c,
        &ui,
        token,
        Event::Result(serde_json::from_value(result).unwrap()),
    );
    assert!(
        ui.get_rows()
            .row_data(0)
            .unwrap()
            .subtitle
            .contains("23 次播放")
    );
    assert_eq!(ui.get_rows().row_data(1).unwrap().subtitle, "示例乐队");
    snapshot(&ui, "weekly.png");
    assert_eq!(c.borrow().state.selected_netease_song().unwrap().id, 2);
    c.borrow_mut().execute(&ui, Action::Back);
    click_row(&ui, "所有时间排行");
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Ranking { query: "all" }));
    receive(
        &c,
        &ui,
        token,
        Event::Result(Reply::Ranking { ranking: vec![] }),
    );
    assert_eq!(ui.get_rows().row_count(), 1);
    assert!(rx.try_recv().is_err());
}

#[test]
fn latest_upload_separates_endpoint_receipts_from_recent_matches() {
    let (dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    c.borrow_mut()
        .state
        .netease
        .load_resume(dir.path(), 7654321);
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    rx.try_recv().unwrap();
    {
        let mut c = c.borrow_mut();
        let slot = c.state.current.unwrap();
        c.begin_playback_session(slot);
        let base = Instant::now();
        for t in [0, 3] {
            c.update_playback_session(
                slot,
                PlaybackStatus::Playing,
                t as f64,
                base + Duration::from_secs(t),
            );
        }
        c.complete_playback_session();
        c.poll_netease(&ui);
        c.execute(&ui, Action::Back);
        c.execute(&ui, Action::Back);
    }
    let (start, Request::Report { started_ms, .. }) = rx.try_recv().unwrap() else {
        panic!()
    };
    let (end, _) = rx.try_recv().unwrap();
    let status = || {
        ui.get_rows()
            .iter()
            .find(|r| r.title.contains("上报"))
            .map(|r| (r.title.to_string(), r.subtitle.to_string()))
    };
    assert_eq!(status(), None);
    let accepted =
        serde_json::from_str(r#"{"reported":true,"code":200,"cookie":"private","uid":7654321}"#)
            .unwrap();
    receive(&c, &ui, start, Event::Result(accepted));
    let details = "start · accepted · 200";
    assert_eq!(
        status(),
        Some(("上报 · 云端记录待确认".into(), details.into()))
    );
    let recent = |times: [(u64, i64); 2]| {
        let mut c = c.borrow_mut();
        c.observe_recent(&times);
        c.sync(&ui);
    };
    recent([(1, started_ms - 1), (2, started_ms)]);
    assert_eq!(
        status(),
        Some(("上报 · 云端记录待确认".into(), details.into()))
    );
    recent([(1, started_ms), (2, started_ms)]);
    assert_eq!(
        status(),
        Some(("上报 · 云端记录已匹配".into(), details.into()))
    );
    let failed = serde_json::from_str(
        r#"{"report_failure":"service","code":401,"message":"MUSIC_U=private"}"#,
    )
    .unwrap();
    receive(&c, &ui, end, Event::Result(failed));
    assert_eq!(
        status(),
        Some((
            "最近一次上报".into(),
            "playend · failed · service · 401".into()
        ))
    );
    click_row(&ui, "同步播放记录");
    assert_eq!(status(), None);
    assert!(rx.try_recv().is_err());
}

#[test]
fn recent_refreshes_on_start_and_each_outstanding_end_acknowledgement() {
    let (dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    c.borrow_mut().state.netease.load_resume(dir.path(), 7);
    click_row(&ui, "最近播放");
    let (token, _) = rx.try_recv().unwrap();
    receive(&c, &ui, token, tracks());
    ui.invoke_item_clicked(0);
    rx.try_recv().unwrap();
    let mut tokens = vec![];
    {
        let mut c = c.borrow_mut();
        let slot = c.state.current.unwrap();
        for _ in 0..2 {
            c.begin_playback_session(slot);
            let base = Instant::now();
            for t in [0, 3] {
                c.update_playback_session(
                    slot,
                    PlaybackStatus::Playing,
                    t as f64,
                    base + Duration::from_secs(t),
                );
            }
            c.complete_playback_session();
            c.poll_netease(&ui);
            for _ in 0..2 {
                let (token, request) = rx.try_recv().unwrap();
                assert!(matches!(
                    request,
                    Request::Report {
                        uid: 7,
                        id: 1,
                        source: "album",
                        source_id: 55,
                        ..
                    }
                ));
                tokens.push(token);
            }
        }
    }
    c.borrow_mut().execute(&ui, Action::Back);
    for token in tokens {
        receive(
            &c,
            &ui,
            token,
            Event::Result(Reply::Reported {
                reported: true,
                code: None,
            }),
        );
        let (refresh, request) = rx.try_recv().unwrap();
        assert!(matches!(request, Request::Recent));
        receive(&c, &ui, refresh, tracks());
        receive(
            &c,
            &ui,
            token,
            Event::Result(Reply::Reported {
                reported: true,
                code: None,
            }),
        );
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn reports_only_elapsed_cloud_audio_and_keeps_the_previous_song_on_skip() {
    let (dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    c.borrow_mut().state.netease.load_resume(dir.path(), 7);
    search(&ui, &c, &rx);
    {
        let mut c = c.borrow_mut();
        let first = &mut c.state.navigation.catalog_mut().unwrap().songs[0];
        first.source = Some(crate::netease::SongSource::Playlist(42));
        first.ms = 180_000;
    }
    ui.invoke_item_clicked(0);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 1, .. }
    ));
    let mut c = c.borrow_mut();
    let slot = c.state.current.unwrap();
    c.begin_playback_session(slot);
    let base = Instant::now();
    for (t, pos, status) in [
        (0, 0., PlaybackStatus::Playing),
        (1, 0., PlaybackStatus::Paused),
        (12, 0., PlaybackStatus::Playing),
        (13, 100., PlaybackStatus::Playing),
        (16, 103., PlaybackStatus::Playing),
        (21, 107.6, PlaybackStatus::Playing),
    ] {
        c.update_playback_session(slot, status, pos, base + Duration::from_secs(t));
        if t < 16 {
            assert!(rx.try_recv().is_err());
        }
    }
    assert!(c.playback_session.is_none());
    let (token, start) = rx.try_recv().unwrap();
    assert!(matches!(
        start,
        Request::Report {
            phase: "start",
            uid: 7,
            id: 1,
            seconds: 0,
            ..
        }
    ));
    let start = serde_json::to_value(start).unwrap();
    assert!(start["started_ms"].as_i64().unwrap() > 0);
    assert_eq!(start["event_ms"], start["started_ms"]);
    let notice = c.state.notice.clone();
    c.netease_event(&ui, token, Event::Failed("offline"));
    assert_eq!(c.state.notice, notice);
    let effects = c.state.advance(true);
    c.effects(&ui, effects);
    c.poll_netease(&ui);
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 2, .. }
    ));
    let end = rx.try_recv().unwrap().1;
    let end = serde_json::to_value(end).unwrap();
    assert_eq!(
        end,
        serde_json::json!({
            "op":"report","id":1,"uid":7,"phase":"ui","seconds":8,
            "source":"list","source_id":42,"version":env!("CARGO_PKG_VERSION"),
            "started_ms":start["started_ms"],"event_ms":end["event_ms"],"duration_ms":180000,"bitrate_kbps":0
        })
    );
    c.shutdown_netease_reports();
    assert!(rx.try_recv().is_err());
}

#[test]
fn reports_completion_and_exit_once_and_drops_disabled_or_unowned_listens() {
    let (dir, ui, c, rx) = fixture();
    signed_in(&c, &ui);
    let switch = || {
        ui.get_rows()
            .iter()
            .find(|r| r.title == "同步播放记录")
            .unwrap()
    };
    assert!(switch().setting && switch().toggle && switch().checked);
    click_row(&ui, "同步播放记录");
    assert!(!switch().checked);
    let saved = || {
        Settings::load(&dir.path().join("settings.json"))
            .unwrap()
            .netease_reporting
    };
    assert!(!saved());
    click_row(&ui, "同步播放记录");
    assert!(saved());
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    rx.try_recv().unwrap();
    let mut c = c.borrow_mut();
    let slot = c.state.current.unwrap();
    let listen = |c: &mut Controller| {
        c.begin_playback_session(slot);
        let base = Instant::now();
        for t in [0, 3] {
            c.update_playback_session(
                slot,
                PlaybackStatus::Playing,
                t as f64,
                base + Duration::from_secs(t),
            );
        }
    };
    listen(&mut c);
    assert!(rx.try_recv().is_err());
    c.state.netease.load_resume(dir.path(), 7);
    c.netease_command(&ui, Command::ToggleReporting);
    listen(&mut c);
    assert!(rx.try_recv().is_err());
    c.netease_command(&ui, Command::ToggleReporting);
    for phase in ["disabled", "changed", "playend", "interrupt"] {
        listen(&mut c);
        assert!(matches!(
            rx.try_recv().unwrap().1,
            Request::Report { phase: "start", .. }
        ));
        match phase {
            "disabled" => {
                c.netease_command(&ui, Command::ToggleReporting);
                c.netease_command(&ui, Command::ToggleReporting);
            }
            "changed" => c.state.netease.load_resume(dir.path(), 8),
            "playend" => {
                c.complete_playback_session();
                c.complete_playback_session();
            }
            _ => {}
        }
        c.shutdown_netease_reports();
        if matches!(phase, "playend" | "interrupt") {
            assert!(
                matches!(rx.try_recv().unwrap().1,Request::Report{phase:p,seconds:3,..} if p==phase)
            );
        }
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn now_playing_follows_words_with_line_only_cloud_lyrics_and_translation() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    {
        let mut c = c.borrow_mut();
        c.state.device_mode = true;
        c.state.language = Language::English;
        let first = &mut c.state.navigation.catalog_mut().unwrap().songs[0];
        first.ms = 212_000;
        first.title = "Between Stations".into();
        first.artist = "Northbound".into();
        first.album = "Night Lines".into();
    }
    ui.window().set_size(slint::LogicalSize::new(460., 914.));
    ui.invoke_item_clicked(0);
    let (token, _) = rx.try_recv().unwrap();
    let original = Lyrics::parse(
        "[01:20]Windows glow after midnight\n[01:24]The platform empties\n[01:27]One last train heads west\n[01:31]夜色渐深",
    );
    let annotations = Annotations::aligned(
        &original,
        "[01:20]午夜过后，窗灯依然亮着\n[01:24]站台渐空\n[01:27]末班列车向西驶去",
        "",
    );
    c.borrow_mut().state.notice.clear();
    receive(
        &c,
        &ui,
        token,
        Event::Lyrics {
            original,
            annotations,
        },
    );
    assert_eq!(ui.get_screen(), 2);
    assert!(ui.get_translation_visible() && !ui.get_presentation_mode());
    let id = c.borrow().state.current.unwrap();
    let mut previous_x = None;
    for (position, word) in [
        (80.5, "Windows"),
        (81.5, "glow"),
        (82.5, "after"),
        (83.5, "midnight"),
        (84.0, "The"),
        (81.5, "glow"),
    ] {
        {
            let mut c = c.borrow_mut();
            c.handle_audio_event(
                &ui,
                AudioEvent::Progress {
                    id,
                    position,
                    status: PlaybackStatus::Playing,
                    observed_at: Instant::now(),
                },
            );
            c.sync(&ui);
        }
        assert_eq!(ui.get_lyric_highlight().current, word);
        let shot = ui.window().take_snapshot().unwrap();
        let x = shot
            .as_slice()
            .iter()
            .enumerate()
            .filter(|(_, p)| [p.r, p.g, p.b] == [101, 239, 255])
            .map(|(pixel, _)| pixel % shot.width() as usize)
            .min()
            .expect("visible cyan word on the playback page");
        if ui.get_active_lyric() == 0 {
            if let Some(previous) = previous_x {
                assert!(x > previous);
            }
            previous_x = Some(x);
            snapshot(&ui, &format!("now-playing-{word}.png"));
        } else {
            previous_x = None;
        }
    }
    assert_eq!(
        ui.get_translated_lines().row_data(0).unwrap(),
        "午夜过后，窗灯依然亮着"
    );
    assert!(
        c.borrow().state.playing_track().unwrap().lyrics.timed[0]
            .words
            .is_empty()
    );
}
