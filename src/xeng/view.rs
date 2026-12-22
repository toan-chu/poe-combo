//! The XèngPOE page: shows what the store holds and tells the worker what to do.

use super::http::WebHttp;
use super::setup::{Choice, Setup};
use super::store::Store;
use super::text::{countdown, day_and_hour, local_time};
use super::value::Snapshot;
use super::worker::{Connect, Event, Worker};
use super::*;
use crate::appearance::{self, GOLD, MUTED, RED};
use eframe::egui::{
    self, Align, Button, Label, Layout, Rect, RichText, Sense, StrokeKind, Ui, UiBuilder, Vec2,
    vec2,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Coming back this soon after leaving, or after a refresh, keeps the numbers as they are.
const FRESH: i64 = 5 * 60_000;
/// The setting that holds the profile in use.
const PROFILE: &str = "profile";
/// The setting that tells the player has read what a public stash means.
const WARNED: &str = "warned";
/// The bar on top holds two lines of this height.
const BAR: f32 = 76.0;
const LINE: f32 = 26.0;
const NOTICE: f32 = 28.0;

const NOTHING_FOUND: &str = "Không thấy món nào. Kiểm tra tên tài khoản, mùa giải, kho đã để công khai và có đồ, hoặc đợi vài phút";
const NO_PRICES: &str = "Chưa lấy được giá từ poe.ninja, lần tải này không được lưu";

pub struct XengPage {
    database: PathBuf,
    connect: Connect,
    /// None until the player comes here for the first time.
    desk: Option<Answer<Desk>>,
    away_since: Option<i64>,
}

impl XengPage {
    /// Opens nothing yet, so a damaged file never gets in the way of the combos.
    pub fn new(database: PathBuf, connect: Connect) -> Self {
        Self {
            database,
            connect,
            desk: None,
            away_since: None,
        }
    }

    /// The real sites, and a file next to `settings.json`.
    pub fn on_this_computer() -> Self {
        let database = std::env::var_os("LOCALAPPDATA")
            .map(|folder| PathBuf::from(folder).join("PoECombo").join("xengpoe.db"))
            .unwrap_or_default();
        Self::new(database, Arc::new(|| Box::new(WebHttp::new())))
    }

    /// The page comes into view, or the window does while this page is in front.
    pub fn opened(&mut self, ctx: &egui::Context, now: i64) {
        let left_at = self.away_since.take();
        if !matches!(self.desk, Some(Ok(_))) {
            self.desk = Some(Desk::open(&self.database, self.connect.clone(), ctx));
        }
        if let Some(Ok(desk)) = &mut self.desk {
            desk.opened(left_at, now);
        }
    }

    pub fn left(&mut self, now: i64) {
        self.away_since = Some(now);
    }

    pub fn away_since(&self) -> Option<i64> {
        self.away_since
    }

    pub fn draw(&mut self, ui: &mut Ui, now: i64) {
        let start_over = match &mut self.desk {
            Some(Ok(desk)) => {
                desk.draw(ui, now);
                false
            }
            Some(Err(error)) => wants_new_file(ui, error),
            None => false,
        };
        if start_over {
            self.start_over(ui.ctx(), now);
        }
    }

    /// Puts the file that cannot be opened aside and begins with a new one.
    fn start_over(&mut self, ctx: &egui::Context, now: i64) {
        let aside = format!("xengpoe.broken-{}.db", now / 1000);
        match std::fs::rename(&self.database, self.database.with_file_name(aside)) {
            Ok(()) => self.opened(ctx, now),
            Err(error) => self.desk = Some(Err(SourceError::Storage(error.to_string()))),
        }
    }
}

/// Everything behind the page once its file is open.
struct Desk {
    store: Store,
    worker: Worker,
    profile: Option<Profile>,
    now: Option<Snapshot>,
    /// The refresh before `now`, to compare with.
    before: Option<Snapshot>,
    /// None while no refresh is running.
    progress: Option<Progress>,
    /// Why there are no new numbers, until the next refresh begins.
    notice: Option<String>,
    /// Takes the place of the page while the player chooses an account.
    setup: Option<Setup>,
}

impl Desk {
    fn open(database: &Path, connect: Connect, ctx: &egui::Context) -> Answer<Self> {
        let store = Store::open(database)?;
        let ctx = ctx.clone();
        let worker = Worker::start(database, connect, Arc::new(move || ctx.request_repaint()))?;
        let profile = match store.setting(PROFILE)?.and_then(|id| id.parse().ok()) {
            Some(id) => store.profile_by_id(id)?,
            None => None,
        };
        let mut desk = Self {
            store,
            worker,
            profile,
            now: None,
            before: None,
            progress: None,
            notice: None,
            setup: None,
        };
        desk.load()?;
        if desk.profile.is_none() {
            desk.choose_account()?;
        }
        Ok(desk)
    }

    fn opened(&mut self, left_at: Option<i64>, now: i64) {
        // A refresh may have ended while the other page was in front.
        self.receive();
        let finished_at = self.now.as_ref().map(|snapshot| snapshot.finished_at);
        if should_refresh_on_open(now, left_at, finished_at, self.progress.is_some()) {
            self.refresh();
        }
    }

    /// Reads the two newest refreshes of the profile in use.
    fn load(&mut self) -> Answer<()> {
        if let Some(profile) = &self.profile {
            self.now = self.store.snapshot(profile.id, 0)?;
            self.before = self.store.snapshot(profile.id, 1)?;
        }
        Ok(())
    }

    /// Shows the form, filled in with the account in use.
    fn choose_account(&mut self) -> Answer<()> {
        let mut setup = Setup {
            understood: self.store.setting(WARNED)?.is_some(),
            ..Setup::default()
        };
        if let Some(profile) = &self.profile {
            setup.account.clone_from(&profile.account);
            setup.league.clone_from(&profile.league);
        }
        self.setup = Some(setup);
        self.worker.leagues();
        Ok(())
    }

    /// Moves to another account or league. Each pair keeps a history of its own.
    fn use_account(&mut self, account: &str, league: &str) -> Answer<()> {
        let profile = self.store.profile(account, league)?;
        self.store.set_setting(PROFILE, &profile.id.to_string())?;
        self.store.set_setting(WARNED, "1")?;
        self.profile = Some(profile);
        self.setup = None;
        self.load()?;
        self.refresh();
        Ok(())
    }

    fn refresh(&mut self) {
        if let Some(profile) = &self.profile {
            self.worker.refresh(profile);
            self.progress = Some(Progress::Searching);
            self.notice = None;
        }
    }

    fn stop(&mut self) {
        self.worker.stop();
        self.end(Some(explain(&SourceError::Stopped)));
    }

    fn end(&mut self, notice: Option<String>) {
        self.progress = None;
        self.notice = notice;
    }

    /// Takes in what the worker has done since the last time.
    fn receive(&mut self) {
        for event in self.worker.events() {
            match event {
                // One can still be on its way when the player presses stop.
                Event::Progress(progress) => {
                    if self.progress.is_some() {
                        self.progress = Some(progress);
                    }
                }
                Event::Saved => {
                    let problem = self.load().err();
                    self.end(problem.as_ref().map(explain));
                }
                Event::Unpriced(snapshot) => {
                    self.now = Some(snapshot);
                    self.before = None;
                    self.end(Some(NO_PRICES.into()));
                }
                Event::Empty => self.end(Some(NOTHING_FOUND.into())),
                Event::Failed(error) => self.end(Some(explain(&error))),
                Event::Leagues(answer) => {
                    if let Some(setup) = &mut self.setup {
                        setup.listed(answer);
                    }
                }
                Event::IconSaved => {}
            }
        }
    }

    /// Tells the player about a failed read or write instead of hiding it.
    fn note(&mut self, done: Answer<()>) {
        if let Err(error) = done {
            self.notice = Some(explain(&error));
        }
    }

    fn draw(&mut self, ui: &mut Ui, now: i64) {
        self.receive();
        if let Some(setup) = &mut self.setup {
            match setup.show(ui, self.profile.is_some()) {
                Choice::None => {}
                Choice::Save { account, league } => {
                    let done = self.use_account(&account, &league);
                    self.note(done);
                }
                Choice::Cancel => self.setup = None,
                Choice::Retry => {
                    setup.leagues = None;
                    self.worker.leagues();
                }
            }
        } else {
            self.bar(ui, now);
        }
        if let Some(notice) = &self.notice {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), NOTICE),
                Layout::left_to_right(Align::Center),
                |ui| ui.add(Label::new(RichText::new(notice).color(RED)).truncate()),
            );
        }
    }

    /// Whose stash this is and how recent it is. Stays in place while the page scrolls.
    fn bar(&mut self, ui: &mut Ui, now: i64) {
        let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAR), Sense::hover());
        boxed(ui, place, "bar", vec2(14.0, 10.0), |ui| {
            let spacing = ui.spacing_mut();
            spacing.interact_size.y = LINE;
            spacing.button_padding.y = 3.0;
            spacing.item_spacing.y = 4.0;
            ui.horizontal(|ui| self.account_line(ui));
            ui.horizontal(|ui| self.time_line(ui, now));
        });
    }

    fn account_line(&mut self, ui: &mut Ui) {
        if let Some(profile) = &self.profile {
            ui.label(format!("{} · {}", profile.account, profile.league));
        }
        if ui.button("Đổi").clicked() {
            let done = self.choose_account();
            self.note(done);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let size = vec2(96.0, LINE);
            if self.progress.is_some() {
                if ui.add(Button::new("Dừng").min_size(size)).clicked() {
                    self.stop();
                }
            } else if ui
                .add(appearance::primary("Tải lại").min_size(size))
                .clicked()
            {
                self.refresh();
            }
        });
    }

    fn time_line(&mut self, ui: &mut Ui, now: i64) {
        let (text, color) = match (&self.progress, &self.now) {
            (Some(progress), _) => (progress_text(progress, now), GOLD),
            (None, Some(snapshot)) => (updated(snapshot), MUTED),
            (None, None) => ("Chưa tải lần nào".into(), MUTED),
        };
        if matches!(self.progress, Some(Progress::Waiting { .. })) {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        ui.add(Label::new(RichText::new(text).size(13.0).color(color)).truncate());
    }
}

