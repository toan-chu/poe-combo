fn shown(
    ctx: &egui::Context,
    app: &mut App,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Pos2)> {
    let screen_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        vec2(1040.0, 700.0),
    ));
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect,
            events,
            ..Default::default()
        },
        |ui| app.draw(ui),
    );
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::Text(text) => Some((
                text.galley.job.text.clone(),
                text.pos + text.galley.size() * 0.5,
            )),
            _ => None,
        })
        .collect()
}

fn click(ctx: &egui::Context, app: &mut App, label: &str) {
    shown(ctx, app, vec![]);
    let pos = shown(ctx, app, vec![])
        .into_iter()
        .find(|(text, _)| text == label)
        .expect(label)
        .1;
    for pressed in [true, false] {
        let press = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        shown(ctx, app, vec![egui::Event::PointerMoved(pos), press]);
    }
}

#[test]
fn moving_between_modules_never_touches_the_combo() {
    let ctx = egui::Context::default();
    let mut app = test_app(&ctx, true);
    app.shared
        .lock()
        .unwrap()
        .session
        .arm(crate::combo::WindowId { handle: 1, pid: 2 });
    for (button, there, gone) in [
        ("XèngPOE", "Theo dõi giá trị kho đồ", "Combo 1"),
        ("● Combo", "Combo 1", "Theo dõi giá trị kho đồ"),
    ] {
        click(&ctx, &mut app, button);
        let texts = shown(&ctx, &mut app, vec![]);
        let has = |label: &str| texts.iter().any(|(text, _)| text == label);
        assert!(
            has(there) && has(appearance::COPYRIGHT) && !has(gone),
            "{button}: {texts:?}"
        );
    }
    let control = app.shared.lock().unwrap();
    assert!(control.session.armed() && control.session.status == Status::Ready);
}

#[test]
fn the_module_buttons_show_the_armed_state_and_do_not_push_the_page_around() {
    let ctx = egui::Context::default();
    let mut app = test_app(&ctx, true);
    for color in [appearance::RED, appearance::GREEN] {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let before = ui.cursor();
            app.module_buttons(
                ui,
                egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1040.0, 104.0)),
            );
            assert_eq!(
                ui.cursor(),
                before,
                "both pages would be pulled up over the banner"
            );
        });
        output.textures_delta.clear();
        let dot = output.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Text(text) if text.galley.job.text == "● Combo" => {
                Some(text.galley.job.sections[0].format.color)
            }
            _ => None,
        });
        assert_eq!(dot, Some(color));
        app.shared
            .lock()
            .unwrap()
            .session
            .arm(crate::combo::WindowId { handle: 1, pid: 2 });
    }
}

#[test]
fn the_record_dialog_autosave_and_test_window_also_run_on_the_xengpoe_page() {
    let ctx = egui::Context::default();
    let mut app = test_app(&ctx, true);
    app.go_to(&ctx, Page::Xeng, 0);
    app.drafts[1].trigger = Some(Button::Key(b'R' as u16));
    app.drafts[1].steps[0].button = Some(Button::Key(b'D' as u16));
    app.shared.lock().unwrap().capture = Some((
        Capture::Toggle,
        crate::combo::WindowId { handle: 1, pid: 2 },
    ));
    app.txt = Some(Txt::default());
    shown(&ctx, &mut app, vec![]);
    assert!(
        shown(&ctx, &mut app, vec![])
            .iter()
            .any(|(text, _)| text == "Record arm/pause button")
    );
    assert!(app.saved());
    // Offscreen there is no second window, so TXT reports itself closed. Still open would mean
    // this part of the page never ran.
    assert!(app.txt.is_none());
}

#[test]
fn hiding_the_window_counts_as_leaving_only_on_the_xengpoe_page() {
    let ctx = egui::Context::default();
    let mut app = test_app(&ctx, true);
    app.window_changed(&ctx, true, 1_000);
    app.window_changed(&ctx, false, 2_000);
    assert_eq!(app.xeng.away_since(), None);
    app.go_to(&ctx, Page::Xeng, 3_000);
    app.window_changed(&ctx, true, 4_000);
    app.window_changed(&ctx, true, 5_000);
    assert_eq!(app.xeng.away_since(), Some(4_000));
    app.window_changed(&ctx, false, 6_000);
    assert_eq!(app.xeng.away_since(), None);
    app.go_to(&ctx, Page::Combo, 7_000);
    assert_eq!(app.xeng.away_since(), Some(7_000));
}
