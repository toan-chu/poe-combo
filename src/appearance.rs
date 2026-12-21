use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, Rect, Stroke, TextureHandle, pos2,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const BACKGROUND: Color32 = Color32::from_rgb(11, 16, 23);
pub const PANEL: Color32 = Color32::from_rgb(21, 29, 39);
pub const LINE: Color32 = Color32::from_rgb(63, 73, 84);
pub const GOLD: Color32 = Color32::from_rgb(231, 197, 143);
pub const MUTED: Color32 = Color32::from_rgb(176, 188, 201);
pub const TEXT: Color32 = Color32::from_rgb(241, 238, 229);
const BANNER_PNG: &[u8] = include_bytes!("../docs/media/banner.png");

pub struct Artwork {
    record: Option<TextureHandle>,
    settings: Option<TextureHandle>,
}

impl Artwork {
    pub fn configure(ctx: &egui::Context) {
        ctx.set_theme(egui::ThemePreference::Dark);
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(TEXT);
        visuals.window_fill = BACKGROUND;
        visuals.panel_fill = BACKGROUND;
        visuals.extreme_bg_color = Color32::from_rgb(12, 19, 28);
        visuals.faint_bg_color = PANEL;
        visuals.selection.bg_fill = Color32::from_rgb(69, 60, 52);
        visuals.selection.stroke = Stroke::new(1.0, GOLD);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(39, 34, 31);
        visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(119, 91, 62));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(63, 48, 36);
        visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, GOLD);
        visuals.widgets.active.bg_fill = Color32::from_rgb(73, 53, 37);
        ctx.set_visuals(visuals);
        ctx.style_mut_of(egui::Theme::Dark, |style| {
            style.spacing.button_padding = egui::vec2(11.0, 6.0);
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        });
        configure_fonts(ctx);
    }

    pub fn load(ctx: &egui::Context) -> Self {
        let record = texture(ctx, "record.png")
            .or_else(|| texture(ctx, "landing.png"))
            .or_else(|| {
                texture_from_image(
                    ctx,
                    "original banner",
                    image::load_from_memory(BANNER_PNG).ok()?,
                )
            });
        let settings = texture(ctx, "setting.png").or_else(|| record.clone());
        Self { record, settings }
    }

    pub fn banner(&self, ui: &mut egui::Ui, editing: bool) {
        let height = if editing { 110.0 } else { 218.0 };
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let paint = ui.painter_at(rect);
        paint.rect_filled(rect, 0.0, Color32::from_rgb(27, 41, 59));
        let (art, title, size, anchor) = if editing {
            (self.settings.as_ref(), "Settings", 35.0, 0.20)
        } else {
            (self.record.as_ref(), "PoE Combo", 53.0, 0.66)
        };
        paint_image(&paint, rect, art, 237, anchor);
        let fade = Rect::from_min_max(
            rect.min,
            pos2(rect.left() + rect.width() * 0.72, rect.bottom()),
        );
        let mut mesh = egui::Mesh::default();
        for (point, color) in [
            (fade.left_top(), BACKGROUND),
            (fade.right_top(), Color32::TRANSPARENT),
            (fade.right_bottom(), Color32::TRANSPARENT),
            (fade.left_bottom(), BACKGROUND),
        ] {
            mesh.colored_vertex(point, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        paint.add(egui::Shape::mesh(mesh));
        paint.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, GOLD.gamma_multiply(0.55)),
        );
        paint.text(
            rect.left_top() + egui::vec2(27.0, height * 0.25),
            egui::Align2::LEFT_TOP,
            title,
            heading(size),
            GOLD,
        );
        paint.text(
            rect.left_top() + egui::vec2(29.0, height * 0.25 + size + 7.0),
            egui::Align2::LEFT_TOP,
            if editing {
                "Assign a trigger and arrange its actions"
            } else {
                "Your combos and their progress"
            },
            egui::FontId::proportional(15.0),
            TEXT,
        );
    }

    pub fn settings_background(&self, ui: &egui::Ui) {
        let area = ui.available_rect_before_wrap();
        let painter = ui.painter_at(area);
        paint_image(&painter, area, self.settings.as_ref(), 220, 0.46);
        painter.rect_filled(area, 0.0, Color32::from_black_alpha(30));
    }
}

pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(
        egui::RichText::new(label)
            .strong()
            .color(Color32::from_rgb(32, 21, 13)),
    )
    .fill(GOLD)
    .stroke(Stroke::new(1.0, Color32::from_rgb(255, 227, 173)))
    .corner_radius(3.0)
    .min_size(egui::vec2(126.0, 36.0))
}

pub fn status_color(status: crate::combo::Status) -> Color32 {
    if matches!(
        status,
        crate::combo::Status::Ready | crate::combo::Status::Running
    ) {
        Color32::from_rgb(169, 216, 175)
    } else {
        GOLD
    }
}

pub fn heading(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("headings".into()))
}

pub fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(6.0)
        .inner_margin(14)
}

pub fn settings_panel() -> egui::Frame {
    panel().fill(Color32::from_rgba_unmultiplied(11, 16, 23, 152))
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = std::env::var_os("WINDIR")
        .and_then(|root| fs::read(PathBuf::from(root).join("Fonts").join("segoeui.ttf")).ok())
    {
        fonts
            .font_data
            .insert("windows_body".into(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "windows_body".into());
    }
    let mut title_family = fonts.families[&FontFamily::Proportional].clone();
    if let Some(bytes) = title_font() {
        fonts
            .font_data
            .insert("heading_face".into(), Arc::new(FontData::from_owned(bytes)));
        title_family.insert(0, "heading_face".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("headings".into()), title_family);
    ctx.set_fonts(fonts);
}

fn title_font() -> Option<Vec<u8>> {
    let system = PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    let user = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join(r"Microsoft\Windows\Fonts"));
    for directory in user.iter().chain(std::iter::once(&system)) {
        if let Ok(mut files) = fs::read_dir(directory)
            && let Some(path) = files.find_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                (name.starts_with("fontin")
                    && name.contains("small")
                    && (name.ends_with(".otf") || name.ends_with(".ttf")))
                .then(|| entry.path())
            })
            && let Ok(bytes) = fs::read(path)
        {
            return Some(bytes);
        }
    }
    fs::read(system.join("georgia.ttf")).ok()
}

fn texture(ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
    let executable = std::env::current_exe().ok()?;
    let beside_executable = executable.parent()?.join("Theme").join(name);
    let in_workspace = Path::new("docs").join(name);
    let path = if beside_executable.is_file() {
        beside_executable
    } else {
        in_workspace
    };
    texture_from_image(ctx, name, image::open(path).ok()?)
}

fn texture_from_image(
    ctx: &egui::Context,
    name: &str,
    decoded: image::DynamicImage,
) -> Option<TextureHandle> {
    let max_side = u32::try_from(ctx.input(|input| input.max_texture_side)).unwrap_or(u32::MAX);
    if max_side == 0 {
        return None;
    }
    let decoded = if decoded.width() > max_side || decoded.height() > max_side {
        decoded.resize(max_side, max_side, image::imageops::FilterType::Triangle)
    } else {
        decoded
    };
    let decoded = decoded.into_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [decoded.width() as usize, decoded.height() as usize],
        decoded.as_raw(),
    );
    Some(ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR))
}

fn paint_image(
    painter: &egui::Painter,
    rect: Rect,
    image: Option<&TextureHandle>,
    alpha: u8,
    anchor: f32,
) {
    let Some(image) = image else { return };
    let source = image.resolution_vec2();
    let ratio = (rect.width() / source.x).max(rect.height() / source.y);
    let width = (rect.width() / (source.x * ratio)).min(1.0);
    let height = (rect.height() / (source.y * ratio)).min(1.0);
    let origin = pos2((1.0 - width) * 0.5, (1.0 - height) * anchor);
    let uv = Rect::from_min_size(origin, egui::vec2(width, height));
    painter.image(image.id(), rect, uv, Color32::from_white_alpha(alpha));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_banner_respects_the_texture_limit() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                max_texture_side: Some(2048),
                ..Default::default()
            },
            |_| {
                let decoded = image::load_from_memory(BANNER_PNG).unwrap();
                let texture = texture_from_image(&ctx, "fallback banner test", decoded).unwrap();
                let [width, height] = texture.resolution();
                assert_eq!(width, 2048);
                assert!(width.abs_diff(height * 3) <= 2);
            },
        );
        output.textures_delta.clear();
    }
}
