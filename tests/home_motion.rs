use nano_music_player::ui::{AppWindow, I18n};
use slint::{
    ComponentHandle,
    platform::{PointerEventButton, WindowEvent},
};
use std::time::{Duration, Instant};

fn save(image: &slint::SharedPixelBuffer<slint::Rgba8Pixel>, name: &str) {
    let directory = std::env::temp_dir().join("nano-qa");
    std::fs::create_dir_all(&directory).unwrap();
    image::save_buffer(
        directory.join(format!("{name}.png")),
        image.as_bytes(),
        image.width(),
        image.height(),
        image::ColorType::Rgba8,
    )
    .unwrap();
}

#[test]
fn home_pages_render_real_intermediate_frames_and_ignore_boundary_momentum() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            renderer_name: Some("software".into()),
            mock_time: true,
            ..Default::default()
        },
    )))
    .unwrap();
    let ui = AppWindow::new().unwrap();
    ui.global::<I18n>().on_translate(|_, text| text);
    ui.set_device_mode(false);
    ui.window().set_size(slint::LogicalSize::new(240.0, 432.0));
    ui.set_screen(0);
    let weak = ui.as_weak();
    let requests = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = requests.clone();
    ui.on_home_swipe(move |next| {
        count.set(count.get() + 1);
        let ui = weak.upgrade().unwrap();
        ui.set_home_transition_direction(if next { 1 } else { -1 });
        ui.set_home_page(i32::from(next));
    });
    ui.show().unwrap();
    let before = ui.window().take_snapshot().unwrap();
    let scroll = |delta_x, delta_y| {
        ui.window().dispatch_event(WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(60.0, 80.0),
            delta_x,
            delta_y,
        })
    };
    let started = Instant::now();
    scroll(-10.0, 0.0);
    assert_eq!(ui.get_home_page(), 0);
    scroll(-10.0, 0.0);
    assert_eq!(ui.get_home_page(), 1);
    let event_time = started.elapsed();
    // Process the change handler at the event timestamp, as a native frame does.
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    let initial_offset = ui.get_home_transition_offset();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(70));
    let intermediate_offset = ui.get_home_transition_offset();
    assert!(
        intermediate_offset > 0.0 && intermediate_offset < initial_offset,
        "the visible coordinate must progress between frames"
    );
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(0.0, 0.0),
    });
    let render = Instant::now();
    let middle = ui.window().take_snapshot().unwrap();
    let render_time = render.elapsed();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    let after = ui.window().take_snapshot().unwrap();
    assert_ne!(
        middle.as_bytes(),
        before.as_bytes(),
        "the frame must have moved from its source"
    );
    assert_ne!(
        middle.as_bytes(),
        after.as_bytes(),
        "the frame must not jump straight to its destination"
    );
    let orange_pixels = |frame: &slint::SharedPixelBuffer<slint::Rgba8Pixel>| {
        frame
            .as_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            // Music slides horizontally in the first row. The Notes icon in
            // the last row also contains orange and enters from the right.
            .take(frame.width() as usize * frame.height() as usize / 3)
            .filter(|rgba| {
                rgba[0] > 200
                    && rgba[1] > 85
                    && rgba[0] as i32 - rgba[1] as i32 > 50
                    && rgba[2] < 40
            })
            .count()
    };
    assert!(
        orange_pixels(&before) > 200,
        "fixture must show the orange Music artwork"
    );
    assert!(
        orange_pixels(&middle) < orange_pixels(&before) / 3,
        "the source Music artwork must actually move off-screen, beyond dot or selection changes"
    );
    save(&middle, "home-slide-middle");
    save(&after, "home-page-two");
    println!(
        "Home event {:.2}ms; first intermediate software render {:.2}ms",
        event_time.as_secs_f64() * 1000.0,
        render_time.as_secs_f64() * 1000.0
    );
    let accepted = requests.get();
    scroll(-80.0, 0.0);
    scroll(-80.0, 0.0);
    assert_eq!(
        requests.get(),
        accepted,
        "momentum at the last page does not repeat navigation"
    );
    scroll(10.0, 0.0);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(400));
    scroll(10.0, 0.0);
    assert_eq!(
        ui.get_home_page(),
        1,
        "expired partial gestures do not accumulate"
    );
    scroll(0.0, 30.0);
    scroll(10.0, 0.0);
    assert_eq!(ui.get_home_page(), 1);
    scroll(10.0, 0.0);
    assert_eq!(ui.get_home_page(), 0);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    // A swipe beginning on an icon navigates rather than clicking that icon.
    let activated = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = activated.clone();
    ui.on_item_clicked(move |_| flag.set(true));
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: slint::LogicalPosition::new(60.0, 100.0),
        button: PointerEventButton::Left,
    });
    for step in 1..=10 {
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(20));
        ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(60.0 - step as f32 * 4.0, 100.0),
        });
    }
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: slint::LogicalPosition::new(20.0, 100.0),
        button: PointerEventButton::Left,
    });
    assert_eq!(ui.get_home_page(), 1);
    assert!(!activated.get());
    ui.set_smooth_slides(false);
    assert_eq!(ui.get_home_transition_offset(), 0.0);
    scroll(80.0, 0.0);
    assert_eq!(ui.get_home_page(), 0);
    assert_eq!(ui.get_home_transition_offset(), 0.0);
    ui.set_smooth_slides(true);
    scroll(-80.0, 0.0);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(60));
    let forward_remaining = ui.get_home_transition_offset();
    scroll(80.0, 0.0);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    assert!(
        ((-ui.get_home_transition_offset()) + forward_remaining - initial_offset).abs() < 1.0,
        "rapid reversal retains the current rendered position"
    );
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    assert_eq!(ui.get_home_transition_offset(), 0.0);

    ui.set_reference_open(true);
    let count = requests.get();
    scroll(-80.0, 0.0);
    assert_eq!(requests.get(), count);
    // Exercise the actual dispatcher and controller for H/L, not a mock callback.
    use nano_music_player::app::controller::{Controller, connect};
    let dir = tempfile::tempdir().unwrap();
    let controller = std::rc::Rc::new(std::cell::RefCell::new(Controller::new(
        dir.path().to_owned(),
    )));
    let keyboard_ui = AppWindow::new().unwrap();
    connect(&keyboard_ui, &controller);
    controller.borrow_mut().initialize(&keyboard_ui);
    keyboard_ui.show().unwrap();
    keyboard_ui.invoke_focus_screen();
    keyboard_ui.window().take_snapshot().unwrap();
    let key = |text: &str| {
        keyboard_ui
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.into() });
        keyboard_ui
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text: text.into() });
    };
    let started = Instant::now();
    key("l");
    key("l");
    let keys_elapsed = started.elapsed();
    assert_eq!(keyboard_ui.get_home_page(), 1);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(70));
    assert!(keyboard_ui.get_home_transition_offset() > 0.0);
    let frame = keyboard_ui.window().take_snapshot().unwrap();
    save(&frame, "home-keyboard-slide-middle");
    println!(
        "H/L dispatcher + two keys {:.2}ms; software frame + capture {:.2}ms",
        keys_elapsed.as_secs_f64() * 1000.0,
        started.elapsed().as_secs_f64() * 1000.0
    );
    key("h");
    assert_eq!(keyboard_ui.get_home_page(), 0);
    i_slint_backend_testing::mock_elapsed_time(Duration::ZERO);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(200));
    assert_eq!(keyboard_ui.get_home_transition_offset(), 0.0);

    use nano_music_player::app::navigation::Screen;
    let ui = &keyboard_ui;
    let point = |x: f32, y: f32| {
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let scale = ui.get_display_scale();
        let content = ui.get_content_height();
        let body = if ui.get_device_mode() {
            296.0 * 76.5 / 39.6
        } else {
            432.0
        };
        let top = size.height - content + (content - body * scale) / 2.0;
        slint::LogicalPosition::new(
            (size.width - 240.0 * scale) / 2.0 + x * scale,
            top + (y + if ui.get_device_mode() { 36.0 } else { 0.0 }) * scale,
        )
    };
    let wait = |ms| i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(ms));
    let press = |x| {
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: point(x, 90.),
            button: PointerEventButton::Left,
        })
    };
    let drag = |x, y| {
        ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: point(x, y),
        })
    };
    let release = |x, y| {
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: point(x, y),
            button: PointerEventButton::Left,
        })
    };
    let order = || controller.borrow().state.home_order;
    press(64.);
    wait(150);
    wait(400);
    drag(176., 90.);
    save(&ui.window().take_snapshot().unwrap(), "home-drag");
    release(176., 90.);
    assert_eq!(order(), [1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(ui.get_selected(), 1);

    // Carry Music to the second page, swapping with Settings.
    press(176.);
    wait(150);
    wait(400);
    drag(233., 90.);
    wait(0);
    wait(500);
    assert_eq!(ui.get_home_page(), 1);
    wait(0);
    wait(200);
    drag(176., 90.);
    release(176., 90.);
    assert_eq!(order(), [1, 7, 2, 3, 4, 5, 6, 0, 8, 9, 10, 11]);
    let saved = order();
    press(176.);
    wait(150);
    wait(400);
    drag(176., 395.);
    release(176., 395.);
    assert_eq!(order(), saved);
    assert_eq!(ui.get_screen(), 0);
    press(176.);
    release(176., 90.);
    assert_eq!(
        controller.borrow().state.navigation.current().screen,
        Screen::Music
    );

    let restored = std::rc::Rc::new(std::cell::RefCell::new(Controller::new(
        dir.path().to_owned(),
    )));
    assert_eq!(restored.borrow().state.home_order, saved);
    let reopened = AppWindow::new().unwrap();
    connect(&reopened, &restored);
    restored.borrow_mut().initialize(&reopened);
    reopened.show().unwrap();
    reopened.invoke_focus_screen();
    for key in [
        slint::platform::Key::RightArrow,
        slint::platform::Key::Return,
    ] {
        reopened
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        reopened
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }
    assert_eq!(
        restored.borrow().state.navigation.current().screen,
        Screen::Settings
    );
}

#[test]
fn home_icon_labels_match_click_destinations_before_and_after_reordering() {
    use nano_music_player::{
        app::controller::{Controller, connect},
        ui::{Games, Notes},
    };
    use std::{cell::RefCell, rc::Rc};

    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            renderer_name: Some("software".into()),
            mock_time: true,
            ..Default::default()
        },
    )))
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let controller = Rc::new(RefCell::new(Controller::new(dir.path().to_owned())));
    {
        let mut app = controller.borrow_mut();
        app.state.device_mode = false;
        app.state.smooth_slides = false;
        app.state.zoom = 1.;
    }
    let ui = AppWindow::new().unwrap();
    connect(&ui, &controller);
    controller.borrow_mut().initialize(&ui);
    ui.show().unwrap();

    let check = |slot: i32, expected: &str| {
        ui.invoke_home_swipe(slot >= 6);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(250));
        let frame = ui.window().take_snapshot().unwrap();
        if slot == 0 || slot == 6 {
            save(
                &frame,
                if slot == 0 {
                    "home-first"
                } else {
                    "home-second"
                },
            );
        }
        let label = ui.invoke_home_label_at(slot);
        assert_eq!(label, expected, "icon in slot {slot}");
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let scale = ui.get_display_scale();
        let position = slint::LogicalPosition::new(
            size.width / 2. + (if slot % 2 == 0 { -56. } else { 56. }) * scale,
            size.height - ui.get_content_height() / 2.
                + (86. + (slot % 6 / 2) as f32 * 115. - 216.) * scale,
        );
        let button = PointerEventButton::Left;
        ui.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        let destination = if ui.global::<Games>().get_active() {
            "Games".into()
        } else if ui.global::<Notes>().get_active() {
            "Notes".into()
        } else {
            ui.get_screen_title()
        };
        assert_eq!(destination, label, "click in slot {slot}");
        ui.invoke_command("home".into());
        assert_eq!(ui.get_screen(), 0);
    };

    for (slot, label) in [
        "Music",
        "Videos",
        "NetEase Music",
        "Podcasts",
        "Photos",
        "Radio",
        "Clock",
        "Settings",
        "Statistics",
        "Fitness",
        "Notes",
        "Games",
    ]
    .into_iter()
    .enumerate()
    {
        check(slot as i32, label);
    }
    ui.invoke_home_swipe(true);
    ui.invoke_home_swap(8, 11);
    check(8, "Games");
    check(11, "Statistics");
}
