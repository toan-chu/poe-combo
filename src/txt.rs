use crate::combo::Status;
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
            egui::CentralPanel::default().show(ui, |ui| {
                let (status, runs, log) = {
                    let control = shared.lock().expect("controls");
                    (
                        control.session.status,
                        control.session.progress.clone(),
                        control.log.clone(),
                    )
                };
                ui.heading("TXT test");
                ui.label(format!(
                    "Press {toggle} to arm. Enter or leaving this window pauses."
                ));
                ui.horizontal(|ui| {
                    if ui.button("Open TXT").clicked() {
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
                    if ui.button("Save TXT as…").clicked() {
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
                    let action = if matches!(status, Status::Ready | Status::Running) {
                        "Pause"
                    } else {
                        "Arm"
                    };
                    if ui.button(action).clicked() {
                        shared.lock().expect("controls").toggle();
                        self.focus_editor = true;
                    }
                    ui.label(RichText::new(status.label()).color(crate::appearance::GOLD));
                });
                ui.horizontal(|ui| {
                    for (slot, run) in runs.iter().enumerate() {
                        if let Some(run) = run {
                            ui.label(format!("Combo {}", slot + 1));
                            ui.add(crate::appearance::progress_bar(run));
                        }
                    }
                });
                // Shows what the app heard, so a key that does nothing can be explained.
                ui.label(
                    RichText::new(if log.is_empty() {
                        "Keys the app hears will be listed here.".to_owned()
                    } else {
                        log.iter().cloned().collect::<Vec<_>>().join("   ·   ")
                    })
                    .color(crate::appearance::MUTED)
                    .size(12.0),
                );
                if let Some(name) = self.file.as_deref().and_then(|path| path.file_name()) {
                    ui.label(name.to_string_lossy());
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
                let editor = egui::TextEdit::multiline(&mut self.text)
                    .font(egui::TextStyle::Monospace)
                    .hint_text("Keyboard output appears here.")
                    .id_salt("txt-edit");
                let response = ui.add_sized(ui.available_size(), editor);
                if self.focus_editor {
                    response.request_focus();
                    self.focus_editor = false;
                }
            });
            true
        })
    }
}
