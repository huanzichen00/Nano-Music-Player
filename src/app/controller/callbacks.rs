use super::*;

pub fn connect(ui: &AppWindow, controller: &Rc<RefCell<Controller>>) {
    use slint::winit_030::{
        EventResult, WinitWindowAccessor,
        winit::event::{MouseScrollDelta, TouchPhase, WindowEvent},
    };
    super::notes_ui::connect(ui, &controller.borrow().directory);
    // Native wheel activity must survive temporarily disabled/translating views.
    // Observe only: ordinary scrolling and Slint event dispatch remain unchanged.
    let scroll_activity_ui = ui.as_weak();
    let native_resize = controller.borrow().native_resize.clone();
    ui.window().on_winit_window_event(move |window, event| {
        native_resize.observe(window, event);
        let Some(ui) = scroll_activity_ui.upgrade() else {
            return EventResult::Propagate;
        };
        if let WindowEvent::MouseWheel { delta, phase, .. } = event {
            // TouchArea omits phases. Hold elastic motion through finger input
            // and OS momentum, then release with a short handoff guard.
            // Other backends may send Started without a matching Ended for a
            // mouse wheel, so retain their quiet-timer fallback.
            if cfg!(target_os = "macos") {
                match phase {
                    TouchPhase::Started => ui.global::<WheelGesture>().set_active(true),
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        ui.global::<WheelGesture>().set_active(false);
                    }
                    TouchPhase::Moved => {}
                }
            }
            let (x, y) = match delta {
                MouseScrollDelta::LineDelta(x, y) => (f64::from(*x), f64::from(*y)),
                MouseScrollDelta::PixelDelta(p) => (p.x, p.y),
            };
            if x.abs() > 1.5 * y.abs() {
                ui.global::<BackScroll>().invoke_activity();
            }
        } else if cfg!(target_os = "macos")
            && matches!(
                event,
                WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. }
            )
        {
            ui.global::<WheelGesture>().set_active(false);
        }
        EventResult::Propagate
    });
    // Keep scroll-burst ownership independent of view/transition lifetimes.
    let scroll_timeout = slint::Timer::default();
    let scroll_ui = ui.as_weak();
    ui.global::<BackScroll>().on_activity(move || {
        if let Some(ui) = scroll_ui.upgrade()
            && ui.global::<BackScroll>().get_consumed()
        {
            let weak = ui.as_weak();
            scroll_timeout.start(
                slint::TimerMode::SingleShot,
                std::time::Duration::from_millis(40),
                move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.global::<BackScroll>().set_consumed(false);
                    }
                },
            );
        }
    });
    // Slint maps physical Control to Meta on macOS, reserving Control for Command.
    let editor = ui.global::<crate::ui::EditorKeys>();
    editor.set_control_is_meta(cfg!(target_os = "macos"));
    editor.set_enabled(true);
    editor.on_destination(|text, cursor, key| {
        use unicode_segmentation::UnicodeSegmentation;
        let pos = cursor.max(0) as usize;
        let mut boundaries = text.grapheme_indices(true).map(|(offset, _)| offset);
        match key.as_str() {
            "a" => 0,
            "e" => text.len() as i32,
            "b" => boundaries.rfind(|&i| i < pos).unwrap_or(0) as i32,
            "f" => boundaries.find(|&i| i > pos).unwrap_or(text.len()) as i32,
            _ => cursor,
        }
    });
    ui.global::<I18n>().on_translate(|language, key| {
        translate(
            Language::ALL
                .get(language as usize)
                .copied()
                .unwrap_or_default(),
            &key,
        )
        .into()
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_open_genius_requested(move || {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().prepare_portrait_dialog(&ui);
            ui.invoke_open_genius_preview();
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_genius_command(move |command| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().genius_command(&ui, &command);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_playlist_command(move |command, id| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().playlist_command(&ui, &command, &id);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_podcast_details(move |index| {
        if let Some(ui) = weak.upgrade() {
            state
                .borrow_mut()
                .podcast_details(&ui, index.max(0) as usize);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_practice_command(move |command, id, payload| {
        if let Some(ui) = weak.upgrade() {
            state
                .borrow_mut()
                .practice_command(&ui, &command, &id, &payload);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_podcast_command(move |command| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().podcast_command(&ui, &command);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_deepseek_command(move |command| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().deepseek_command(&ui, &command);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_shortcut_command(move |command| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().shortcut_command(&ui, &command);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_run_command(move |input| {
        weak.upgrade()
            .is_some_and(|ui| state.borrow_mut().run_command(&ui, &input))
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_key_event(move |event, editing| {
        weak.upgrade()
            .is_some_and(|ui| state.borrow_mut().dispatch(&ui, event, editing))
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_modal_key_event(move |event, editing| {
        weak.upgrade().is_some_and(|ui| {
            state
                .borrow_mut()
                .dispatch_modal_navigation(&ui, event, editing)
        })
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_subtitle_command(move |name| {
        if let Some(ui) = weak.upgrade() {
            let mut controller = state.borrow_mut();
            match name.as_str() {
                "open" if controller.state.video_active => {
                    controller.open_subtitle_menu(&ui);
                }
                "close" => ui.set_subtitle_menu_open(false),
                "import" if controller.state.video_active => {
                    ui.set_subtitle_menu_open(false);
                    controller.begin_subtitle_import();
                }
                "remove" if controller.state.video_active => {
                    controller
                        .set_video_subtitle(crate::video::subtitles::SubtitlePreference::Automatic);
                    ui.set_subtitle_choices(ModelRc::new(VecModel::from(
                        controller.subtitle_choices(),
                    )));
                }
                _ => {}
            }
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_subtitle_select(move |id| {
        if let Some(ui) = weak.upgrade() {
            let mut controller = state.borrow_mut();
            if controller.state.video_active {
                controller.choose_video_subtitle(id);
                ui.set_subtitle_choices(ModelRc::new(VecModel::from(
                    controller.subtitle_choices(),
                )));
                ui.set_subtitle_menu_open(false);
            }
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_command(move |name| {
        if let Some(ui) = weak.upgrade() {
            let mut controller = state.borrow_mut();
            if matches!(name.as_str(), "home" | "back") && ui.get_subtitle_menu_open() {
                ui.set_subtitle_menu_open(false);
            }
            match name.as_str() {
                "bluetooth_settings" => {
                    #[cfg(target_os = "macos")]
                    if let Err(error) = std::process::Command::new("/usr/bin/open")
                        .arg("x-apple.systempreferences:com.apple.BluetoothSettings")
                        .spawn()
                        .map(|mut child| std::thread::spawn(move || child.wait()))
                    {
                        controller.state.notice =
                            format!("Could not open Bluetooth settings: {error}");
                    }
                }
                "sync_iphone" => {
                    if controller.iphone_sync.is_none() {
                        match crate::app::iphone_sync::SyncPanel::new(
                            controller.directory.clone(),
                            controller.state.language,
                        ) {
                            Ok(panel) => controller.iphone_sync = Some(panel),
                            Err(error) => controller.state.notice = error,
                        }
                    }
                    if let Some(panel) = &controller.iphone_sync
                        && let Err(error) = panel.show(controller.state.language)
                    {
                        controller.state.notice = error;
                    }
                    controller.sync(&ui);
                }
                _ => {
                    if let Some(command) = crate::translation::Command::parse(&name) {
                        controller.translation_command(&ui, command);
                    } else if let Some(action) = Action::parse(&name) {
                        ui.set_keyboard_navigation(false);
                        controller.execute(&ui, action);
                    }
                }
            }
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_remove_history(move |index| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().remove_history_row(&ui, index as usize);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_item_clicked(move |index| {
        if let Some(ui) = weak.upgrade() {
            let mut state = state.borrow_mut();
            if index >= 0 && (index as usize) < state.state.selection_count() {
                ui.set_keyboard_navigation(false);
                state.state.navigation.select(index as usize);
                state.execute(&ui, Action::Activate);
            }
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_statistics_range_selected(move |index| {
        if let Some(ui) = weak.upgrade() {
            let mut c = state.borrow_mut();
            if !c.state.navigation.current().screen.is_statistics() {
                return;
            }
            let range = match index {
                0 => crate::library::statistics::StatisticsRange::Last7Days,
                1 => crate::library::statistics::StatisticsRange::Last30Days,
                2 => crate::library::statistics::StatisticsRange::AllTime,
                _ => return,
            };
            if c.state.statistics.range == range {
                return;
            }
            c.state.statistics.range = range;
            c.state.statistics.snapshot = None;
            c.state.navigation.select(0);
            c.refresh_statistics(false);
            ui.set_list_scroll_y(0.0);
            c.sync(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_statistics_open_page(move |index| {
        if let Some(ui) = weak.upgrade() {
            let mut c = state.borrow_mut();
            if !c.state.navigation.current().screen.is_statistics() {
                return;
            }
            let page = match index {
                0 => StatisticsPage::Home,
                1 => StatisticsPage::Overview,
                2 => StatisticsPage::Artists,
                3 => StatisticsPage::Albums,
                4 => StatisticsPage::Tracks,
                5 => StatisticsPage::Recent,
                6 => StatisticsPage::Daily,
                7 => StatisticsPage::Range,
                _ => return,
            };
            c.state.navigation.open(Screen::Statistics(page));
            c.sync(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_statistics_refresh(move || {
        if let Some(ui) = weak.upgrade() {
            let mut c = state.borrow_mut();
            if c.state.navigation.current().screen.is_statistics() {
                c.refresh_statistics(true);
                c.sync(&ui);
            }
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_statistics_photo_credits(move || {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().open_artist_photo_credits();
            ui.invoke_focus_screen();
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_netease_details(move |index| {
        if let Some(ui) = weak.upgrade() {
            let mut controller = state.borrow_mut();
            if index >= 0
                && let Some(row) = ui.get_rows().row_data(index as usize)
                && row.icon == 12
                && matches!(
                    controller.state.navigation.current().screen,
                    Screen::NetEase(_)
                )
            {
                ui.set_keyboard_navigation(false);
                controller.state.navigation.select(index as usize);
                controller.execute(&ui, Action::TrackDetails);
            }
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_details_link(move |index| {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().netease_details_link(&ui, index);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_details_close(move || {
        if let Some(ui) = weak.upgrade() {
            state.borrow_mut().close_track_details(&ui);
            ui.invoke_focus_screen();
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_rating_changed(move |path, stars| {
        if let Some(ui) = weak.upgrade()
            && (0..=5).contains(&stars)
        {
            state
                .borrow_mut()
                .set_rating(&ui, std::path::Path::new(path.as_str()), stars as u8);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_query_changed(move |text| {
        if let Some(ui) = weak.upgrade() {
            let mut state = state.borrow_mut();
            if state.state.navigation.current().screen.is_netease_search() {
                state.netease_edit(text.to_string());
            } else {
                state.state.query = text.to_string();
            }
            state.state.navigation.select(0);
            state.sync(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_volume_changed(move |value| {
        if let Some(ui) = weak.upgrade() {
            let mut state = state.borrow_mut();
            let effect = state.state.set_volume(value);
            state.effects(&ui, vec![effect]);
            state.sync(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_seek_changed(move |value| {
        if let Some(ui) = weak.upgrade() {
            let mut state = state.borrow_mut();
            let seconds = f64::from(value) * state.state.duration();
            let effect = state.state.seek(seconds);
            state.effects(&ui, vec![effect]);
            state.sync(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_home_swap(move |from, to| {
        if let Some(ui) = weak.upgrade() {
            let mut controller = state.borrow_mut();
            let state = &mut controller.state;
            let (from, to) = (from as usize, to as usize);
            if state.navigation.current().screen != Screen::Home
                || from == to
                || from >= state.home_order.len()
                || to >= state.home_order.len()
                || to / 6 != state.home_page
            {
                return;
            }
            state.home_order.swap(from, to);
            state.navigation.select(to % 6);
            controller.save_settings(&ui);
            controller.sync(&ui);
        }
    });
    let weak = ui.as_weak();
    let state = controller.clone();
    ui.on_home_swipe(move |next| {
        if let Some(ui) = weak.upgrade() {
            let mut state = state.borrow_mut();
            state.state.home_page = usize::from(next);
            state.state.navigation.select(0);
            state.sync(&ui);
        }
    });
}
