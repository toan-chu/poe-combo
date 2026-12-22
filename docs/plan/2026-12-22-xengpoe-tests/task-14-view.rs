use eframe::egui;

fn wheel(bench: &mut Bench, at: egui::Pos2, turns: usize) {
    for _ in 0..turns {
        let (unit, phase, source) = (
            egui::MouseWheelUnit::Point,
            egui::TouchPhase::Move,
            egui::MouseWheelSource::Wheel,
        );
        let turn = Input::MouseWheel {
            unit,
            delta: vec2(0.0, -60.0),
            phase,
            source,
            modifiers: Modifiers::NONE,
        };
        bench.frame(vec![Input::PointerMoved(at), turn]);
    }
    for _ in 0..20 {
        bench.frame(vec![]);
    }
}

/// Scrolls the page itself to its end, with the pointer over the left column.
fn bottom(bench: &mut Bench) -> Vec<Seen> {
    wheel(bench, pos2(100.0, 400.0), 20);
    bench.show()
}

#[test]
fn both_lists_show_the_example_at_three_sizes() {
    for size in [vec2(920.0, 600.0), vec2(1040.0, 700.0), vec2(1500.0, 950.0)] {
        let mut bench = Bench::opened(&format!("lists-{}", size.x), example());
        bench.size = size;
        let whole = |all: &[Seen], text: &str| {
            let seen = find(all, text);
            assert!(
                !seen.elided && seen.rect.right() <= size.x - 16.0,
                "{text} at {size:?}"
            );
        };
        let all = bench.show();
        for text in [
            "6 dòng",
            "Tổng giá ▼",
            "▼ Quad 1",
            "72.4",
            "Kalandra's Touch Ring",
            "—",
            "▼ Currency",
            "55.88",
            "0.00333",
        ] {
            whole(&all, text);
        }
        if size.y >= 700.0 {
            assert!(find(&all, "Đang treo bán · Merchant's Tab").rect.bottom() <= size.y);
        }
        let all = bottom(&mut bench);
        for text in [
            "Tổng 17.54 Divine Orb · 4 món",
            "▼ Shop 1",
            "17.13",
            "40 Exalted Orb",
            "0.133",
            "▼ Shop 2",
            "10 Chaos Orb",
            "0.407",
        ] {
            whole(&all, text);
        }
        assert!(has(
            &all,
            "Sản phẩm này không liên kết với Grinding Gear Games"
        ));
        assert!(!has(&all, "use of"), "egui reports two parts sharing an id");
    }
}

#[test]
fn the_unit_changes_both_lists_but_never_the_asking_price() {
    let mut bench = Bench::opened("ask", example());
    bench.click("Chaos Orb");
    let all = bench.show();
    for text in ["1,781.04", "1,374.6"] {
        find(&all, text);
    }
    let all = bottom(&mut bench);
    for text in [
        "Tổng 431.48 Chaos Orb · 4 món",
        "12 Divine Orb",
        "295.2",
        "40 Exalted Orb",
    ] {
        find(&all, text);
    }
}

#[test]
fn names_carry_the_colors_of_the_game() {
    let mut bench = Bench::opened("colors", example());
    let mut all = bench.show();
    all.extend(bottom(&mut bench));
    for (text, color) in [
        ("Kalandra's Touch Ring", [0xAF, 0x60, 0x25]),
        ("Kraken Spiral Stellar Amulet", [0xFF, 0xFF, 0x77]),
        ("Glowing Emerald of Haste", [0x88, 0x88, 0xFF]),
        ("Storm Grasp Heavy Belt", [0xC8, 0xC8, 0xC8]),
    ] {
        assert_eq!(
            find(&all, text).color,
            Color32::from_rgb(color[0], color[1], color[2]),
            "{text}"
        );
    }
}

#[test]
fn a_vanished_stash_is_struck_through_at_its_last_value_and_an_unnamed_one_has_a_label() {
    let mut saved = example().unwrap();
    saved[1].list[5].stash = String::new();
    let mut bench = Bench::opened("gone", Some(saved));
    let all = bench.show();
    find(&all, "▼ (không tên)");
    for text in ["▼ Dump 1", "0.386"] {
        let seen = find(&all, text);
        assert!(seen.struck && seen.color == FADED, "{text}");
    }
    assert!(!find(&all, "▼ Currency").struck);
    find(&all, "6 dòng"); // the vanished stash is not counted
}