/// Opening the page refreshes, except while a refresh is running and shortly after the last one
/// or after leaving. A time in the future means the clock was set back, so it says nothing.
pub fn should_refresh_on_open(
    now: i64,
    left_at: Option<i64>,
    finished_at: Option<i64>,
    running: bool,
) -> bool {
    let recent = |time: Option<i64>| time.is_some_and(|time| (0..=FRESH).contains(&(now - time)));
    !running && !recent(left_at) && !recent(finished_at)
}

pub fn progress_text(progress: &Progress, now: i64) -> String {
    match progress {
        Progress::Searching => "Đang tìm đồ trong kho công khai".into(),
        Progress::Reading { done, total } => format!("Đã đọc {done}/{total} món"),
        Progress::Waiting { until } => format!(
            "Đang chờ trang giao dịch, tiếp tục sau {}",
            countdown(until - now)
        ),
        Progress::Pricing => "Đang lấy giá từ poe.ninja".into(),
    }
}

pub fn explain(error: &SourceError) -> String {
    match error {
        SourceError::Stopped => "Đã dừng".into(),
        SourceError::Offline(_) => {
            "Không kết nối được trang giao dịch. Bấm Tải lại để thử lại".into()
        }
        SourceError::Limited { until } => format!(
            "Trang giao dịch đang giới hạn. Bấm Tải lại sau {}",
            local_time(*until)
        ),
        SourceError::Refused(_) => "Trang giao dịch từ chối yêu cầu".into(),
        SourceError::Rejected(_) => {
            "Sai tài khoản hoặc mùa giải đã đóng. Bấm Đổi để chọn lại".into()
        }
        SourceError::Changed(_) => "Trang giao dịch đã thay đổi, cần bản ứng dụng mới".into(),
        SourceError::Storage(reason) => format!("Không đọc hoặc lưu được số liệu: {reason}"),
    }
}

