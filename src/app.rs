use crate::appearance::{self, Artwork, BACKGROUND, GOLD, MUTED};
use crate::combo::{Button, Combo, Game, MAX_DELAY_MS, MAX_STEPS, SLOTS, Status, Step};
use crate::settings::Settings;
use crate::txt::Txt;
use crate::windows_input::{
    Capture, Controls, EDITOR_TITLE, InputWorker, Shared, TestScope, focused_own_window,
    hide_window, is_game_executable, key_for_egui, key_for_text, own_window,
};
use crate::xeng::{view::XengPage, worker::now_ms};
use eframe::egui::{self, Align, Button as WidgetButton, Layout, RichText, TextEdit, vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const LEFT_WIDTH: f32 = 250.0;

/// The two modules. The app always starts with the combos.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Combo,
    Xeng,
}

struct StepEdit {
    button: Option<Button>,
    delay: String,
}

impl StepEdit {
    fn empty() -> Self {
        Self {
            button: None,
            delay: "0".into(),
        }
    }
}

/// One of the two combo cards as the player is editing it.
struct Draft {
    trigger: Option<Button>,
    steps: Vec<StepEdit>,
}

impl Draft {
    fn empty() -> Self {
        Self {
            trigger: None,
            steps: vec![StepEdit::empty()],
        }
    }

    fn from_saved(combo: Option<&Combo>) -> Self {
        let Some(combo) = combo else {
            return Self::empty();
        };
        Self {
            trigger: Some(combo.trigger),
            steps: combo
                .steps
                .iter()
                .map(|step| StepEdit {
                    button: Some(step.button),
                    delay: (f64::from(step.delay_ms) / 1000.0).to_string(),
                })
                .collect(),
        }
    }

    /// A card with no start button and no recorded action is simply unused.
    fn is_blank(&self) -> bool {
        self.trigger.is_none() && self.steps.iter().all(|step| step.button.is_none())
    }

    /// `Ok(None)` for an unused card.
    fn as_combo(&self, slot: usize, game: Game) -> Result<Option<Combo>, &'static str> {
        if self.is_blank() {
            return Ok(None);
        }
        let trigger = self.trigger.ok_or("Record a start button")?;
        if self.steps.is_empty() {
            return Err("Add at least one step");
        }
        let mut steps = Vec::new();
        for step in &self.steps {
            let button = step.button.ok_or("Record an action for each step")?;
            let seconds = step
                .delay
                .trim()
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|seconds| (0.0..=f64::from(MAX_DELAY_MS) / 1000.0).contains(seconds))
                .ok_or("Waits must be 0 to 0.5 s")?;
            steps.push(Step {
                button,
                delay_ms: (seconds * 1000.0).round() as u32,
            });
        }
        Ok(Some(Combo {
            name: format!("Combo {}", slot + 1),
            game,
            slot: Some(slot),
            trigger,
            steps,
        }))
    }
}

