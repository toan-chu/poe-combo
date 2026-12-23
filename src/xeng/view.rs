//! The XèngPOE page: shows what the store holds and tells the worker what to do.

use super::boxes::{self, INSIDE};
use super::button::refresh_button;
use super::http::WebHttp;
use super::icons::decode;
use super::layout::{self, BAR, GAP, bento};
use super::orbs::Orbs;
use super::rows::Sort;
use super::setup::{Choice, Setup};
use super::store::{ListBox, Point, Store};
use super::tables::{Clicked, Table, sale_height};
use super::text::{Unit, countdown, day_and_hour, local_time};
use super::value::Snapshot;
use super::worker::{Connect, Event, Worker};
use super::*;
use crate::appearance::{self, GOLD, MUTED, RED};
use crate::soft::{self, Lamp};
use eframe::egui::{
    self, Align, Label, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit,
    TextureFilter, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, load::SizedTexture, pos2,
    vec2,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Coming back this soon after leaving, or after a refresh, keeps the numbers as they are.
const FRESH: i64 = 5 * 60_000;
/// The setting that holds the profile in use.
const PROFILE: &str = "profile";
/// The setting that tells the player has read what a public stash means.
const WARNED: &str = "warned";
/// The setting that holds the orb every amount is shown in.
const UNIT: &str = "unit";
const NOTICE: f32 = 28.0;
const SEARCH: &str = "Tìm tên vật phẩm hoặc kho";

const NOTHING_FOUND: &str = "Không thấy món nào. Kiểm tra tên tài khoản, mùa giải, kho đã để công khai và có đồ, hoặc đợi vài phút";
const NO_PRICES: &str = "Chưa lấy được giá từ poe.ninja, lần tải này không được lưu";
/// The translation of what Grinding Gear Games asks public tools to say. README has the original.
const DISCLAIMER: &str = "Sản phẩm này không liên kết với Grinding Gear Games và không được Grinding Gear Games bảo trợ dưới bất kỳ hình thức nào.";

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

    #[cfg(test)]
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

/// How the player has arranged one of the two lists.
#[derive(Default)]
struct Arranged {
    folded: HashSet<String>,
    sort: Sort,
}

/// Everything behind the page once its file is open.
struct Desk {
    store: Store,
    worker: Worker,
    profile: Option<Profile>,
    now: Option<Snapshot>,
    /// The refresh before `now`, to compare with.
    before: Option<Snapshot>,
    history: Vec<Point>,
    /// The names behind the codes of asking prices.
    names: HashMap<String, String>,
    /// Where the pictures of Divine Orb and Chaos Orb come from, None before the first prices.
    orbs: [Option<String>; 2],
    /// None for a picture that has not been fetched yet.
    icons: RefCell<HashMap<String, Option<TextureHandle>>>,
    unit: Unit,
    search: String,
    listed: Arranged,
    on_sale: Arranged,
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
        let unit = store.setting(UNIT)?;
        let unit = unit.and_then(|code| Unit::of_code(&code));
        let mut desk = Self {
            store,
            worker,
            profile,
            now: None,
            before: None,
            history: Vec::new(),
            names: HashMap::new(),
            orbs: [None, None],
            icons: RefCell::default(),
            unit: unit.unwrap_or_default(),
            search: String::new(),
            listed: Arranged::default(),
            on_sale: Arranged::default(),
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

    /// Reads what the store holds about the profile in use, all of it or nothing.
    fn load(&mut self) -> Answer<()> {
        if let Some(Profile { id, league, .. }) = &self.profile {
            let (now, before) = (self.store.snapshot(*id, 0)?, self.store.snapshot(*id, 1)?);
            let listed = self.store.collapsed(*id, ListBox::List)?;
            let on_sale = self.store.collapsed(*id, ListBox::Sale)?;
            let names = self.store.currency_names(league)?;
            let orb = |unit| self.store.orb_icon(league, unit);
            let orbs = [orb(Unit::Divine)?, orb(Unit::Chaos)?];
            self.history = self.store.history(*id)?;
            (self.now, self.before) = (now, before);
            (self.names, self.orbs) = (names, orbs);
            (self.listed.folded, self.on_sale.folded) = (listed, on_sale);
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
        self.load()?;
        self.search.clear();
        self.setup = None;
        self.refresh();
        Ok(())
    }

    fn refresh(&mut self) {
        if let Some(profile) = &self.profile {
            self.worker.refresh(profile);
            self.progress = Some(Progress::Searching { until: None });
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
                // Looks again for those it did not find so far.
                Event::IconSaved => self.icons.get_mut().retain(|_, icon| icon.is_some()),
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
        ui.spacing_mut().item_spacing.y = GAP;
        if self.setup.is_some() {
            self.setup_page(ui);
            return;
        }
        self.bar(ui, now);
        if let Some(notice) = &self.notice {
            let size = vec2(ui.available_width(), NOTICE);
            let (place, _) = ui.allocate_exact_size(size, Sense::hover());
            soft::cover(ui, place, "notice", vec2(INSIDE.x, 0.0), |ui| {
                soft::line(ui, NOTICE, |ui| {
                    soft::led(ui, RED);
                    ui.add(Label::new(notice).truncate());
                });
            });
        }
        self.bento_page(ui);
    }

    fn setup_page(&mut self, ui: &mut Ui) {
        let Some(setup) = &mut self.setup else { return };
        match setup.show(ui, self.profile.is_some()) {
            Choice::None => {}
            Choice::Save { account, league } => {
                let problem = self.use_account(&account, &league).err();
                if let Some(setup) = &mut self.setup {
                    setup.problem = problem.as_ref().map(explain);
                }
            }
            Choice::Cancel => self.setup = None,
            Choice::Retry => {
                setup.leagues = None;
                self.worker.leagues();
            }
        }
    }

    /// Everything below the bar, which stays in place while this scrolls.
    fn bento_page(&mut self, ui: &mut Ui) {
        let (ctx, in_view) = (ui.ctx().clone(), ui.available_size());
        let page = ScrollArea::vertical().id_salt("page").auto_shrink(false);
        page.show(ui, |ui| {
            let (now, before) = (self.now.as_ref(), self.before.as_ref());
            let rate = now.map_or(0.0, |now| now.chaos_per_divine);
            let icons = |url: &str| self.icon(&ctx, url);
            let [divine, chaos] = [0, 1].map(|orb: usize| icons(self.orbs[orb].as_ref()?));
            let orbs = Orbs { divine, chaos };
            let list = Table {
                now: now.map_or(&[], |now| &now.list),
                before: before.map_or(&[], |before| &before.list),
                collapsed: &self.listed.folded,
                search: &self.search,
                sort: self.listed.sort,
                unit: self.unit,
                rate,
                old_rate: before.map_or(0.0, |before| before.chaos_per_divine),
                names: &self.names,
                icons: &icons,
                orbs,
            };
            let sale = Table {
                now: now.map_or(&[], |now| &now.sale),
                before: before.map_or(&[], |before| &before.sale),
                collapsed: &self.on_sale.folded,
                sort: self.on_sale.sort,
                ..list
            };

            let notes = now.map_or(0, |now| boxes::notes(now, before, self.unit).len());
            let at = bento(
                Rect::from_min_size(ui.cursor().min, in_view),
                boxes::total_height(notes),
                sale_height(sale.rows().rows.len()),
            );
            soft::cover(ui, at.total, "total", INSIDE, |ui| {
                boxes::total_box(ui, now, before, self.unit, orbs);
            });
            soft::cover(ui, at.chart, "chart", INSIDE, |ui| {
                boxes::chart_box(ui, &self.history, self.unit, orbs);
            });
            let mut unit = self.unit;
            soft::cover(ui, at.rate, "rate", INSIDE, |ui| {
                unit = boxes::rate_box(ui, rate, self.unit, orbs);
            });
            let (mut in_list, mut in_sale) = (Clicked::default(), Clicked::default());
            soft::cover(ui, at.list, "list", INSIDE, |ui| in_list = list.list(ui));
            soft::cover(ui, at.sale, "sale", INSIDE, |ui| in_sale = sale.sale(ui));
            // Without a widget of its own, since one would cover the boxes and take the pointer.
            ui.advance_cursor_after_rect(at.sale);
            ui.label(RichText::new(DISCLAIMER).size(12.0).color(MUTED));

            self.show_in(unit);
            self.arrange(ListBox::List, in_list);
            self.arrange(ListBox::Sale, in_sale);
        });
    }

    /// Does what the player clicked in one of the lists. Folded stashes are remembered.
    fn arrange(&mut self, which: ListBox, clicked: Clicked) {
        let arranged = match which {
            ListBox::List => &mut self.listed,
            ListBox::Sale => &mut self.on_sale,
        };
        if let Some(sort) = clicked.sort {
            arranged.sort = sort;
        }
        if let (Some(stash), Some(profile)) = (clicked.stash, &self.profile) {
            let fold = !arranged.folded.remove(&stash);
            let done = self.store.set_collapsed(profile.id, which, &stash, fold);
            if fold {
                arranged.folded.insert(stash);
            }
            self.note(done);
        }
    }

    /// The picture at an address, once the worker has put it in the store.
    fn icon(&self, ctx: &egui::Context, url: &str) -> Option<SizedTexture> {
        let mut icons = self.icons.borrow_mut();
        let icon = icons.entry(url.to_owned()).or_insert_with(|| {
            let picture = decode(&self.store.icon(url).ok()??)?;
            // They are shown at a third of their size.
            let smooth = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
            Some(ctx.load_texture(url, picture, smooth))
        });
        icon.as_ref().map(SizedTexture::from_handle)
    }

    fn show_in(&mut self, unit: Unit) {
        if unit != self.unit {
            self.unit = unit;
            let done = self.store.set_setting(UNIT, unit.code());
            self.note(done);
        }
    }

    /// Stays in place while the page scrolls.
    fn bar(&mut self, ui: &mut Ui, now: i64) {
        let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAR), Sense::hover());
        soft::cover(ui, place, "bar", Vec2::ZERO, |ui| {
            let at = layout::bar(place);
            self.whose(ui, at.account);
            self.search(ui, at.search);
            self.how_recent(ui, at.status, now);
            if refresh_button(ui, at.button, self.progress.as_ref()) {
                if self.progress.is_some() {
                    self.stop();
                } else {
                    self.refresh();
                }
            }
        });
    }

    /// The account with the button to change it, and the league below.
    fn whose(&mut self, ui: &mut Ui, place: Rect) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
        ui.spacing_mut().button_padding.y = 3.0;
        soft::line(&mut ui, 30.0, |ui| {
            if let Some(profile) = &self.profile {
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width() - 60.0);
                    soft::text(ui, RichText::new(&profile.account));
                });
            }
            if ui.add(Lamp::new("Đổi")).clicked() {
                let done = self.choose_account();
                self.note(done);
            }
        });
        if let Some(profile) = &self.profile {
            soft::line(&mut ui, 24.0, |ui| {
                let league = RichText::new(&profile.league).size(13.0).color(MUTED);
                soft::text(ui, league);
            });
        }
    }

    fn search(&mut self, ui: &mut Ui, place: Rect) {
        let mut inside = ui.new_child(UiBuilder::new().max_rect(place));
        let search = TextEdit::singleline(&mut self.search).hint_text(SEARCH);
        let margin = Margin {
            left: 31,
            right: 9,
            top: 7,
            bottom: 7,
        };
        soft::field(&mut inside, place.size(), margin, search);
        let lens = pos2(place.left() + 16.0, place.center().y - 1.5);
        let stroke = Stroke::new(1.6, MUTED);
        let handle = [lens + vec2(3.6, 3.6), lens + vec2(8.0, 8.0)];
        inside.painter().circle_stroke(lens, 5.0, stroke);
        inside.painter().line_segment(handle, stroke);
    }

    /// What is being read right now, or how recent the numbers are.
    fn how_recent(&self, ui: &mut Ui, place: Rect, now: i64) {
        let (lines, color) = match (&self.progress, &self.now) {
            (Some(progress), _) => (progress_text(progress, now), GOLD),
            (None, Some(snapshot)) => (updated(snapshot), MUTED),
            (None, None) => (vec!["Chưa tải lần nào".into()], MUTED),
        };
        if self
            .progress
            .is_some_and(|progress| progress.until().is_some())
        {
            // For the seconds that are left.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let height = 17.0;
        let mut top = place.center().y - lines.len() as f32 * height / 2.0;
        for text in lines {
            let row = Rect::from_min_size(pos2(place.left(), top), vec2(place.width(), height));
            let inside = UiBuilder::new()
                .max_rect(row)
                .layout(Layout::right_to_left(Align::Center));
            let text = RichText::new(text).size(12.0).color(color);
            soft::text(&mut ui.new_child(inside), text);
            top += height;
        }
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

/// One line, and a second one while something has to be waited for.
pub fn progress_text(progress: &Progress, now: i64) -> Vec<String> {
    let (step, next) = match progress {
        Progress::Searching { .. } => ("Đang tìm đồ trong kho công khai".into(), "Tìm tiếp"),
        Progress::Reading { done, total, .. } => (format!("Đã đọc {done}/{total} món"), "Đọc tiếp"),
        Progress::Blocked { .. } => ("Trang giao dịch tạm chặn".into(), "Tự đọc tiếp"),
        Progress::Pricing => ("Đang lấy giá từ poe.ninja".into(), ""),
    };
    let wait = |until| format!("{next} sau {}", countdown(until - now));
    let mut lines = vec![step];
    lines.extend(progress.until().map(wait));
    lines
}

pub fn explain(error: &SourceError) -> String {
    match error {
        SourceError::Stopped => "Đã dừng".into(),
        SourceError::Offline(_) => {
            "Không kết nối được trang giao dịch. Bấm nút tải lại để thử lại".into()
        }
        SourceError::Limited { until } => format!(
            "Trang giao dịch đang giới hạn. Bấm nút tải lại sau {}",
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

/// How recent the numbers are and what they lack, in lines.
fn updated(snapshot: &Snapshot) -> Vec<String> {
    let (day, hour) = day_and_hour(snapshot.finished_at);
    let mut lines = vec![format!("Cập nhật {day} {hour}")];
    if snapshot.missing > 0 {
        lines[0] += &format!(" · Thiếu {} món", snapshot.missing);
    }
    if snapshot.priced_at > 0 {
        let (price_day, price_hour) = day_and_hour(snapshot.priced_at);
        let when = if price_day == day {
            price_hour
        } else {
            format!("{price_day} {price_hour}")
        };
        lines.push(format!("Giá poe.ninja lúc {when}"));
    }
    lines.push("Dữ liệu có thể trễ vài phút".into());
    lines
}

/// The page while its file cannot be opened. True once the player asks for a new file.
fn wants_new_file(ui: &mut Ui, error: &SourceError) -> bool {
    soft::cover_around(ui, Margin::same(18), |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Không mở được dữ liệu của XèngPOE")
                .font(appearance::heading_vi(22.0))
                .color(GOLD),
        );
        ui.horizontal(|ui| {
            soft::led(ui, RED);
            ui.label(explain(error));
        });
        ui.label(
            "Combo vẫn chạy bình thường. Khi tạo file mới, file cũ được đổi tên chứ không bị xóa.",
        );
        ui.add_space(6.0);
        ui.add(Lamp::new("Tạo file mới")).clicked()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance,
        xeng::{
            boxes::FADED,
            fake::*,
            store::Store,
            text::local_time,
            value::{Line, Snapshot},
            worker::now_ms,
        },
    };
    use eframe::egui::{
        Color32, Context, Event as Input, Key, Modifiers, PointerButton, Pos2, RawInput, Rect,
        Shape, UiBuilder, Vec2, pos2, vec2,
    };
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };

    const NOW: i64 = 1_766_400_000_000;
    const MINUTE: i64 = 60_000;

    /// One piece of text that can be seen, or the address of a picture in angle brackets.
    #[derive(Clone)]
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
            let textures = self.ctx.tex_manager();
            let address = |shape: &Shape| {
                let textures = textures.read();
                let name = &textures.meta(shape.texture_id())?.name;
                name.starts_with("https").then(|| format!("<{name}>"))
            };
            type Address<'a> = &'a dyn Fn(&Shape) -> Option<String>;
            fn walk(shape: &Shape, clip: Rect, address: Address, all: &mut Vec<Seen>) {
                if let Some(text) = address(shape) {
                    all.push(Seen {
                        text,
                        rect: shape.visual_bounding_rect(),
                        clip,
                        color: Color32::WHITE,
                        struck: false,
                        elided: false,
                    });
                }
                match shape {
                    Shape::Vec(shapes) => {
                        let shapes = shapes.iter();
                        shapes.for_each(|shape| walk(shape, clip, address, all));
                    }
                    // Every text on a cover has a few of them.
                    Shape::Text(text) if text.override_text_color == Some(soft::SHADE) => {}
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
                walk(&item.shape, item.clip_rect, &address, &mut all);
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
            self.click_at(pos);
        }
        fn click_at(&mut self, pos: Pos2) {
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
        /// The large button at the end of the bar.
        fn button(&self) -> Pos2 {
            let bar = Rect::from_min_size(pos2(16.0, 120.0), vec2(self.size.x - 32.0, BAR));
            layout::bar(bar).button.center()
        }
        fn press(&mut self) {
            self.show();
            self.click_at(self.button());
        }
        /// What the button does, as told once the pointer rests on it. A click hides that until
        /// the pointer comes back.
        fn button_says(&mut self) -> &'static str {
            for place in [pos2(1.0, 1.0), self.button()] {
                self.frame(vec![Input::PointerMoved(place)]);
                for _ in 0..60 {
                    self.frame(vec![]);
                }
            }
            let all = self.show();
            let told = |name: &&str| all.iter().any(|seen| seen.text == *name);
            let told: Vec<_> = ["Tải lại", "Dừng"].into_iter().filter(told).collect();
            assert_eq!(told.len(), 1, "{told:?}");
            told[0]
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
            loop {
                let all = self.show();
                if has(&all, part) {
                    return;
                }
                let texts = || all.iter().map(|seen| &seen.text).collect::<Vec<_>>();
                assert!(
                    start.elapsed() < PATIENCE,
                    "{part} never appeared, only {:?}",
                    texts()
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
    fn progress_is_told_in_words_even_while_it_waits() {
        let reading = |until| Progress::Reading {
            done: 180,
            total: 400,
            until,
        };
        let later = NOW + 150_100;
        for (progress, text) in [
            (
                Progress::Searching { until: None },
                "Đang tìm đồ trong kho công khai",
            ),
            (
                Progress::Searching { until: Some(later) },
                "Đang tìm đồ trong kho công khai\nTìm tiếp sau 2:31",
            ),
            (reading(None), "Đã đọc 180/400 món"),
            (
                reading(Some(later)),
                "Đã đọc 180/400 món\nĐọc tiếp sau 2:31",
            ),
            (
                Progress::Blocked { until: later },
                "Trang giao dịch tạm chặn\nTự đọc tiếp sau 2:31",
            ),
            (Progress::Pricing, "Đang lấy giá từ poe.ninja"),
        ] {
            assert_eq!(progress_text(&progress, NOW).join("\n"), text);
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
        assert_eq!(bench.button_says(), "Tải lại");
        let mut site = bench.http.site.lock().unwrap(); // so that there is time to stop it
        site.block_at = vec![site.calls.len() + 1];
        drop(site);
        bench.press();
        bench.wait("Trang giao dịch tạm chặn");
        assert_eq!(bench.button_says(), "Dừng");
        bench.press();
        bench.wait("Đã dừng");
        bench.page.left(start + 20 * MINUTE);
        bench.page.opened(&bench.ctx, start + 26 * MINUTE);
        assert_eq!(bench.button_says(), "Dừng");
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
                "Không kết nối được trang giao dịch. Bấm nút tải lại để thử lại",
            ),
        ] {
            let mut bench = Bench::opened(&format!("refused-{status}"), example());
            bench.http.answer_with(vec![reply(status, &[], "<html>")]);
            bench.press();
            bench.wait(text);
            let updated = format!("Cập nhật {} · Thiếu 2 món", local_time(NOW - MINUTE));
            find(&bench.show(), &updated);
            assert_eq!(bench.http.searches(), 1);
        }
    }

    #[test]
    fn the_bar_shows_all_it_has_to_say_at_three_sizes() {
        for size in [vec2(920.0, 600.0), vec2(1040.0, 700.0), vec2(1500.0, 950.0)] {
            let mut bench = Bench::opened(&format!("bar-{}", size.x), example());
            bench.size = size;
            let all = bench.show();
            let (updated, prices) = (local_time(NOW - MINUTE), local_time(NOW - 30 * MINUTE));
            for text in [
                "TenTaiKhoan#1234",
                "Conquerors of Wraeclast",
                "Đổi",
                SEARCH,
                &format!("Cập nhật {updated} · Thiếu 2 món"),
                &format!("Giá poe.ninja lúc {}", &prices[prices.len() - 5..]),
                "Dữ liệu có thể trễ vài phút",
            ] {
                let seen = find(&all, text);
                assert!(!seen.elided, "{text} at {size:?}");
                assert!(seen.clip.expand(1.0).contains_rect(seen.rect), "{text}");
            }
            let bar = Rect::from_min_size(pos2(16.0, 120.0), vec2(size.x - 32.0, BAR));
            let in_bar: Vec<_> = all
                .iter()
                .filter(|seen| bar.intersects(seen.rect))
                .collect();
            assert_eq!(in_bar.len(), 7);
            for (n, one) in in_bar.iter().enumerate() {
                assert!(bar.contains_rect(one.rect), "{} at {size:?}", one.text);
                for other in &in_bar[n + 1..] {
                    let apart = !one.rect.shrink(1.0).intersects(other.rect.shrink(1.0));
                    assert!(apart, "{} and {} at {size:?}", one.text, other.text);
                }
            }
            let hint = find(&all, SEARCH).rect;
            assert!(layout::bar(bar).search.contains_rect(hint));
        }
    }

    #[test]
    fn only_the_circle_of_the_large_button_reacts() {
        let mut bench = Bench::opened("circle", example());
        let running =
            |bench: &Bench| matches!(&bench.page.desk, Some(Ok(desk)) if desk.progress.is_some());
        bench.show();
        bench.click_at(bench.button() - Vec2::splat(BAR / 2.0 - 10.0));
        assert!(!running(&bench), "that was a corner beside it");
        bench.press();
        assert!(running(&bench));
    }

    #[test]
    fn a_long_account_name_is_cut_before_the_button_beside_it() {
        let mut bench = Bench::opened("long-name", example());
        bench.size = vec2(920.0, 600.0);
        let Some(Ok(desk)) = &mut bench.page.desk else {
            panic!("no page")
        };
        let account = "MotTenTaiKhoanDaiHonMucBinhThuong#1234";
        desk.profile.as_mut().unwrap().account = account.into();
        let all = bench.show();
        let (name, change) = (find(&all, account), find(&all, "Đổi"));
        let bar = Rect::from_min_size(pos2(16.0, 120.0), vec2(888.0, BAR));
        assert!(name.elided && name.rect.right() < change.rect.left());
        assert!(change.rect.right() <= layout::bar(bar).account.right());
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
        let lately = "Dữ liệu có thể trễ vài phút".to_owned();
        let updated = format!("Cập nhật {day} {hour}");
        assert_eq!(
            at(NOW),
            [
                updated.clone(),
                format!("Giá poe.ninja lúc {hour}"),
                lately.clone()
            ]
        );
        let old = NOW - 3 * 24 * 60 * MINUTE;
        assert_eq!(at(old)[1], format!("Giá poe.ninja lúc {}", local_time(old)));
        assert_eq!(at(0), [updated, lately], "there was no price at all");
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
        find(&bench.show(), "Ten#1234");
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
        bench.wait("Không lấy được danh sách");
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
        bench.press();
        bench.wait("Trang giao dịch tạm chặn");
        bench.click("Đổi");
        bench.wait("Conquerors of Wraeclast"); // the list arrives although the old refresh waits ten minutes
        bench.click("Hủy");
        assert!(has(&bench.show(), "Trang giao dịch tạm chặn"));
        store.set_setting("trade_blocked_until", "0").unwrap();
        bench.click("Đổi");
        bench.wait("Lưu và tải kho");
        bench.click("TenTaiKhoan#1234");
        bench.retype("Khac#1");
        bench.wait("Conquerors of Wraeclast");
        bench.click("Lưu và tải kho"); // the warning was accepted before and is not asked again
        bench.wait("Cập nhật ");
        find(&bench.show(), "Khac#1");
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

    #[test]
    fn the_left_boxes_show_the_example_at_three_sizes() {
        for size in [vec2(920.0, 600.0), vec2(1040.0, 700.0), vec2(1500.0, 950.0)] {
            let mut bench = Bench::opened(&format!("left-{}", size.x), example());
            bench.size = size;
            let all = bench.show();
            let before = format!(
                "Lần trước 100.39 Divine Orb · {}",
                local_time(NOW - 400 * MINUTE)
            );
            for text in [
                "Tổng giá trị",
                "128.28 Divine Orb",
                "+27.89 (+27.8%)",
                &before,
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
            assert!(!has(&all, "chưa có giá"), "the list says N/A instead");
        }
    }

    #[test]
    fn the_unit_changes_every_total_at_its_own_rate_and_is_remembered() {
        let mut bench = Bench::opened("unit", example());
        bench.click("Chaos Orb");
        let before = format!(
            "Lần trước 2,600 Chaos Orb · {}",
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

    const DIVINE: &str = "<https://assets.poe.ninja/Divine Orb.webp>";
    const CHAOS: &str = "<https://assets.poe.ninja/Chaos Orb.webp>";

    /// The example after the pictures of both orbs have been fetched.
    fn with_orbs(name: &str) -> Bench {
        let mut bench = Bench::new(name, example());
        let store = Store::open(&bench.file).unwrap();
        for orb in &prices().entries[..2] {
            store.save_icon(&orb.icon_url, &webp()).unwrap();
        }
        bench.page.opened(&bench.ctx, NOW);
        bench
    }

    /// The picture that follows a text on the same line.
    fn after<'a>(all: &'a [Seen], text: &str, picture: &str) -> &'a Seen {
        let follows = |text: &Rect, picture: &Rect| {
            (0.0..12.0).contains(&(picture.left() - text.right()))
                && (picture.center().y - text.center().y).abs() < 4.0
        };
        let texts: Vec<_> = all.iter().filter(|seen| seen.text == text).collect();
        all.iter()
            .filter(|seen| seen.text == picture)
            .find(|seen| texts.iter().any(|text| follows(&text.rect, &seen.rect)))
            .unwrap_or_else(|| panic!("no {picture} after {text}"))
    }

    #[test]
    fn both_orbs_are_pictures_everywhere_but_in_the_names_of_items() {
        for size in [vec2(920.0, 600.0), vec2(1040.0, 700.0), vec2(1500.0, 950.0)] {
            let mut bench = with_orbs(&format!("orbs-{}", size.x));
            bench.size = size;
            let all = bench.show();
            let time = local_time(NOW - 400 * MINUTE);
            for (text, picture) in [
                ("128.28", DIVINE),
                ("Lần trước 100.39", DIVINE),
                ("Dump 1 0.386", DIVINE),
                ("= 24.6", CHAOS),
                ("Đơn giá", DIVINE),
                ("Tổng giá", DIVINE),
            ] {
                after(&all, text, picture);
            }
            assert!(!find(&all, &format!("· {time}")).elided);
            let mut whole = all.clone();
            whole.extend(bottom(&mut bench));
            for (text, picture) in [
                ("= 0.0407", DIVINE),
                ("Tổng 17.54", DIVINE),
                ("Quy đổi", DIVINE),
                ("12", DIVINE),
                ("10", CHAOS),
            ] {
                after(&whole, text, picture);
            }
            find(&whole, "· 4 Món");
            find(&whole, "40 Exalted Orb");
            let names = whole.iter().map(|seen| seen.text.as_str());
            let named = |text: &&str| {
                let orbs = ["Divine Orb", "Chaos Orb"];
                orbs.iter().any(|orb| text.contains(orb)) && !orbs.contains(text)
            };
            let left: Vec<_> = names
                .filter(|text| !text.starts_with('<'))
                .filter(named)
                .collect();
            assert!(left.is_empty(), "{left:?}");
        }
    }

    #[test]
    fn a_sorted_column_has_room_for_its_title_its_unit_and_its_arrow() {
        let mut bench = with_orbs("orbs-sorted");
        bench.size = vec2(920.0, 600.0);
        for title in ["Đơn giá", "Tổng giá"] {
            bench.click(title);
            let all = bench.show();
            let arrow = find(&all, "▼").rect;
            let place = after(&all, title, DIVINE).rect;
            assert!(!find(&all, title).elided, "{title}");
            assert!((0.0..12.0).contains(&(arrow.left() - place.right())));
        }
    }

    #[test]
    fn a_click_on_the_other_orb_changes_the_unit() {
        let mut bench = with_orbs("orb-buttons");
        let all = bench.show();
        let title = find(&all, "Tỷ giá").rect;
        let button = |seen: &&Seen| {
            seen.text == CHAOS && (seen.rect.center().y - title.center().y).abs() < 6.0
        };
        let button = all.iter().find(button).unwrap().rect.center();
        let named = |all: &[Seen]| all.iter().filter(|seen| seen.text == "Chaos Orb").count();
        bench.frame(vec![Input::PointerMoved(button)]);
        for _ in 0..60 {
            bench.frame(vec![]);
        }
        assert_eq!(named(&bench.show()), named(&all) + 1, "beside the pointer");
        bench.click_at(button);
        let all = bench.show();
        after(&all, "3,155.64", CHAOS);
        after(&all, "Dump 1 10", CHAOS);
        after(&bottom(&mut bench), "12", DIVINE);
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
                Shape::Circle(dot) if dot.fill == GOLD => Some(dot.center),
                _ => None,
            })
            .collect();
        assert_eq!(points.len(), 2);
        for (point, minutes, total) in [(points[0], 400, "100.39"), (points[1], 1, "128.28")] {
            bench.frame(vec![Input::PointerMoved(point)]);
            let all = bench.show();
            find(&all, &local_time(NOW - minutes * MINUTE));
            let total = format!("{total} Divine Orb");
            assert!(all.iter().any(|seen| seen.text == total && !seen.elided));
        }
    }

    #[test]
    fn without_a_price_every_amount_is_not_available() {
        let unpriced = Snapshot {
            finished_at: NOW,
            list: vec![line("Currency", "Divine Orb", "", Rarity::Other, 3, None)],
            ..Default::default()
        };
        let all = Bench::opened("unpriced", Some(vec![unpriced])).show();
        for text in [
            "3",
            "N/A",
            "1 Divine Orb = N/A Chaos Orb",
            "1 Chaos Orb = N/A Divine Orb",
        ] {
            find(&all, text);
        }
    }

    #[test]
    fn a_very_large_total_is_written_smaller_instead_of_cut_off() {
        let mirrors = line("Currency", "Mirror", "", Rarity::Other, 5_000, Some(246.9));
        let rich = Snapshot {
            finished_at: NOW - MINUTE,
            chaos_per_divine: 24.6,
            list: vec![mirrors],
            ..Default::default()
        };
        let mut bench = Bench::opened("rich", Some(vec![rich]));
        bench.size = vec2(920.0, 600.0);
        bench.click("Chaos Orb");
        let all = bench.show();
        let total = find(&all, "30,368,700 Chaos Orb");
        assert!(!total.elided && total.rect.right() <= 16.0 + 300.0 - INSIDE.x);
    }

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
                "6 Món",
                "Tổng giá ▼",
                "▼ Quad 1",
                "72.4",
                "Kalandra's Touch Ring",
                "N/A",
                "3 Món",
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
                "Tổng 17.54 Divine Orb · 4 Món",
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
            "Tổng 431.48 Chaos Orb · 4 Món",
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
        find(&all, "6 Món"); // the vanished stash is not counted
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
        bench.click(SEARCH);
        bench.retype("exalted");
        let all = bench.show();
        for text in [
            "1 Món khớp · 3 Divine Orb",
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
        let above =
            |all: &[Seen], a: &str, b: &str| find(all, a).rect.top() < find(all, b).rect.top();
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
            !has(&all, "Orb 0")
                || find(&all, "Orb 0").rect.top() < find(&first, "Orb 0").rect.top()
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

    #[test]
    fn a_search_also_adds_up_what_is_on_sale() {
        let mut bench = Bench::opened("search-sale", example());
        bench.click(SEARCH);
        bench.retype("ring");
        find(&bottom(&mut bench), "Tổng 5 Divine Orb · 1 Món khớp");
    }

    #[test]
    fn an_asking_price_nobody_can_convert_is_not_available_and_counts_as_nothing() {
        let mut saved = example().unwrap();
        saved[1].sale[0].ask = Some(Ask {
            amount: 3.0,
            currency: "mirror-shard".into(),
        });
        saved[1].sale[0].unit = None;
        let mut bench = Bench::opened("unknown", Some(saved));
        let all = bottom(&mut bench);
        find(&all, "3 mirror-shard");
        find(&all, "N/A");
        find(&all, "Tổng 5.54 Divine Orb · 4 Món");
    }

    #[test]
    fn another_account_brings_only_its_own_items() {
        let mut bench = Bench::new("replace", None);
        let mut store = Store::open(&bench.file).unwrap();
        for (account, name) in [("Mot#1", "Divine Orb"), ("Hai#2", "Chaos Orb")] {
            let profile = store.profile(account, "Conquerors of Wraeclast").unwrap();
            let one = Snapshot {
                finished_at: NOW - MINUTE,
                chaos_per_divine: 24.6,
                list: vec![line(account, name, "", Rarity::Other, 7, Some(1.0))],
                ..Default::default()
            };
            store.save_snapshot(profile.id, "trade", &one).unwrap();
            store
                .set_setting("profile", &profile.id.to_string())
                .unwrap();
        }
        bench.page.opened(&bench.ctx, NOW);
        let all = bench.show();
        assert!(has(&all, "▼ Hai#2") && !has(&all, "Mot#1"));
        bench.http.site.lock().unwrap().items.clear();
        bench.click("Đổi");
        bench.click("Hai#2");
        bench.retype("Mot#1");
        bench.click("Tôi đã hiểu");
        bench.click("Lưu và tải kho");
        let all = bench.show();
        assert!(has(&all, "▼ Mot#1") && !has(&all, "Hai#2"));
    }

    #[test]
    fn a_long_name_is_cut_and_shown_whole_under_the_pointer() {
        let name = "A Name Far Too Long For The Narrowest Window There Is";
        let mut saved = example().unwrap();
        saved[1].list[3].name = name.into();
        saved[1].list[3].stash = format!("{name} Once More");
        for whole in [format!("{name} Ring"), format!("▼ {name} Once More")] {
            let mut bench = Bench::opened("long", Some(saved.clone()));
            bench.size = vec2(920.0, 600.0);
            let all = bench.show();
            let cut = find(&all, &whole);
            assert!(cut.elided, "{whole}");
            let pointer = cut.rect.center();
            bench.frame(vec![Input::PointerMoved(pointer)]);
            for _ in 0..60 {
                bench.frame(vec![]);
            }
            let all = bench.show();
            let shown = all.iter().filter(|seen| seen.text == whole);
            assert!(shown.clone().any(|seen| !seen.elided), "{whole}");
        }
    }

    #[test]
    fn a_long_history_is_a_line_without_dots() {
        let one = |minutes: i64| Snapshot {
            finished_at: NOW - minutes * MINUTE,
            chaos_per_divine: 24.6,
            ..Default::default()
        };
        for (refreshes, dots) in [(60, 60), (61, 0)] {
            let saved = (1..=refreshes).rev().map(one).collect();
            let mut bench = Bench::opened(&format!("dots-{refreshes}"), Some(saved));
            bench.show();
            let screen = Rect::from_min_size(pos2(0.0, 0.0), bench.size);
            let input = RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut output = bench.ctx.run_ui(input, |ui| bench.page.draw(ui, NOW));
            output.textures_delta.clear();
            let circles = output.shapes.iter().map(|item| &item.shape);
            let circles =
                circles.filter(|shape| matches!(shape, Shape::Circle(dot) if dot.fill == GOLD));
            assert_eq!(circles.count(), dots, "{refreshes} refreshes");
        }
    }
}
