use crate::appearance::{self, Artwork, BACKGROUND, GOLD, MUTED};
use crate::combo::{Button, Combo, Game, MAX_DELAY_MS, MAX_STEPS, Status, Step};
use crate::settings::Settings;
use crate::txt::Txt;
use crate::windows_input::{
    Capture, Controls, EDITOR_TITLE, InputWorker, Shared, TestScope, focused_own_window,
    hide_window, is_game_executable, own_window,
};
use eframe::egui::{self, Align, Button as WidgetButton, Layout, RichText, TextEdit, vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

struct StepEdit {
    button: Option<Button>,
    delay: String,
}

struct Draft {
    source: Option<usize>,
    name: String,
    trigger: Option<Button>,
    keep_original: bool,
    steps: Vec<StepEdit>,
}

impl Draft {
    fn new() -> Self {
        Self {
            source: None,
            name: String::new(),
            trigger: None,
            keep_original: false,
            steps: vec![StepEdit {
                button: None,
                delay: "0".into(),
            }],
        }
    }

    fn from_saved(index: usize, combo: &Combo) -> Self {
        Self {
            source: Some(index),
            name: combo.name.clone(),
            trigger: Some(combo.trigger),
            keep_original: combo.keep_original,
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

    fn as_combo(&self, game: Game) -> Result<Combo, &'static str> {
        let trigger = self.trigger.ok_or("Record a trigger for this combo.")?;
        if self.name.trim().is_empty() {
            return Err("Give this combo a name.");
        }
        if self.steps.is_empty() {
            return Err("Add at least one action.");
        }
        let mut steps = Vec::new();
        for step in &self.steps {
            let button = step.button.ok_or("Record an action for each step.")?;
            let seconds = step
                .delay
                .trim()
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|seconds| (0.0..=f64::from(MAX_DELAY_MS) / 1000.0).contains(seconds))
                .ok_or("Enter a wait from 0 to 0.5 seconds.")?;
            steps.push(Step {
                button,
                delay_ms: (seconds * 1000.0).round() as u32,
            });
        }
        Ok(Combo {
            name: self.name.trim().into(),
            game,
            trigger,
            keep_original: self.keep_original,
            steps,
        })
    }
}

pub struct App {
    settings: Settings,
    game: Game,
    draft: Draft,
    shared: Shared,
    worker: Option<InputWorker>,
    artwork: Option<Artwork>,
    message: String,
    txt: Option<Txt>,
    icon_source: Option<PathBuf>,
    caption_styled: bool,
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
        let draft = first_draft(&settings, game);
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
            draft,
            shared,
            worker,
            artwork: None,
            message,
            txt: None,
            icon_source: None,
            caption_styled: false,
        }
    }

    fn persist(&mut self, settings: Settings) -> bool {
        if !settings.validate() {
            self.message =
                "Use a different trigger for each combo and for the arm/pause button.".into();
            return false;
        }
        match settings.save() {
            Ok(()) => {
                self.settings = settings;
                let mut control = self.shared.lock().expect("controls");
                control.settings = self.settings.clone();
                control.session.pause(Status::Paused);
                true
            }
            Err(error) => {
                self.message = format!("Could not write settings: {error}");
                false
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
            Capture::Trigger => {
                self.draft.trigger = Some(button);
                self.draft.keep_original = matches!(button, Button::Mouse(1..=3 | 6..=9));
            }
            Capture::Step(index) => {
                if let Some(step) = self.draft.steps.get_mut(index) {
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
            Capture::Trigger => "Record combo trigger",
            Capture::Toggle => "Record arm/pause button",
            Capture::Step(_) => "Record step action",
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
                        // Arming with left click would swallow ordinary clicks in the game and TXT.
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
                    if target == Capture::Toggle && ui.button("Use F9").clicked() {
                        button = Some(Button::F9);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                    });
                });
                button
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
        self.draft = first_draft(&self.settings, game);
        let mut control = self.shared.lock().expect("controls");
        control.session.pause(Status::Paused);
        control.game = game;
    }

    fn choose_background(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a background picture")
            .add_filter("PNG picture", &["png"])
            .pick_file()
        else {
            return;
        };
        self.set_background(Some(path));
    }

    fn set_background(&mut self, path: Option<PathBuf>) {
        let mut settings = self.settings.clone();
        settings.background = path;
        if self.persist(settings) {
            self.artwork = None;
            self.message = if self.settings.background.is_some() {
                "Background changed.".into()
            } else {
                "Default background restored.".into()
            };
        }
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

    fn save_draft(&mut self) -> bool {
        let combo = match self.draft.as_combo(self.game) {
            Ok(combo) => combo,
            Err(message) => {
                self.message = message.into();
                return false;
            }
        };
        let mut settings = self.settings.clone();
        settings.active_game = self.game;
        settings.setup_complete = true;
        let index = if let Some(index) = self.draft.source {
            settings.combos[index] = combo;
            index
        } else {
            settings.combos.push(combo);
            settings.combos.len() - 1
        };
        if self.persist(settings) {
            self.close_test();
            self.draft.source = Some(index);
            self.message = "Combo saved.".into();
            return true;
        }
        false
    }

    fn open_test(&mut self, draft: Option<Combo>) {
        self.txt.get_or_insert_with(Txt::default);
        let mut control = self.shared.lock().expect("controls");
        control.session.pause(Status::Paused);
        control.test = Some(TestScope {
            window: None,
            draft,
        });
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

    fn test_draft(&mut self) {
        match self.draft.as_combo(self.game) {
            Ok(combo) if combo.trigger != self.settings.toggle => self.open_test(Some(combo)),
            Ok(_) => self.message = "Choose a trigger other than the arm/pause button.".into(),
            Err(message) => self.message = message.into(),
        }
    }

    fn remove_combo(&mut self) {
        if let Some(index) = self.draft.source {
            let mut settings = self.settings.clone();
            settings.combos.remove(index);
            if self.persist(settings) {
                self.draft = first_draft(&self.settings, self.game);
                self.message = "Combo removed.".into();
            }
        }
    }

    fn library(&mut self, ui: &mut egui::Ui, height: f32) {
        appearance::settings_panel().show(ui, |ui| {
            ui.set_min_size(vec2(207.0, height - 28.0));
            ui.set_max_width(207.0);
            ui.label(RichText::new("Game").color(MUTED));
            for game in [Game::Poe2, Game::Poe1] {
                if ui
                    .add_sized(
                        [207.0, 32.0],
                        WidgetButton::selectable(self.game == game, game.label()),
                    )
                    .clicked()
                {
                    self.switch_game(game);
                }
            }
            ui.add_space(5.0);
            if ui
                .add_sized([207.0, 30.0], WidgetButton::new("Select game executable"))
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
            ui.add_space(7.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Combos").strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("+ New combo").clicked() {
                        self.draft = Draft::new();
                        self.message.clear();
                    }
                });
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("combos")
                .max_height((height - 182.0).max(30.0))
                .show(ui, |ui| {
                    for (index, combo) in self
                        .settings
                        .combos
                        .iter()
                        .enumerate()
                        .filter(|(_, combo)| combo.game == self.game)
                    {
                        let selected = self.draft.source == Some(index);
                        let entry = ui.add_sized(
                            [207.0, 34.0],
                            WidgetButton::selectable(
                                selected,
                                format!("{}    {}", combo.name, combo.trigger.label()),
                            ),
                        );
                        if entry.clicked() {
                            self.draft = Draft::from_saved(index, combo);
                            self.message.clear();
                        }
                    }
                });
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui, height: f32) {
        let editor_width = ui.available_width();
        appearance::settings_panel().show(ui, |ui| {
            ui.set_min_size(vec2(editor_width - 28.0, height - 28.0));
            let footer_top = ui.cursor().top() + height - 82.0;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Combo editor")
                        .font(appearance::heading(25.0))
                        .color(GOLD),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            self.draft.source.is_some(),
                            WidgetButton::new("Remove combo"),
                        )
                        .clicked()
                    {
                        self.remove_combo();
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                let name_width = (ui.available_width() - 162.0).max(70.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Name").color(MUTED));
                    ui.add_sized(
                        [name_width, 31.0],
                        TextEdit::singleline(&mut self.draft.name)
                            .hint_text("Combo name")
                            .char_limit(64),
                    );
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new("Trigger").color(MUTED));
                    let label = self
                        .draft
                        .trigger
                        .map(Button::label)
                        .unwrap_or_else(|| "Record a button".into());
                    if ui
                        .add_sized([150.0, 31.0], WidgetButton::new(label))
                        .on_hover_text("Record combo trigger")
                        .clicked()
                    {
                        self.begin_capture(Capture::Trigger);
                    }
                });
            });
            ui.add_space(4.0);
            ui.checkbox(
                &mut self.draft.keep_original,
                "Keep the trigger’s original action",
            );
            ui.add_space(8.0);
            ui.separator();
            let mut record = None;
            let mut movement = None;
            let mut remove = None;
            let total = self.draft.steps.len();
            // Compact rows keep the action, its wait and its controls within one glance.
            let action_width = 170.0;
            let wait_width = 72.0;
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                ui.allocate_ui_with_layout(
                    vec2(action_width, 23.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(action_width);
                        ui.label(RichText::new("Action").color(MUTED));
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(wait_width, 23.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(wait_width);
                        ui.label(RichText::new("Wait (s)").color(MUTED))
                            .on_hover_text("Wait before the step, from 0 to 0.5 seconds");
                    },
                );
                ui.label(RichText::new("Step controls").color(MUTED));
            });
            let rows_height = (footer_top - ui.cursor().top() - 12.0).max(35.0);
            egui::ScrollArea::vertical()
                .id_salt("steps")
                .max_height(rows_height)
                .show(ui, |ui| {
                    for (index, step) in self.draft.steps.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [18.0, 30.0],
                                    egui::Label::new(
                                        RichText::new(format!("{}.", index + 1)).color(MUTED),
                                    ),
                                );
                                let description = step
                                    .button
                                    .map(Button::label)
                                    .unwrap_or_else(|| "Record an action".into());
                                if ui
                                    .add_sized([action_width, 30.0], WidgetButton::new(description))
                                    .on_hover_text("Record action")
                                    .clicked()
                                {
                                    record = Some(index);
                                }
                                ui.add_sized(
                                    [wait_width, 30.0],
                                    TextEdit::singleline(&mut step.delay).char_limit(8),
                                )
                                .on_hover_text("Wait before this step (0 to 0.5 seconds)");
                                if ui
                                    .add_enabled(
                                        index > 0,
                                        WidgetButton::new("Up").min_size(vec2(40.0, 30.0)),
                                    )
                                    .on_hover_text("Move step up")
                                    .clicked()
                                {
                                    movement = Some((index, index - 1));
                                }
                                if ui
                                    .add_enabled(
                                        index + 1 < total,
                                        WidgetButton::new("Down").min_size(vec2(52.0, 30.0)),
                                    )
                                    .on_hover_text("Move step down")
                                    .clicked()
                                {
                                    movement = Some((index, index + 1));
                                }
                                if ui
                                    .add(WidgetButton::new("Remove").min_size(vec2(66.0, 30.0)))
                                    .on_hover_text("Remove step")
                                    .clicked()
                                {
                                    remove = Some(index);
                                }
                            });
                        });
                    }
                });
            if let Some(index) = record {
                self.begin_capture(Capture::Step(index));
            }
            if let Some((from, to)) = movement {
                self.draft.steps.swap(from, to);
            }
            if let Some(index) = remove {
                self.draft.steps.remove(index);
            }

            ui.add_space((footer_top - ui.cursor().top()).max(3.0));
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.draft.steps.len() < MAX_STEPS,
                        WidgetButton::new("+ Add step").min_size(vec2(100.0, 36.0)),
                    )
                    .clicked()
                {
                    self.draft.steps.push(StepEdit {
                        button: None,
                        delay: (f64::from(MAX_DELAY_MS) / 1000.0).to_string(),
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(appearance::primary("Save combo")).clicked() {
                        self.save_draft();
                    }
                    if ui
                        .add_enabled(
                            self.worker.is_some(),
                            WidgetButton::new("Test with TXT").min_size(vec2(120.0, 36.0)),
                        )
                        .clicked()
                    {
                        self.test_draft();
                    }
                });
            });
        });
    }

    /// Arm state, the last run and the arm/pause button, always in view.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let (status, progress) = {
            let control = self.shared.lock().expect("controls");
            (control.session.status, control.session.progress.clone())
        };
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
                    ui.separator();
                    match progress.filter(|progress| progress.game == self.game) {
                        Some(progress) => {
                            let total = progress.steps.len();
                            ui.label(RichText::new(&progress.name).strong());
                            ui.add(
                                egui::ProgressBar::new(progress.sent as f32 / total as f32)
                                    .desired_width(150.0)
                                    .fill(GOLD)
                                    .text(format!("{} / {total} sent", progress.sent)),
                            );
                            if progress.canceled && progress.sent < total {
                                ui.label(RichText::new("rest canceled").color(MUTED));
                            }
                        }
                        None => {
                            ui.label(RichText::new("No combo run yet").color(MUTED));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(self.settings.toggle.label())
                            .on_hover_text("Record arm or pause button")
                            .clicked()
                        {
                            self.begin_capture(Capture::Toggle);
                        }
                        ui.label(RichText::new("Arm or pause").color(MUTED));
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
                "Arm inside the game or TXT window. Enter pauses for chat."
            } else {
                &self.message
            };
            ui.label(RichText::new(hint).color(appearance::TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.settings.background.is_some(),
                        WidgetButton::new("Default background"),
                    )
                    .clicked()
                {
                    self.set_background(None);
                }
                if ui.button("Background…").clicked() {
                    self.choose_background();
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
        let tray_ready = self.shared.lock().expect("controls").tray_ready;
        if tray_ready
            && ctx.input(|input| input.viewport().minimized) == Some(true)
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
                if self.artwork.is_none() {
                    let (artwork, problem) =
                        Artwork::load(ui.ctx(), self.settings.background.as_deref());
                    if let Some(problem) = problem {
                        self.message = problem;
                    }
                    self.artwork = Some(artwork);
                }
                if let Some(artwork) = &self.artwork {
                    artwork.backdrop(ui);
                    artwork.banner(ui);
                }
                egui::Frame::new().inner_margin(16).show(ui, |ui| {
                    self.status_bar(ui);
                    ui.add_space(8.0);
                    let height = (ui.available_height() - 40.0).max(300.0);
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(237.0, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(237.0);
                                self.library(ui, height);
                            },
                        );
                        ui.add_space(8.0);
                        let width = ui.available_width().max(410.0);
                        ui.allocate_ui_with_layout(
                            vec2(width, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                self.editor(ui, height);
                            },
                        );
                    });
                    ui.add_space(8.0);
                    self.footer(ui);
                });
            });
        self.capture_dialog(ui.ctx());

        let open = self
            .txt
            .as_mut()
            .is_some_and(|txt| txt.show(ui.ctx(), &self.shared, &self.settings.toggle.label()));
        if !open {
            self.close_test();
        }
    }
}

