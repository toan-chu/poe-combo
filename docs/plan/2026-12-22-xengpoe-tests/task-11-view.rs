use super::*;
use crate::{
    appearance,
    xeng::{
        fake::*,
        store::Store,
        text::local_time,
        value::{Line, Snapshot},
        worker::now_ms,
    },
};
use eframe::egui::{
    Color32, Context, Event as Input, Key, Modifiers, PointerButton, RawInput, Rect, Shape,
    UiBuilder, Vec2, pos2, vec2,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const NOW: i64 = 1_766_400_000_000;
const MINUTE: i64 = 60_000;

/// One piece of text that can be seen.
struct Seen {
    text: String,
    rect: Rect,
    clip: Rect,
    color: Color32,
    struck: bool,
    elided: bool,
}

fn find<'a>(all: &'a [Seen], text: &str) -> &'a Seen {
    let texts = || all.iter().map(|seen| &seen.text).collect::<Vec<_>>();
    all.iter()
        .find(|seen| seen.text == text)
        .unwrap_or_else(|| panic!("{text} is missing from {:?}", texts()))
}

fn has(all: &[Seen], part: &str) -> bool {
    all.iter().any(|seen| seen.text.contains(part))
}

/// The page in an offscreen window, with its own SQLite file and a made-up trade site.
struct Bench {
    page: XengPage,
    ctx: Context,
    size: Vec2,
    now: i64,
    http: FakeHttp,
    file: PathBuf,
}

