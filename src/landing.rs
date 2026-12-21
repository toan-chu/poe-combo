use crate::appearance::{self, GOLD, MUTED};
use crate::combo::{Game, Progress, Status};
use crate::settings::Settings;
use eframe::egui::{self, Align, Layout, RichText, vec2};

pub enum Action {
    Settings,
    Test,
}

pub fn show(
    ui: &mut egui::Ui,
    settings: &Settings,
    status: Status,
    progress: Option<&Progress>,
    can_test: bool,
) -> Option<Action> {
    let mut action = None;
    let game = settings.active_game;
    let mut combos = settings
        .combos
        .iter()
        .filter(|combo| combo.game == game)
        .peekable();
    let has_combo = combos.peek().is_some();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(game.label())
                .font(appearance::heading(29.0))
                .color(GOLD),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(appearance::primary("Settings")).clicked() {
                action = Some(Action::Settings);
            }
            if ui
                .add_enabled(
                    can_test && has_combo,
                    egui::Button::new("Test with TXT").min_size(vec2(120.0, 36.0)),
                )
                .clicked()
            {
                action = Some(Action::Test);
            }
        });
    });
    ui.add_space(12.0);
    let height = ui.available_height().max(174.0);
    ui.columns(2, |columns| {
        appearance::panel().show(&mut columns[0], |ui| {
            ui.set_min_height(height - 29.0);
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Saved combos")
                    .font(appearance::heading(24.0))
                    .color(GOLD),
            );
            let shortcut = settings.toggle.label();
            let instructions = if settings.game_path(game).is_some() {
                format!("Press {shortcut} in the game to arm. Enter pauses for chat.")
            } else {
                format!(
                    "Select the game executable in Settings, or press {shortcut} in the TXT test."
                )
            };
            ui.label(RichText::new(instructions).color(MUTED));
            ui.add_space(7.0);
            if !has_combo {
                ui.label("No combos saved for this game.");
            }
            egui::ScrollArea::vertical()
                .id_salt("landing-combos")
                .max_height((height - 116.0).max(50.0))
                .show(ui, |ui| {
                    for combo in combos {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&combo.name).strong());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(combo.trigger.label()).monospace().color(GOLD),
                                );
                            });
                        });
                        ui.separator();
                    }
                });
        });
        appearance::panel().show(&mut columns[1], |ui| {
            ui.set_min_height(height - 29.0);
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Combo progress")
                    .font(appearance::heading(24.0))
                    .color(GOLD),
            );
            ui.label(
                RichText::new(status.label())
                    .color(appearance::status_color(status))
                    .strong(),
            );
            ui.add_space(7.0);
            show_progress(ui, game, progress, height);
        });
    });
    action
}

fn show_progress(ui: &mut egui::Ui, game: Game, progress: Option<&Progress>, height: f32) {
    let Some(progress) = progress.filter(|progress| progress.game == game) else {
        ui.label(RichText::new("Run a saved combo to see its steps here.").color(MUTED));
        return;
    };
    let total = progress.steps.len();
    ui.label(RichText::new(&progress.name).strong());
    ui.add(
        egui::ProgressBar::new(progress.sent as f32 / total as f32)
            .fill(GOLD)
            .text(format!("{} / {total} sent", progress.sent)),
    );
    egui::ScrollArea::vertical()
        .id_salt("progress-steps")
        .max_height((height - 132.0).max(48.0))
        .show(ui, |ui| {
            for (index, step) in progress.steps.iter().enumerate() {
                let state = if index < progress.sent {
                    "Sent".to_owned()
                } else if progress.canceled {
                    "Canceled".to_owned()
                } else if index == progress.sent {
                    format!("Next · {} s wait", f64::from(step.delay_ms) / 1000.0)
                } else {
                    "Queued".to_owned()
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(step.button.label()).monospace());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(state).color(MUTED));
                    });
                });
            }
        });
}