pub struct App {
    settings: Settings,
    game: Game,
    drafts: [Draft; SLOTS],
    shared: Shared,
    worker: Option<InputWorker>,
    artwork: Option<Artwork>,
    message: String,
    txt: Option<Txt>,
    icon_source: Option<PathBuf>,
    caption_styled: bool,
    /// False in tests, so they never touch the player's settings file.
    store: bool,
    page: Page,
    xeng: XengPage,
    minimized: bool,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        Artwork::configure(ctx);
        let (settings, mut message) = match Settings::load() {
            Ok(settings) => (settings, String::new()),
            Err(error) => (
                Settings::default(),
                format!("Could not load settings: {error}"),
            ),
        };
        let game = settings.active_game;
        let drafts = drafts_for(&settings, game);
        let shared = Arc::new(Mutex::new(Controls::new(settings.clone())));
        let worker = match InputWorker::start(shared.clone(), ctx.clone()) {
            Ok(worker) => Some(worker),
            Err(error) => {
                message = format!("Windows input is unavailable: {error}");
                None
            }
        };
        Self {
            settings,
            game,
            drafts,
            shared,
            worker,
            artwork: None,
            message,
            txt: None,
            icon_source: None,
            caption_styled: false,
            store: true,
            page: Page::Combo,
            xeng: XengPage::on_this_computer(),
            minimized: false,
        }
    }

    fn persist(&mut self, settings: Settings) -> bool {
        if !settings.validate() {
            self.message = "Use a different start button for each combo and for Arm/pause.".into();
            return false;
        }
        if self.store
            && let Err(error) = settings.save()
        {
            self.message = format!("Could not write settings: {error}");
            return false;
        }
        self.settings = settings;
        let mut control = self.shared.lock().expect("controls");
        control.settings = self.settings.clone();
        control.session.pause(Status::Paused);
        true
    }

    /// The cards as saved combos, or the first problem that stops them from running.
    fn combos(&self) -> Result<[Option<Combo>; SLOTS], String> {
        let mut combos: [Option<Combo>; SLOTS] = Default::default();
        for (slot, draft) in self.drafts.iter().enumerate() {
            combos[slot] = draft
                .as_combo(slot, self.game)
                .map_err(|problem| format!("Combo {}: {problem}", slot + 1))?;
        }
        let triggers: Vec<Button> = combos.iter().flatten().map(|combo| combo.trigger).collect();
        if triggers.contains(&self.settings.toggle) {
            return Err("A start button is the same as Arm/pause".into());
        }
        if triggers.len() == SLOTS && triggers[0] == triggers[1] {
            return Err("Combo 1 and Combo 2 need different start buttons".into());
        }
        Ok(combos)
    }

    fn saved(&self) -> bool {
        self.combos().is_ok_and(|combos| {
            let saved = self.settings.slots(self.game).map(|slot| slot.cloned());
            serde_json::to_string(&combos).ok() == serde_json::to_string(&saved).ok()
        })
    }

    /// Keeps the settings file in step with the cards whenever both are runnable.
    fn autosave(&mut self) {
        if self.saved() {
            return;
        }
        if let Ok(combos) = self.combos() {
            let mut settings = self.settings.clone();
            settings.active_game = self.game;
            settings.setup_complete = true;
            settings.set_slots(self.game, combos);
            if self.persist(settings) {
                self.message = "Saved.".into();
            }
        }
    }

    fn begin_capture(&mut self, capture: Capture) {
        if self.worker.is_none() {
            self.message =
                "Windows input is unavailable. Close and reopen the app to retry.".into();
            return;
        }
        let Some(editor) = focused_own_window(EDITOR_TITLE) else {
            return;
        };
        let mut control = self.shared.lock().expect("controls");
        control.session.pause(Status::Paused);
        control.capture = Some((capture, editor));
        self.message.clear();
    }

    fn apply_capture(&mut self, capture: Capture, button: Button) {
        match capture {
            Capture::Trigger(slot) => {
                if let Some(draft) = self.drafts.get_mut(slot) {
                    draft.trigger = Some(button);
                }
            }
            Capture::Step(slot, index) => {
                if let Some(step) = self
                    .drafts
                    .get_mut(slot)
                    .and_then(|draft| draft.steps.get_mut(index))
                {
                    step.button = Some(button);
                }
            }
            Capture::Toggle => {
                let mut settings = self.settings.clone();
                settings.toggle = button;
                if self.persist(settings) {
                    self.message = format!("Arm/pause button set to {}.", button.label());
                }
            }
        }
    }

    fn capture_dialog(&mut self, ctx: &egui::Context) {
        let Some((target, _)) = self.shared.lock().expect("controls").capture else {
            return;
        };
        let title = match target {
            Capture::Trigger(slot) => format!("Start button for Combo {}", slot + 1),
            Capture::Toggle => "Record arm/pause button".into(),
            Capture::Step(slot, index) => format!("Combo {}, step {}", slot + 1, index + 1),
        };
        let dialog = egui::Modal::new(egui::Id::unique("input-capture"))
            .frame(appearance::panel().inner_margin(22))
            .show(ctx, |ui| {
                ui.set_width(350.0);
                ui.label(
                    RichText::new(title)
                        .font(appearance::heading(25.0))
                        .color(GOLD),
                );
                ui.add_space(5.0);
                ui.label("Press a key, a side button, or scroll.");
                ui.label(RichText::new("For a primary mouse button, choose below.").color(MUTED));
                ui.add_space(8.0);
                let mut button = None;
                ui.horizontal(|ui| {
                    for mouse in [Button::Mouse(1), Button::Mouse(2), Button::Mouse(3)] {
                        // Arm/pause is held back from the game; on left click that would stop
                        // ordinary clicks in the game and TXT.
                        if target == Capture::Toggle && mouse == Button::Mouse(1) {
                            continue;
                        }
                        if ui.button(mouse.label()).clicked() {
                            button = Some(mouse);
                        }
                    }
                });
                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if target == Capture::Toggle && ui.button("Use `").clicked() {
                        button = Some(Button::BACKTICK);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                    });
                });
                // Keys the Windows hook did not see, such as letters an input method
                // like UniKey hands straight to this window.
                let typed = ui.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            ..
                        } => key_for_egui(*key),
                        egui::Event::Text(text) => key_for_text(text),
                        _ => None,
                    })
                });
                button.or(typed.filter(|typed| typed.bindable()))
            });
        if dialog.inner.is_some() || dialog.should_close() {
            let pending = self.shared.lock().expect("controls").capture.take();
            if let (Some((pending, _)), Some(button)) = (pending, dialog.inner) {
                self.apply_capture(pending, button);
            }
        }
    }

    fn switch_game(&mut self, game: Game) {
        if game == self.game {
            return;
        }
        self.close_test();
        self.game = game;
        self.drafts = drafts_for(&self.settings, game);
        let mut settings = self.settings.clone();
        settings.active_game = game;
        self.persist(settings);
        self.shared.lock().expect("controls").game = game;
    }

    fn select_executable(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Select the running Path of Exile executable")
            .add_filter("Windows application", &["exe"])
            .pick_file()
        else {
            return;
        };
        if !is_game_executable(&path) {
            self.message = "Choose the Path of Exile game executable.".into();
            return;
        }
        let mut settings = self.settings.clone();
        settings.set_game_path(self.game, path);
        if self.persist(settings) {
            self.message = "Game selected. Focus its window before arming.".into();
        }
    }

    fn open_test(&mut self) {
        let drafts = match self.combos() {
            Ok(combos) if combos.iter().any(Option::is_some) => combos,
            Ok(_) => {
                self.message = "Record a start button and an action first.".into();
                return;
            }
            Err(problem) => {
                self.message = problem;
                return;
            }
        };
        self.txt.get_or_insert_with(Txt::default);
        let mut control = self.shared.lock().expect("controls");
        control.session.pause(Status::Paused);
        control.test = Some(TestScope {
            window: None,
            drafts: Some(drafts),
        });
    }

    /// Keeps an open TXT test on the combos shown in the cards, so a start button
    /// recorded after opening TXT works there too.
    fn sync_test(&mut self) {
        if self.txt.is_none() {
            return;
        }
        let Ok(combos) = self.combos() else {
            return;
        };
        if let Some(test) = self.shared.lock().expect("controls").test.as_mut() {
            test.drafts = Some(combos);
        }
    }

    fn close_test(&mut self) {
        if self.txt.take().is_some() {
            let mut control = self.shared.lock().expect("controls");
            if control.session.armed() {
                control.session.pause(Status::Paused);
            }
            control.test = None;
        }
    }

    /// Left column: which game, its executable, and the pre-play check.
    fn side(&mut self, ui: &mut egui::Ui, height: f32) {
        appearance::settings_panel().show(ui, |ui| {
            let width = LEFT_WIDTH - 30.0;
            ui.set_width(width);
            ui.set_min_height(height - 28.0);
            ui.label(RichText::new("Game").color(MUTED));
            for game in [Game::Poe2, Game::Poe1] {
                if ui
                    .add_sized(
                        [width, 30.0],
                        WidgetButton::selectable(self.game == game, game.label()),
                    )
                    .clicked()
                {
                    self.switch_game(game);
                }
            }
            ui.add_space(4.0);
            if ui
                .add_sized([width, 30.0], WidgetButton::new("Select game executable"))
                .clicked()
            {
                self.select_executable();
            }
            let client = self.settings.game_path(self.game);
            let name = client
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "No game selected".into());
            let response =
                ui.add(egui::Label::new(RichText::new(name).color(MUTED).size(12.0)).truncate());
            if let Some(path) = client {
                response.on_hover_text(path.display().to_string());
            }
            ui.add_space(6.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("before-you-play")
                .show(ui, |ui| self.before_you_play(ui));
        });
    }

    /// A checklist so the player knows the combos will run as expected.
    fn before_you_play(&self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Before you play")
                .font(appearance::heading(20.0))
                .color(GOLD),
        );
        ui.add_space(2.0);
        let mut checks = vec![match self.settings.game_path(self.game) {
            Some(_) => (Some(true), "Game file selected".to_owned()),
            None => (Some(false), "Select the game executable".to_owned()),
        }];
        for (slot, draft) in self.drafts.iter().enumerate() {
            let line = match draft.as_combo(slot, self.game) {
                Ok(None) => (None, format!("Combo {}: not used", slot + 1)),
                Ok(Some(combo)) => (
                    Some(true),
                    format!(
                        "Combo {}: {} → {}",
                        slot + 1,
                        combo.trigger.label(),
                        combo
                            .steps
                            .iter()
                            .map(|step| step.button.label())
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                ),
                Err(problem) => (Some(false), format!("Combo {}: {problem}", slot + 1)),
            };
            checks.push(line);
        }
        match self.combos() {
            Ok(_) if self.saved() => checks.push((Some(true), "Saved".into())),
            Ok(_) => checks.push((Some(false), "Saving…".into())),
            Err(problem) if problem.starts_with("Combo ") => {
                checks.push((Some(false), "Not saved until fixed".into()));
            }
            Err(problem) => {
                checks.push((Some(false), problem));
                checks.push((Some(false), "Not saved until fixed".into()));
            }
        }
        for (state, text) in checks {
            ui.horizontal_top(|ui| {
                let (mark, color) = match state {
                    Some(true) => ("●", appearance::GREEN),
                    Some(false) => ("●", appearance::RED),
                    None => ("○", MUTED),
                };
                ui.label(RichText::new(mark).color(color));
                ui.add(egui::Label::new(text).wrap());
            });
        }
        ui.add_space(6.0);
        let starts: Vec<String> = self
            .drafts
            .iter()
            .filter_map(|draft| draft.trigger.map(Button::label))
            .collect();
        ui.label(
            RichText::new(format!(
                "In the game: press {}, then {}.",
                self.settings.toggle.label(),
                if starts.is_empty() {
                    "a start button".into()
                } else {
                    starts.join(" or ")
                }
            ))
            .color(MUTED),
        );
    }

    /// One combo card: its start button and its steps.
    fn card(&mut self, ui: &mut egui::Ui, slot: usize, width: f32, height: f32) {
        let mut record = None;
        let mut movement = None;
        let mut remove = None;
        let mut start = false;
        let mut clear = false;
        let mut add = false;
        let draft = &mut self.drafts[slot];
        let total = draft.steps.len();
        appearance::settings_panel().show(ui, |ui| {
            let inner = width - 30.0;
            ui.set_width(inner);
            ui.set_min_height(height - 28.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Combo {}", slot + 1))
                        .font(appearance::heading(22.0))
                        .color(GOLD),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    clear = ui
                        .add_enabled(!draft.is_blank(), WidgetButton::new("Clear"))
                        .on_hover_text("Empty this combo")
                        .clicked();
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Start with").color(MUTED));
                let label = draft
                    .trigger
                    .map(Button::label)
                    .unwrap_or_else(|| "Record a button".into());
                start = ui
                    .add_sized([(inner - 80.0).min(150.0), 30.0], WidgetButton::new(label))
                    .on_hover_text(
                        "Keeps its own action in the game, then the app runs the steps below",
                    )
                    .clicked();
            });
            ui.add_space(4.0);
            // Number, action, wait and three small controls share the card width.
            let wait_width = 52.0;
            let gaps = 5.0 * ui.spacing().item_spacing.x;
            let action_width =
                (inner - 18.0 - wait_width - 3.0 * 26.0 - gaps - 4.0).clamp(80.0, 180.0);
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.add_sized(
                    [action_width, 18.0],
                    egui::Label::new(RichText::new("Action").color(MUTED)),
                );
                ui.add_sized(
                    [wait_width, 18.0],
                    egui::Label::new(RichText::new("Wait s").color(MUTED)),
                )
                .on_hover_text("Wait before the step, from 0 to 0.5 seconds");
            });
            egui::ScrollArea::vertical()
                .id_salt(("steps", slot))
                .max_height((height - 190.0).max(60.0))
                .show(ui, |ui| {
                    for (index, step) in draft.steps.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [18.0, 28.0],
                                    egui::Label::new(
                                        RichText::new(format!("{}.", index + 1)).color(MUTED),
                                    ),
                                );
                                let description = step
                                    .button
                                    .map(Button::label)
                                    .unwrap_or_else(|| "Record".into());
                                if ui
                                    .add_sized([action_width, 28.0], WidgetButton::new(description))
                                    .on_hover_text("Record the action")
                                    .clicked()
                                {
                                    record = Some(index);
                                }
                                ui.add_sized(
                                    [wait_width, 28.0],
                                    TextEdit::singleline(&mut step.delay).char_limit(6),
                                )
                                .on_hover_text("Wait before this step (0 to 0.5 seconds)");
                                let small = vec2(26.0, 28.0);
                                ui.spacing_mut().button_padding = vec2(4.0, 4.0);
                                if ui
                                    .add_enabled(index > 0, WidgetButton::new("▲").min_size(small))
                                    .on_hover_text("Move up")
                                    .clicked()
                                {
                                    movement = Some((index, index - 1));
                                }
                                if ui
                                    .add_enabled(
                                        index + 1 < total,
                                        WidgetButton::new("▼").min_size(small),
                                    )
                                    .on_hover_text("Move down")
                                    .clicked()
                                {
                                    movement = Some((index, index + 1));
                                }
                                if ui
                                    .add(WidgetButton::new("×").min_size(small))
                                    .on_hover_text("Remove step")
                                    .clicked()
                                {
                                    remove = Some(index);
                                }
                            });
                        });
                    }
                    add = ui
                        .add_enabled(total < MAX_STEPS, WidgetButton::new("+ Add step"))
                        .clicked();
                });
        });
        let draft = &mut self.drafts[slot];
        if let Some((from, to)) = movement {
            draft.steps.swap(from, to);
        }
        if let Some(index) = remove {
            draft.steps.remove(index);
        }
        if add {
            draft.steps.push(StepEdit {
                button: None,
                delay: (f64::from(MAX_DELAY_MS) / 1000.0).to_string(),
            });
        }
        if clear {
            *draft = Draft::empty();
        }
        if start {
            self.begin_capture(Capture::Trigger(slot));
        }
        if let Some(index) = record {
            self.begin_capture(Capture::Step(slot, index));
        }
    }

    /// Arm state, the latest run of each combo and the arm/pause button, always in view.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let (status, progress, armed) = {
            let control = self.shared.lock().expect("controls");
            (
                control.session.status,
                control.session.progress.clone(),
                control.session.armed(),
            )
        };
        let ready = self
            .combos()
            .map(|combos| combos.map(|combo| combo.is_some()));
        appearance::settings_panel()
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(status.label())
                            .color(appearance::status_color(status))
                            .strong(),
                    );
                    for (slot, run) in progress.iter().enumerate() {
                        ui.separator();
                        // Green: pressing its start button runs it now. Red: it will not.
                        let (works, why) = match &ready {
                            Ok(ready) if !ready[slot] => (false, "Not set up"),
                            Err(_) => (false, "Needs fixing, see Before you play"),
                            Ok(_) if !armed => (false, "Paused: press Arm/pause in the game"),
                            Ok(_) => (true, "Works now"),
                        };
                        ui.label(RichText::new("●").color(if works {
                            appearance::GREEN
                        } else {
                            appearance::RED
                        }))
                        .on_hover_text(why);
                        ui.label(RichText::new(format!("Combo {}", slot + 1)).color(MUTED));
                        match run.as_ref().filter(|run| run.game == self.game) {
                            Some(run) => {
                                ui.add(appearance::progress_bar(run));
                            }
                            None => {
                                ui.label(RichText::new("not run yet").color(MUTED));
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized(
                                [70.0, 28.0],
                                WidgetButton::new(self.settings.toggle.label()),
                            )
                            .on_hover_text(
                                "Turns every combo on or off inside the game. Click to change.",
                            )
                            .clicked()
                        {
                            self.begin_capture(Capture::Toggle);
                        }
                        ui.label(RichText::new("Arm/pause").color(MUTED));
                    });
                });
            });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let capturing = self.shared.lock().expect("controls").capture.is_some();
        ui.horizontal(|ui| {
            let hint = if capturing {
                "Recording an input. Esc cancels."
            } else if self.message.is_empty() {
                "Changes save automatically. Enter pauses for chat."
            } else {
                &self.message
            };
            ui.label(RichText::new(hint).color(appearance::TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(self.worker.is_some(), appearance::primary("Test with TXT"))
                    .on_hover_text("Try both combos in a text window before the game")
                    .clicked()
                {
                    self.open_test();
                }
            });
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if !self.caption_styled
            && let Some(window) = focused_own_window(EDITOR_TITLE)
        {
            crate::icon::style_caption(window.handle);
            self.caption_styled = true;
        }
        let minimized = ctx.input(|input| input.viewport().minimized) == Some(true);
        self.window_changed(ctx, minimized, now_ms());
        let tray_ready = self.shared.lock().expect("controls").tray_ready;
        if tray_ready
            && minimized
            && let Some(window) = own_window(EDITOR_TITLE)
        {
            hide_window(window);
        }
        let captured = self.shared.lock().expect("controls").picked.take();
        if let Some((where_to, button)) = captured {
            self.apply_capture(where_to, button);
        }
        let source = self.settings.game_path(self.game);
        if self.icon_source.as_deref() != source {
            let icon = source
                .and_then(crate::icon::from_executable)
                .unwrap_or_else(crate::icon::fallback);
            self.icon_source = source.map(ToOwned::to_owned);
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(icon))));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BACKGROUND))
            .show(ui, |ui| {
                let artwork = self.artwork.get_or_insert_with(|| Artwork::load(ui.ctx()));
                artwork.backdrop(ui);
                let tagline = match self.page {
                    Page::Combo => "One button, a whole combo",
                    Page::Xeng => "Làm giàu không khó, khó quá thì mình nạp",
                };
                let banner = artwork.banner(ui, tagline);
                self.module_buttons(ui, banner);
                egui::Frame::new()
                    .inner_margin(16)
                    .show(ui, |ui| match self.page {
                        Page::Combo => self.combo_page(ui),
                        Page::Xeng => self.xeng.draw(ui, now_ms()),
                    });
            });
        self.capture_dialog(ui.ctx());
        self.autosave();
        self.sync_test();

        let open = self
            .txt
            .as_mut()
            .is_some_and(|txt| txt.show(ui.ctx(), &self.shared, &self.settings.toggle.label()));
        if !open {
            self.close_test();
        }
    }

    fn combo_page(&mut self, ui: &mut egui::Ui) {
        self.status_bar(ui);
        ui.add_space(8.0);
        let height = (ui.available_height() - 40.0).max(300.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(LEFT_WIDTH, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(LEFT_WIDTH);
                    self.side(ui, height);
                },
            );
            let card_width = ((ui.available_width() - 16.0) / 2.0).max(280.0);
            for slot in 0..SLOTS {
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(
                    vec2(card_width, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(card_width);
                        self.card(ui, slot, card_width, height);
                    },
                );
            }
        });
        ui.add_space(8.0);
        self.footer(ui);
    }

    /// The way from one module to the other. The dot is green while the combos are armed.
    fn module_buttons(&mut self, ui: &mut egui::Ui, banner: egui::Rect) {
        let armed = self.shared.lock().expect("controls").session.armed();
        let font = egui::TextStyle::Button.resolve(ui.style());
        let mut combo = egui::text::LayoutJob::default();
        for (text, color) in [
            (
                "● ",
                if armed {
                    appearance::GREEN
                } else {
                    appearance::RED
                },
            ),
            ("Combo", appearance::TEXT),
        ] {
            combo.append(text, 0.0, egui::TextFormat::simple(font.clone(), color));
        }
        // A separate area over the banner. Placed in `ui` itself, the buttons would pull the
        // page below them up.
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(banner.shrink(16.0))
                .layout(Layout::right_to_left(Align::Min)),
        );
        for (page, label) in [
            (Page::Xeng, "XèngPOE".into()),
            (Page::Combo, egui::WidgetText::from(combo)),
        ] {
            let button = WidgetButton::new(label).selected(self.page == page);
            if ui.add(button.min_size(vec2(96.0, 30.0))).clicked() {
                self.go_to(ui.ctx(), page, now_ms());
            }
        }
    }

    fn go_to(&mut self, ctx: &egui::Context, page: Page, now: i64) {
        if page == self.page {
            return;
        }
        self.page = page;
        match page {
            Page::Combo => self.xeng.left(now),
            Page::Xeng => self.xeng.opened(ctx, now),
        }
    }

    /// Minimizing counts as leaving the XèngPOE page, and showing the window as coming back.
    fn window_changed(&mut self, ctx: &egui::Context, minimized: bool, now: i64) {
        if minimized == self.minimized {
            return;
        }
        self.minimized = minimized;
        if self.page == Page::Xeng {
            if minimized {
                self.xeng.left(now);
            } else {
                self.xeng.opened(ctx, now);
            }
        }
    }
}