impl Bench {
    /// `saved` holds earlier refreshes. None means no account was ever chosen.
    fn new(name: &str, saved: Option<Vec<Snapshot>>) -> Self {
        let file = std::env::temp_dir().join(format!("xeng-page-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        if let Some(saved) = saved {
            let mut store = Store::open(&file).unwrap();
            let profile = store
                .profile("TenTaiKhoan#1234", "Conquerors of Wraeclast")
                .unwrap();
            store
                .set_setting("profile", &profile.id.to_string())
                .unwrap();
            store.set_setting("warned", "1").unwrap();
            store
                .save_prices(
                    &profile.league,
                    "Currency",
                    None,
                    &prices().entries[..3],
                    NOW,
                )
                .unwrap();
            for snapshot in &saved {
                store.save_snapshot(profile.id, "trade", snapshot).unwrap();
            }
        }
        let (http, ctx) = (
            FakeHttp::with(vec![orb(1, "Divine Orb", 3)]),
            Context::default(),
        );
        appearance::Artwork::configure(&ctx);
        Self {
            page: XengPage::new(file.clone(), http.connect()),
            ctx,
            size: vec2(1040.0, 700.0),
            now: NOW,
            http,
            file,
        }
    }
    fn opened(name: &str, saved: Option<Vec<Snapshot>>) -> Self {
        let mut bench = Self::new(name, saved);
        bench.page.opened(&bench.ctx, NOW);
        bench
    }
    /// Like closing the app and opening it again.
    fn restart(&mut self) {
        self.page = XengPage::new(self.file.clone(), self.http.connect());
        self.page.opened(&self.ctx, self.now);
    }
    fn frame(&mut self, events: Vec<Input>) -> Vec<Seen> {
        let (page, now, screen) = (
            &mut self.page,
            self.now,
            Rect::from_min_size(pos2(0.0, 0.0), self.size),
        );
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            let below_banner = Rect::from_min_max(pos2(16.0, 120.0), screen.max - vec2(16.0, 16.0));
            ui.scope_builder(UiBuilder::new().max_rect(below_banner), |ui| {
                page.draw(ui, now)
            });
        });
        output.textures_delta.clear();
        fn walk(shape: &Shape, clip: Rect, all: &mut Vec<Seen>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, clip, all)),
                Shape::Text(text) => {
                    let (job, rect) = (&text.galley.job, text.visual_bounding_rect());
                    let format = &job.sections[0].format;
                    let struck = format.strikethrough.width > 0.0;
                    all.push(Seen {
                        text: job.text.clone(),
                        rect,
                        clip,
                        color: format.color,
                        struck,
                        elided: text.galley.elided,
                    });
                }
                _ => {}
            }
        }
        let mut all = vec![];
        for item in &output.shapes {
            walk(&item.shape, item.clip_rect, &mut all);
        }
        all.retain(|seen| seen.clip.intersects(seen.rect));
        all
    }
    fn show(&mut self) -> Vec<Seen> {
        self.frame(vec![]);
        self.frame(vec![])
    }
    fn click(&mut self, text: &str) {
        let pos = find(&self.show(), text).rect.center();
        for pressed in [true, false] {
            let press = Input::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Input::PointerMoved(pos), press]);
        }
    }
    /// Replaces everything in the focused field.
    fn retype(&mut self, text: &str) {
        let key = Input::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        self.frame(vec![key, Input::Text(text.into())]);
    }
    fn wait(&mut self, part: &str) {
        let start = Instant::now();
        while !has(&self.show(), part) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{part} never appeared"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Bench {
    /// Closes the file first, since Windows does not delete one that is open.
    fn drop(&mut self) {
        self.page = XengPage::new(PathBuf::new(), self.http.connect());
        for _ in 0..100 {
            if std::fs::remove_file(&self.file).is_ok() || !self.file.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn line(
    stash: &str,
    name: &str,
    base: &str,
    rarity: Rarity,
    quantity: u32,
    unit: Option<f64>,
) -> Line {
    Line {
        stash: stash.into(),
        name: name.into(),
        base: base.into(),
        rarity,
        quantity,
        unit,
        approximate: false,
        ask: None,
        icon_url: String::new(),
    }
}

fn asked(
    stash: &str,
    name: &str,
    base: &str,
    rarity: Rarity,
    amount: f64,
    code: &str,
    unit: f64,
) -> Line {
    Line {
        ask: Some(Ask {
            amount,
            currency: code.into(),
        }),
        ..line(stash, name, base, rarity, 1, Some(unit))
    }
}

/// The spec's example: last time also had Dump 1, now two stashes and four items on sale.
fn example() -> Option<Vec<Snapshot>> {
    let (chaos, exalted, other, unique) = (1.0 / 24.6, 1.0 / 300.0, Rarity::Other, Rarity::Unique);
    let before = Snapshot {
        finished_at: NOW - 400 * MINUTE,
        priced_at: NOW - 400 * MINUTE,
        chaos_per_divine: 25.9,
        list: vec![
            line("Currency", "Divine Orb", "", other, 100, Some(1.0)),
            line("Dump 1", "Chaos Orb", "", other, 10, Some(1.0 / 25.9)),
        ],
        ..Default::default()
    };
    let now = Snapshot {
        finished_at: NOW - MINUTE,
        priced_at: NOW - 30 * MINUTE,
        chaos_per_divine: 24.6,
        missing: 2,
        list: vec![
            line("Currency", "Divine Orb", "", other, 48, Some(1.0)),
            line("Currency", "Chaos Orb", "", other, 120, Some(chaos)),
            line("Currency", "Exalted Orb", "", other, 900, Some(exalted)),
            line("Quad 1", "Kalandra's Touch", "Ring", unique, 1, Some(63.5)),
            line("Quad 1", "Eshtera's Path", "Ring", unique, 1, Some(8.9)),
            line("Quad 1", "Heavy Belt", "", unique, 1, None),
        ],
        sale: vec![
            asked(
                "Shop 1",
                "Kraken Spiral",
                "Stellar Amulet",
                Rarity::Rare,
                12.0,
                "divine",
                12.0,
            ),
            asked(
                "Shop 1",
                "Dread Coil",
                "Sapphire Ring",
                Rarity::Rare,
                5.0,
                "divine",
                5.0,
            ),
            asked(
                "Shop 1",
                "Storm Grasp",
                "Heavy Belt",
                Rarity::Normal,
                40.0,
                "exalted",
                40.0 * exalted,
            ),
            asked(
                "Shop 2",
                "Glowing Emerald of Haste",
                "",
                Rarity::Magic,
                10.0,
                "chaos",
                10.0 * chaos,
            ),
        ],
        ..Default::default()
    };
    Some(vec![before, now])
}

#[test]
fn five_minutes_decide_whether_opening_refreshes() {
    let ago = |minutes: i64| Some(NOW - minutes * MINUTE);
    for (left, finished, running, wanted) in [
        (None, None, false, true),
        (ago(4), ago(60), false, false),
        (ago(6), ago(60), false, true),
        (ago(6), ago(4), false, false),
        (None, ago(4), false, false),
        (None, ago(6), false, true),
        (ago(6), ago(60), true, false),
        (ago(-60), ago(-60), false, true), // the last one: the clock was set back
    ] {
        assert_eq!(
            should_refresh_on_open(NOW, left, finished, running),
            wanted,
            "{left:?} {finished:?} {running}"
        );
    }
}

#[test]
fn progress_is_told_in_words() {
    for (progress, text) in [
        (Progress::Searching, "Đang tìm đồ trong kho công khai"),
        (
            Progress::Reading {
                done: 180,
                total: 400,
            },
            "Đã đọc 180/400 món",
        ),
        (
            Progress::Waiting {
                until: NOW + 150_100,
            },
            "Đang chờ trang giao dịch, tiếp tục sau 2:31",
        ),
        (Progress::Pricing, "Đang lấy giá từ poe.ninja"),
    ] {
        assert_eq!(progress_text(&progress, NOW), text);
    }
}

#[test]
fn coming_back_within_five_minutes_keeps_the_numbers_but_the_button_always_works() {
    let mut bench = Bench::new("rule", Some(vec![]));
    let start = now_ms();
    bench.now = start;
    bench.page.opened(&bench.ctx, start);
    bench.wait("Cập nhật ");
    bench.page.left(start + 10 * MINUTE);
    bench.page.opened(&bench.ctx, start + 14 * MINUTE);
    assert!(has(&bench.show(), "Tải lại"));
    bench.click("Tải lại");
    assert!(has(&bench.show(), "Dừng"));
    bench.click("Dừng");
    bench.wait("Đã dừng");
    bench.page.left(start + 20 * MINUTE);
    bench.page.opened(&bench.ctx, start + 26 * MINUTE);
    assert!(has(&bench.show(), "Dừng"));
}

#[test]
fn a_failure_is_explained_while_the_last_numbers_stay() {
    for (status, text) in [
        (403, "Trang giao dịch từ chối yêu cầu"),
        (
            400,
            "Sai tài khoản hoặc mùa giải đã đóng. Bấm Đổi để chọn lại",
        ),
        (200, "Trang giao dịch đã thay đổi, cần bản ứng dụng mới"),
        (
            503,
            "Không kết nối được trang giao dịch. Bấm Tải lại để thử lại",
        ),
    ] {
        let mut bench = Bench::opened(&format!("refused-{status}"), example());
        assert!(has(
            &bench.show(),
            "TenTaiKhoan#1234 · Conquerors of Wraeclast"
        ));
        bench.http.answer_with(vec![reply(status, &[], "<html>")]);
        bench.click("Tải lại");
        bench.wait(text);
        assert!(has(
            &bench.show(),
            &format!(
                "Cập nhật {} · Thiếu 2 món · Giá poe.ninja lúc",
                local_time(NOW - MINUTE)
            )
        ));
        assert_eq!(bench.http.searches(), 1);
    }
}

#[test]
fn a_broken_file_is_replaced_only_when_asked() {
    let mut bench = Bench::new("broken", None);
    std::fs::write(&bench.file, "not a database ".repeat(40)).unwrap();
    bench.page.opened(&bench.ctx, NOW);
    assert!(has(&bench.show(), "Không mở được dữ liệu của XèngPOE"));
    assert!(
        std::fs::read_to_string(&bench.file)
            .unwrap()
            .starts_with("not a database")
    );
    bench.click("Tạo file mới");
    assert!(!has(&bench.show(), "Không mở được dữ liệu của XèngPOE"));
    let kept = bench
        .file
        .with_file_name(format!("xengpoe.broken-{}.db", NOW / 1000));
    assert!(
        std::fs::read_to_string(&kept)
            .unwrap()
            .starts_with("not a database")
    );
    std::fs::remove_file(kept).unwrap();
}