/// How recent the numbers are, and what they lack.
fn updated(snapshot: &Snapshot) -> String {
    let (day, hour) = day_and_hour(snapshot.finished_at);
    let mut parts = vec![format!("Cập nhật {day} {hour}")];
    if snapshot.missing > 0 {
        parts.push(format!("Thiếu {} món", snapshot.missing));
    }
    if snapshot.priced_at > 0 {
        let (price_day, price_hour) = day_and_hour(snapshot.priced_at);
        let when = if price_day == day {
            price_hour
        } else {
            format!("{price_day} {price_hour}")
        };
        parts.push(format!("Giá poe.ninja lúc {when}"));
    }
    parts.push("Dữ liệu có thể trễ vài phút".into());
    parts.join(" · ")
}

/// The page while its file cannot be opened. True once the player asks for a new file.
fn wants_new_file(ui: &mut Ui, error: &SourceError) -> bool {
    let panel = appearance::settings_panel().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Không mở được dữ liệu của XèngPOE")
                .font(appearance::heading_vi(22.0))
                .color(GOLD),
        );
        ui.label(RichText::new(explain(error)).color(RED));
        ui.label(
            "Combo vẫn chạy bình thường. Khi tạo file mới, file cũ được đổi tên chứ không bị xóa.",
        );
        ui.add_space(6.0);
        ui.button("Tạo file mới").clicked()
    });
    panel.inner
}

/// One box at an exact place. Nothing inside can push the rest of the page around.
fn boxed(ui: &mut Ui, place: Rect, name: &str, margin: Vec2, contents: impl FnOnce(&mut Ui)) {
    let look = appearance::settings_panel();
    ui.painter().rect(
        place,
        look.corner_radius,
        look.fill,
        look.stroke,
        StrokeKind::Inside,
    );
    let inside = UiBuilder::new()
        .id_salt(name)
        .max_rect(place.shrink2(margin));
    contents(&mut ui.new_child(inside));
}

#[cfg(test)]
mod tests {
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
            let file =
                std::env::temp_dir().join(format!("xeng-page-{name}-{}.db", std::process::id()));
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
                let below_banner =
                    Rect::from_min_max(pos2(16.0, 120.0), screen.max - vec2(16.0, 16.0));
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
        let (chaos, exalted, other, unique) =
            (1.0 / 24.6, 1.0 / 300.0, Rarity::Other, Rarity::Unique);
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

    #[test]
    fn prices_from_another_day_show_their_day() {
        let at = |priced_at| {
            updated(&Snapshot {
                finished_at: NOW,
                priced_at,
                ..Default::default()
            })
        };
        let (day, hour) = day_and_hour(NOW);
        assert_eq!(
            at(NOW),
            format!(
                "Cập nhật {day} {hour} · Giá poe.ninja lúc {hour} · Dữ liệu có thể trễ vài phút"
            )
        );
        let old = NOW - 3 * 24 * 60 * MINUTE;
        assert!(at(old).contains(&format!("Giá poe.ninja lúc {}", local_time(old))));
        assert!(!at(0).contains("poe.ninja"), "there was no price at all");
    }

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
}