#[test]
fn a_near_price_carries_its_mark() {
    let mut saved = example().unwrap();
    saved[1].list[4].approximate = true;
    let all = Bench::opened("near", Some(saved)).show();
    assert_eq!(all.iter().filter(|seen| seen.text == "≈ 8.9").count(), 2);
    assert_eq!(
        all.iter().filter(|seen| seen.text.starts_with('≈')).count(),
        2
    );
}

#[test]
fn a_folded_stash_stays_folded_and_a_search_looks_inside() {
    let mut bench = Bench::opened("fold", example());
    bench.click("▼ Currency");
    bench.restart();
    let all = bench.show();
    assert!(has(&all, "▶ Currency") && has(&all, "55.88") && !has(&all, "Exalted Orb"));
    bench.click("Tên vật phẩm hoặc kho");
    bench.retype("exalted");
    let all = bench.show();
    for text in [
        "1 dòng khớp · 3 Divine Orb",
        "▼ Currency",
        "Exalted Orb",
        "128.28 Divine Orb",
    ] {
        find(&all, text);
    }
    assert!(!has(&all, "Kalandra's Touch"));
    find(&bottom(&mut bench), "Không có món nào khớp");
    bench.restart();
    assert!(!has(&bench.show(), "Exalted Orb"));
}

#[test]
fn a_column_head_sorts_inside_each_stash() {
    let mut bench = Bench::opened("sort", example());
    let above = |all: &[Seen], a: &str, b: &str| find(all, a).rect.top() < find(all, b).rect.top();
    assert!(above(
        &bench.show(),
        "Kalandra's Touch Ring",
        "Eshtera's Path Ring"
    ));
    bench.click("Vật phẩm");
    let all = bench.show();
    find(&all, "Vật phẩm ▲");
    assert!(
        above(&all, "Eshtera's Path Ring", "Kalandra's Touch Ring")
            && above(&all, "▼ Quad 1", "▼ Currency")
    );
}

#[test]
fn two_thousand_lines_draw_only_what_is_visible_and_the_wheel_moves_the_list_first() {
    let mut saved = example().unwrap();
    saved[1].list = (0..2_000)
        .map(|n| {
            line(
                &format!("Kho {}", n % 20),
                &format!("Orb {n}"),
                "",
                Rarity::Other,
                1,
                Some(1.0),
            )
        })
        .collect();
    let mut bench = Bench::opened("many", Some(saved));
    let first = bench.show();
    assert!(first.len() < 200, "{} texts", first.len());
    wheel(&mut bench, pos2(700.0, 400.0), 5);
    let all = bench.show();
    assert!(
        !has(&all, "Orb 0") || find(&all, "Orb 0").rect.top() < find(&first, "Orb 0").rect.top()
    );
    assert_eq!(
        find(&all, "Danh sách").rect.top(),
        find(&first, "Danh sách").rect.top()
    );
}

#[test]
fn icons_come_from_the_file_and_a_missing_one_leaves_an_empty_frame() {
    let mut saved = example().unwrap();
    saved[1].list[3].icon_url = "https://assets.poe.ninja/d.webp".into();
    saved[1].list[4].icon_url = "https://assets.poe.ninja/c.webp".into(); // not fetched yet
    let mut bench = Bench::new("icons", Some(saved));
    Store::open(&bench.file)
        .unwrap()
        .save_icon("https://assets.poe.ninja/d.webp", &webp())
        .unwrap();
    bench.page.opened(&bench.ctx, NOW);
    bench.show();
    let loaded = bench
        .ctx
        .tex_manager()
        .read()
        .allocated()
        .filter(|(_, texture)| texture.name.contains("assets.poe.ninja"))
        .count();
    assert_eq!(loaded, 1);
    let all = bench.show();
    assert_eq!(
        find(&all, "Kalandra's Touch Ring").rect.left().round(),
        find(&all, "Eshtera's Path Ring").rect.left().round()
    );
}

#[test]
fn an_empty_merchants_tab_says_so_and_no_english_slips_in() {
    let mut saved = example().unwrap();
    saved[1].sale.clear();
    let mut bench = Bench::opened("words", Some(saved));
    let mut all = bench.show();
    all.extend(bottom(&mut bench));
    find(&all, "Chưa treo món nào trong Merchant's Tab");
    for word in [
        "stash", "refresh", "league", "search", "total", "price", "item", "loading", "error",
        "public",
    ] {
        let found = all.iter().find(|seen| {
            seen.text
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .any(|part| part == word)
        });
        assert!(
            found.is_none(),
            "{word}: {:?}",
            found.map(|seen| &seen.text)
        );
    }
}
