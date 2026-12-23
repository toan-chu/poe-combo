use crate::appearance::{BACKGROUND, GOLD, MUTED, heading, progress_bar, status_color};
use crate::combo::Status;
use crate::soft::{self, Lamp};
use crate::windows_input::{Shared, TEST_TITLE, focused_own_window};
use eframe::egui::{self, RichText, ViewportClass};
use std::fs;
use std::path::PathBuf;

pub struct Txt {
    text: String,
    file: Option<PathBuf>,
    message: String,
    focus_editor: bool,
    caption_styled: bool,
}

impl Default for Txt {
    fn default() -> Self {
        Self {
            text: String::new(),
            file: None,
            message: String::new(),
            focus_editor: true,
            caption_styled: false,
        }
    }
}

impl Txt {
    pub fn show(&mut self, ctx: &egui::Context, shared: &Shared, toggle: &str) -> bool {
        let id = egui::ViewportId::from_hash_of("poe-combo-txt");
        let builder = egui::ViewportBuilder::default()
            .with_title(TEST_TITLE)
            .with_icon(crate::icon::fallback())
            .with_inner_size([620.0, 400.0])
            .with_min_inner_size([410.0, 310.0]);
        ctx.show_viewport_immediate(id, builder, |ui, class| {
            if class == ViewportClass::EmbeddedWindow
                || ui.input(|input| input.viewport().close_requested())
            {
                return false;
            }
            if let Some(window) = focused_own_window(TEST_TITLE) {
                if !self.caption_styled {
                    crate::icon::style_caption(window.handle);
                    self.caption_styled = true;
                }
                if let Some(test) = &mut shared.lock().expect("controls").test {
                    test.window = Some(window);
                }
            }
            let page = egui::Frame::new().fill(BACKGROUND).inner_margin(16);
            egui::CentralPanel::default().frame(page).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 9.0;
                let (status, runs, log) = {
                    let control = shared.lock().expect("controls");
                    (
                        control.session.status,
                        control.session.progress.clone(),
                        control.log.clone(),
                    )
                };
                let title = RichText::new("TXT test").font(heading(24.0)).color(GOLD);
                ui.label(title);
                ui.label(format!(
                    "Press {toggle} to arm. Enter or leaving this window pauses."
                ));
                soft::line(ui, 32.0, |ui| {
                    if ui.add(Lamp::new("Open TXT")).clicked() {
                        shared
                            .lock()
                            .expect("controls")
                            .session
                            .pause(Status::Paused);
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Text file", &["txt"])
                            .pick_file()
                        {
                            match fs::read_to_string(&path) {
                                Ok(text) => {
                                    self.text = text;
                                    self.file = Some(path);
                                    self.message = String::new();
                                }
                                Err(error) => {
                                    self.message = format!("Could not read the text file: {error}")
                                }
                            }
                        }
                        self.focus_editor = true;
                    }
                    if ui.add(Lamp::new("Save TXT as…")).clicked() {
                        shared
                            .lock()
                            .expect("controls")
                            .session
                            .pause(Status::Paused);
                        if let Some(mut path) = rfd::FileDialog::new()
                            .set_file_name("combo-test.txt")
                            .add_filter("Text file", &["txt"])
                            .save_file()
                        {
                            if path.extension().is_none() {
                                path.set_extension("txt");
                            }
                            if !path
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
                            {
                                self.message = "Choose a .txt file.".into();
                            } else {
                                match fs::write(&path, &self.text) {
                                    Ok(()) => {
                                        self.file = Some(path);
                                        self.message = "Saved.".into();
                                    }
                                    Err(error) => {
                                        self.message =
                                            format!("Could not save the text file: {error}")
                                    }
                                }
                            }
                        }
                        self.focus_editor = true;
                    }
                    let armed = matches!(status, Status::Ready | Status::Running);
                    let action = if armed { "Pause" } else { "Arm" };
                    if ui.add(Lamp::new(action).lit(armed)).clicked() {
                        shared.lock().expect("controls").toggle();
                        self.focus_editor = true;
                    }
                    soft::chip(ui, |ui| {
                        soft::led(ui, status_color(status));
                        ui.label(status.label());
                    });
                });
                if runs.iter().any(Option::is_some) {
                    soft::line(ui, 32.0, |ui| {
                        for (slot, run) in runs.iter().enumerate() {
                            let Some(run) = run else { continue };
                            soft::chip(ui, |ui| {
                                ui.label(format!("Combo {}", slot + 1));
                                progress_bar(ui, run, 110.0);
                            });
                        }
                    });
                }
                // Shows what the app heard, so a key that does nothing can be explained.
                ui.label(
                    RichText::new(if log.is_empty() {
                        "Keys the app hears will be listed here.".to_owned()
                    } else {
                        log.iter().cloned().collect::<Vec<_>>().join("   ·   ")
                    })
                    .color(MUTED)
                    .size(12.0),
                );
                if let Some(name) = self.file.as_deref().and_then(|path| path.file_name()) {
                    ui.label(name.to_string_lossy());
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                soft::well(ui, egui::vec2(12.0, 10.0), |ui| {
                    let editor = egui::TextEdit::multiline(&mut self.text)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("Keyboard output appears here.")
                        .frame(egui::Frame::NONE)
                        .id_salt("txt-edit");
                    let response = ui.add_sized(ui.available_size(), editor);
                    if self.focus_editor {
                        response.request_focus();
                        self.focus_editor = false;
                    }
                });
            });
            true
        })
    }
}
