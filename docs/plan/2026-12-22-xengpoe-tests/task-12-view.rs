#[test]
fn nothing_is_read_until_the_warning_is_accepted() {
    let mut bench = Bench::opened("setup", None);
    bench.now = now_ms();
    bench.wait("Conquerors of Wraeclast"); // the current season is preselected
    bench.click("TenTaiKhoan#1234"); // the hint in the empty field
    bench.retype("  Ten#1234 ");
    bench.click("Lưu và tải kho");
    assert_eq!(bench.http.searches(), 0);
    bench.click("Tôi đã hiểu");
    bench.click("Lưu và tải kho");
    bench.wait("Cập nhật ");
    assert!(has(&bench.show(), "Ten#1234 · Conquerors of Wraeclast"));
    let calls = bench.http.site.lock().unwrap().calls.join("\n");
    assert!(
        calls.contains(r#""account":{"input":"Ten#1234"}"#),
        "pasted spaces must be trimmed"
    );
}

#[test]
fn the_season_list_can_be_asked_for_again() {
    let mut bench = Bench::new("seasons", None);
    bench.http.site.lock().unwrap().ninja_down = true;
    bench.page.opened(&bench.ctx, NOW);
    bench.wait("Không lấy được danh sách mùa giải");
    bench.http.site.lock().unwrap().ninja_down = false;
    bench.click("Thử lại");
    bench.wait("Conquerors of Wraeclast");
}

#[test]
fn changing_the_account_stops_the_old_refresh_and_keeps_its_history() {
    let mut bench = Bench::opened("change", example());
    bench.now = now_ms();
    let store = Store::open(&bench.file).unwrap();
    store
        .set_setting("trade_blocked_until", &(bench.now + 600_000).to_string())
        .unwrap();
    bench.click("Tải lại");
    bench.wait("Đang chờ trang giao dịch");
    bench.click("Đổi");
    bench.wait("Conquerors of Wraeclast"); // the list arrives although the old refresh waits ten minutes
    bench.click("Hủy");
    assert!(has(&bench.show(), "Đang chờ trang giao dịch"));
    store.set_setting("trade_blocked_until", "0").unwrap();
    bench.click("Đổi");
    bench.wait("Lưu và tải kho");
    bench.click("TenTaiKhoan#1234");
    bench.retype("Khac#1");
    bench.wait("Conquerors of Wraeclast");
    bench.click("Lưu và tải kho"); // the warning was accepted before and is not asked again
    bench.wait("Cập nhật ");
    assert!(has(&bench.show(), "Khac#1 · Conquerors of Wraeclast"));
    let count = |account| {
        store
            .history(
                store
                    .profile(account, "Conquerors of Wraeclast")
                    .unwrap()
                    .id,
            )
            .unwrap()
            .len()
    };
    assert_eq!((count("TenTaiKhoan#1234"), count("Khac#1")), (2, 1));
}