fn first_draft(settings: &Settings, game: Game) -> Draft {
    settings
        .combos
        .iter()
        .enumerate()
        .find(|(_, combo)| combo.game == game)
        .map_or_else(Draft::new, |(index, combo)| Draft::from_saved(index, combo))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app(ctx: &egui::Context, setup_complete: bool) -> App {
        Artwork::configure(ctx);
        let settings = Settings {
            setup_complete,
            ..Settings::default()
        };
        let game = settings.active_game;
        App {
            draft: first_draft(&settings, game),
            shared: Arc::new(Mutex::new(Controls::new(settings.clone()))),
            settings,
            game,
            worker: None,
            artwork: None,
            message: String::new(),
            txt: None,
            icon_source: None,
            caption_styled: false,
        }
    }

    #[test]
    fn draft_accepts_fractional_seconds_up_to_half_a_second() {
        let settings = Settings::default();
        let mut draft = Draft::from_saved(0, &settings.combos[0]);
        for (value, milliseconds) in [("0", 0), ("0.125", 125), ("0,5", 500)] {
            draft.steps[1].delay = value.into();
            assert_eq!(
                draft.as_combo(Game::Poe2).unwrap().steps[1].delay_ms,
                milliseconds
            );
        }
        for invalid in ["-0.01", "0.501", "1", "NaN"] {
            draft.steps[1].delay = invalid.into();
            assert!(draft.as_combo(Game::Poe2).is_err());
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
                        vec2(800.0, 585.0),
                    )),
                    ..Default::default()
                },
                |ui| app.draw(ui),
            );
            output.textures_delta.clear();
            for expected in [
                "Combo editor",
                "No combo run yet",
                "Arm or pause",
                "Background…",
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
            Capture::Step(0),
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
        assert_eq!(app.draft.steps[0].button, Some(Button::Mouse(2)));
        assert!(app.shared.lock().unwrap().capture.is_none());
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
    fn a_missing_background_falls_back_and_says_why() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx, true);
        app.settings.background = Some(PathBuf::from("missing-background.png"));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(800.0, 585.0),
                )),
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        output.textures_delta.clear();
        assert!(
            app.message
                .starts_with("Could not open the background picture")
        );
        assert!(app.artwork.is_some());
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
        let step = texts(&mut app, Capture::Step(0));
        assert!(step.iter().any(|text| text == "Left click"));
    }
}
