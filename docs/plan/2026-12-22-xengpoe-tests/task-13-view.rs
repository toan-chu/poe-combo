#[test]
fn the_left_boxes_show_the_example_at_three_sizes() {
    for size in [vec2(920.0, 600.0), vec2(1040.0, 700.0), vec2(1500.0, 950.0)] {
        let mut bench = Bench::opened(&format!("left-{}", size.x), example());
        bench.size = size;
        let all = bench.show();
        let before = format!(
            "Lần trước 100.39 Divine Orb, {}",
            local_time(NOW - 400 * MINUTE)
        );
        for text in [
            "Tổng giá trị",
            "128.28 Divine Orb",
            "+27.89 (+27.8%)",
            &before,
            "1 món chưa có giá, không tính vào tổng",
            "Thiếu 2 món",
            "Dump 1 0.386 Divine Orb",
            "Biểu đồ",
            "Tỷ giá",
            "1 Divine Orb = 24.6 Chaos Orb",
        ] {
            let seen = find(&all, text);
            assert!(
                !seen.elided && seen.rect.left() >= 16.0 && seen.rect.right() <= 16.0 + 420.0,
                "{text} at {size:?}"
            );
        }
        let gone = find(&all, "Dump 1 0.386 Divine Orb");
        assert!(gone.struck && gone.color == FADED);
        assert_eq!(find(&all, "+27.89 (+27.8%)").color, appearance::GREEN);
        assert!(!has(&all, "use of"), "egui reports two parts sharing an id");
    }
}

#[test]
fn the_unit_changes_every_total_at_its_own_rate_and_is_remembered() {
    let mut bench = Bench::opened("unit", example());
    bench.click("Chaos Orb");
    let before = format!(
        "Lần trước 2,600 Chaos Orb, {}",
        local_time(NOW - 400 * MINUTE)
    );
    for _ in 0..2 {
        let all = bench.show();
        for text in [
            "3,155.64 Chaos Orb",
            "+555.64 (+21.4%)",
            &before,
            "Dump 1 10 Chaos Orb",
        ] {
            find(&all, text);
        }
        bench.restart();
    }
}

#[test]
fn the_first_refresh_has_nothing_to_compare_with() {
    let mut bench = Bench::opened("first", example().map(|saved| saved[1..].to_vec()));
    let all = bench.show();
    find(&all, "Chưa có lần trước để so sánh");
    find(&all, "Cần ít nhất 2 lần tải để vẽ biểu đồ");
}

#[test]
fn hovering_a_point_shows_its_time_and_its_total() {
    let mut bench = Bench::opened("hover", example());
    bench.show();
    let mut output = bench.ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), bench.size)),
            ..Default::default()
        },
        |ui| {
            let area = Rect::from_min_max(pos2(16.0, 120.0), pos2(1024.0, 684.0));
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                bench.page.draw(ui, NOW)
            });
        },
    );
    output.textures_delta.clear();
    let points: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Circle(dot) => Some(dot.center),
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 2);
    for (point, minutes, total) in [(points[0], 400, "100.39"), (points[1], 1, "128.28")] {
        bench.frame(vec![Input::PointerMoved(point)]);
        find(
            &bench.show(),
            &format!("{}\n{total} Divine Orb", local_time(NOW - minutes * MINUTE)),
        );
    }
}
