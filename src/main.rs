#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod appearance;
mod combo;
mod icon;
mod settings;
mod tray;
mod txt;
mod windows_input;
// Not every part is reached by the app yet.
#[allow(dead_code)]
mod xeng;

use eframe::egui;
use windows_input::{EDITOR_TITLE, SingleInstance};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance = SingleInstance::acquire()?;
    let Some(_instance) = instance else {
        windows_input::show_running_copy();
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(EDITOR_TITLE)
            .with_icon(icon::fallback())
            .with_inner_size([1040.0, 700.0])
            .with_min_inner_size([920.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        EDITOR_TITLE,
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx)))),
    )?;
    Ok(())
}