fn drafts_for(settings: &Settings, game: Game) -> [Draft; SLOTS] {
    settings.slots(game).map(Draft::from_saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::fake::FakeHttp;

    fn test_app(ctx: &egui::Context, setup_complete: bool) -> App {
        Artwork::configure(ctx);
        let settings = Settings {
            setup_complete,
            ..Settings::default()
        };
        let game = settings.active_game;
        App {
            drafts: drafts_for(&settings, game),
            shared: Arc::new(Mutex::new(Controls::new(settings.clone()))),
            settings,
            game,
            worker: None,
            artwork: None,
            message: String::new(),
            txt: None,
            icon_source: None,
            caption_styled: false,
            store: false,
            page: Page::Combo,
            // In memory, so checks leave no file behind.
            xeng: XengPage::new(":memory:".into(), FakeHttp::default().connect()),
            minimized: false,
        }
    }

    #[test]
    fn draft_accepts_fractional_seconds_up_to_half_a_second() {
        let settings = Settings::default();
        let mut draft = Draft::from_saved(Some(&settings.combos[0]));
        for (value, milliseconds) in [("0", 0), ("0.125", 125), ("0,5", 500)] {
            draft.steps[1].delay = value.into();
            assert_eq!(
                draft.as_combo(0, Game::Poe2).unwrap().unwrap().steps[1].delay_ms,
                milliseconds
            );
        }
        for invalid in ["-0.01", "0.501", "1", "NaN"] {
            draft.steps[1].delay = invalid.into();
            assert!(draft.as_combo(0, Game::Poe2).is_err());
        }
    }

    #[test]
    fn one_page_shows_editor_status_and_copyright_for_new_and_saved_profiles() {
        let ctx = egui::Context::default();
        for setup_complete in [false, true] {
            let mut app = test_app(&ctx, setup_complete);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1040.0, 710.0),
                    )),
                    ..Default::default()
                },
                |ui| app.draw(ui),
            );
            output.textures_delta.clear();
            for expected in [
                "Combo 1",
                "Combo 2",
                "Arm/pause",
                "Start with",
                "Before you play",
                "Test with TXT",
                appearance::COPYRIGHT,
            ] {
                assert!(
                    output.shapes.iter().any(|item| match &item.shape {
                        egui::Shape::Text(text) => text.galley.job.text == expected,
                        _ => false,
                    }),
                    "The offscreen frame did not show {expected}"
                );
            }
        }
    }

    #[test]
    fn selecting_right_click_in_the_dialog_records_right_click() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, false);
        app.shared.lock().unwrap().capture = Some((
            Capture::Step(0, 0),
            crate::combo::WindowId { handle: 1, pid: 2 },
        ));
        let render = |app: &mut App, events| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(800.0, 585.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| app.draw(ui),
            );
            frame.textures_delta.clear();
            frame.shapes
        };
        render(&mut app, vec![]);
        let shapes = render(&mut app, vec![]);
        let position = shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(text) if text.galley.job.text == "Right click" => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("The mouse assignment choice is visible");
        for pressed in [true, false] {
            render(
                &mut app,
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(app.drafts[0].steps[0].button, Some(Button::Mouse(2)));
        assert!(app.shared.lock().unwrap().capture.is_none());
    }

    #[test]
    fn the_record_dialog_takes_letters_that_reach_the_window() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, false);
        app.drafts[0].steps.push(StepEdit::empty());
        let frame = |app: &mut App, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1040.0, 710.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| app.draw(ui),
            );
            output.textures_delta.clear();
        };
        let window = crate::combo::WindowId { handle: 1, pid: 2 };
        // An input method delivers text only.
        app.shared.lock().unwrap().capture = Some((Capture::Step(0, 0), window));
        frame(&mut app, vec![]);
        frame(&mut app, vec![egui::Event::Text("q".into())]);
        assert_eq!(
            app.drafts[0].steps[0].button,
            Some(Button::Key(b'Q' as u16))
        );
        assert!(app.shared.lock().unwrap().capture.is_none());
        // A plain key press without text, such as with the IME off.
        app.shared.lock().unwrap().capture = Some((Capture::Step(0, 1), window));
        frame(&mut app, vec![]);
        frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::T,
                physical_key: Some(egui::Key::T),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            app.drafts[0].steps[1].button,
            Some(Button::Key(b'T' as u16))
        );
    }

    #[test]
    fn the_page_fits_the_minimum_default_and_wide_windows() {
        for size in [vec2(920.0, 600.0), vec2(1040.0, 700.0), vec2(1500.0, 950.0)] {
            let ctx = egui::Context::default();
            let mut app = test_app(&ctx, true);
            let mut shapes = Vec::new();
            for _ in 0..2 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| app.draw(ui),
                );
                output.textures_delta.clear();
                shapes = output.shapes;
            }
            for label in ["Test with TXT", "+ Add step", "Clear", "×", "`"] {
                let rect = shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Text(text) if text.galley.job.text == label => {
                            Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{label} is missing at {size:?}"));
                assert!(
                    rect.right() <= size.x && rect.bottom() <= size.y,
                    "{label} ends at {:?}, outside {size:?}",
                    rect.max
                );
            }
        }
    }

    #[test]
    fn switching_game_moves_the_input_worker_with_the_page() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, true);
        app.switch_game(Game::Poe1);
        assert_eq!(app.game, Game::Poe1);
        assert_eq!(app.shared.lock().unwrap().game, Game::Poe1);
    }

    #[test]
    fn arm_pause_dialog_does_not_offer_left_click() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, false);
        let texts = |app: &mut App, capture| {
            app.shared.lock().unwrap().capture =
                Some((capture, crate::combo::WindowId { handle: 1, pid: 2 }));
            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(800.0, 585.0),
                        )),
                        ..Default::default()
                    },
                    |ui| app.draw(ui),
                );
                frame.textures_delta.clear();
                texts = frame
                    .shapes
                    .into_iter()
                    .filter_map(|item| match item.shape {
                        egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            texts
        };
        let toggle = texts(&mut app, Capture::Toggle);
        assert!(toggle.iter().any(|text| text == "Right click"));
        assert!(!toggle.iter().any(|text| text == "Left click"));
        let start = texts(&mut app, Capture::Trigger(0));
        assert!(start.iter().any(|text| text == "Left click"));
        let step = texts(&mut app, Capture::Step(0, 0));
        assert!(step.iter().any(|text| text == "Left click"));
    }

    #[test]
    fn a_blank_card_is_unused_and_matching_start_buttons_are_refused() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, true);
        assert!(app.drafts[1].is_blank());
        assert!(app.combos().unwrap()[1].is_none());
        app.drafts[1].trigger = app.drafts[0].trigger;
        app.drafts[1].steps[0].button = Some(Button::Key(0x20));
        assert!(app.combos().is_err());
        app.drafts[1].trigger = Some(Button::Key(b'R' as u16));
        app.autosave();
        let saved = app.settings.slots(Game::Poe2);
        assert_eq!(saved[1].unwrap().steps[0].button, Button::Key(0x20));
        assert!(app.saved());
    }

    #[test]
    fn an_open_txt_test_follows_the_cards_as_they_change() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, true);
        app.txt = Some(Txt::default());
        app.shared.lock().unwrap().test = Some(TestScope {
            window: None,
            drafts: Some(app.combos().unwrap()),
        });
        // Combo 2 is set up while the TXT window is already open.
        app.drafts[1].trigger = Some(Button::Key(b'R' as u16));
        app.drafts[1].steps[0].button = Some(Button::Key(b'D' as u16));
        app.sync_test();
        let control = app.shared.lock().unwrap();
        let drafts = control.test.as_ref().unwrap().drafts.as_ref().unwrap();
        assert_eq!(
            drafts[1].as_ref().unwrap().trigger,
            Button::Key(b'R' as u16)
        );
    }

    #[test]
    fn combo_2_alone_saves_once_and_stays_in_its_card() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, true);
        app.drafts[0] = Draft::empty();
        app.drafts[1].trigger = Some(Button::Key(b'R' as u16));
        app.drafts[1].steps[0].button = Some(Button::Key(b'D' as u16));
        app.autosave();
        assert!(
            app.saved(),
            "a second autosave would pause the session again"
        );
        let [first, second] = app.settings.slots(Game::Poe2);
        assert!(first.is_none());
        assert_eq!(second.unwrap().trigger, Button::Key(b'R' as u16));
    }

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
            (
                "XèngPOE",
                "Làm giàu không khó, khó quá thì mình nạp",
                "Combo 1",
            ),
            (
                "● Combo",
                "Combo 1",
                "Làm giàu không khó, khó quá thì mình nạp",
            ),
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
}
