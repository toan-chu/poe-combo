use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, Rect, Stroke, TextureHandle, pos2,
};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

pub const BACKGROUND: Color32 = Color32::from_rgb(11, 16, 23);
pub const LINE: Color32 = Color32::from_rgb(63, 73, 84);
pub const GOLD: Color32 = Color32::from_rgb(231, 197, 143);
pub const MUTED: Color32 = Color32::from_rgb(176, 188, 201);
pub const TEXT: Color32 = Color32::from_rgb(241, 238, 229);
/// Worked: armed, sent, ready.
pub const GREEN: Color32 = Color32::from_rgb(74, 160, 92);
/// Missed or not working: cancelled, missing, refused.
pub const RED: Color32 = Color32::from_rgb(196, 72, 64);
/// A light that is off.
pub const OFF: Color32 = Color32::from_rgb(74, 82, 92);
pub const COPYRIGHT: &str = "© 2026 Toan Chu · MIT License";
/// Path of Exile 2 key art by Grinding Gear Games, bundled at the owner's request.
const BACKGROUND_PNG: &[u8] = include_bytes!("../docs/media/background.png");

pub const BANNER_HEIGHT: f32 = 104.0;

/// One bundled picture fills the window.
pub struct Artwork {
    art: Option<TextureHandle>,
    /// The same picture without any detail, for covers that stand in front of a page.
    frost: Option<TextureHandle>,
}

impl Artwork {
    pub fn configure(ctx: &egui::Context) {
        ctx.set_theme(egui::ThemePreference::Dark);
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACKGROUND;
        visuals.extreme_bg_color = Color32::from_black_alpha(150);
        visuals.selection.bg_fill = GOLD.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, GOLD);
        // Tooltips and lists that open in front of a page.
        visuals.window_fill = Color32::from_rgba_unmultiplied(17, 15, 16, 244);
        visuals.window_stroke = Stroke::new(1.0, Color32::from_white_alpha(38));
        visuals.window_corner_radius = 14.into();
        visuals.menu_corner_radius = 12.into();
        visuals.popup_shadow = egui::Shadow {
            offset: [3, 7],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(150),
        };
        // What egui draws itself: boxes to tick and lists to choose from.
        let widgets = &mut visuals.widgets;
        for (look, fill, edge) in [
            (&mut widgets.inactive, 150, Color32::from_white_alpha(44)),
            (&mut widgets.hovered, 120, GOLD),
            (&mut widgets.active, 190, GOLD),
            (&mut widgets.open, 190, GOLD),
        ] {
            look.bg_fill = Color32::from_black_alpha(fill);
            look.weak_bg_fill = look.bg_fill;
            look.bg_stroke = Stroke::new(1.0, edge);
            look.corner_radius = 16.into();
        }
        ctx.set_visuals(visuals);
        ctx.style_mut_of(egui::Theme::Dark, |style| {
            style.spacing.button_padding = egui::vec2(12.0, 5.0);
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
            style
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        });
        configure_fonts(ctx);
    }

    pub fn load(ctx: &egui::Context) -> Self {
        let decoded = image::load_from_memory(BACKGROUND_PNG).ok();
        let frost = decoded
            .as_ref()
            .map(|picture| picture.thumbnail_exact(240, 135).blur(2.0))
            .and_then(|picture| texture_from_image(ctx, "background frost", picture));
        let art = decoded.and_then(|picture| texture_from_image(ctx, "background", picture));
        Self { art, frost }
    }

    /// Paints the picture behind the whole page and darkens the part below the banner.
    pub fn backdrop(&self, ui: &egui::Ui) {
        let area = ui.max_rect();
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, BACKGROUND);
        if let Some(art) = &self.art {
            let shown = part_shown(area.size(), art.resolution_vec2(), 0.3);
            painter.image(art.id(), area, shown, Color32::WHITE);
            if let Some(frost) = &self.frost {
                let frost = crate::soft::Frost {
                    picture: frost.id(),
                    window: area,
                    shown,
                };
                frost.remember(ui.ctx());
            }
        }
        let lower = Rect::from_min_max(pos2(area.left(), area.top() + BANNER_HEIGHT), area.max);
        painter.rect_filled(lower, 0.0, Color32::from_black_alpha(125));
    }

    /// Paints the title with one line below it, and returns the area it took. The lines are those
    /// of both pages, each with how far it is there.
    pub fn banner(&self, ui: &mut egui::Ui, taglines: [(&str, f32); 2]) -> Rect {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), BANNER_HEIGHT),
            egui::Sense::hover(),
        );
        let paint = ui.painter_at(rect);
        let fade = Rect::from_min_max(
            rect.min,
            pos2(rect.left() + rect.width() * 0.6, rect.bottom()),
        );
        let mut mesh = egui::Mesh::default();
        for (point, color) in [
            (fade.left_top(), BACKGROUND.gamma_multiply(0.85)),
            (fade.right_top(), Color32::TRANSPARENT),
            (fade.right_bottom(), Color32::TRANSPARENT),
            (fade.left_bottom(), BACKGROUND.gamma_multiply(0.85)),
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
            rect.left_top() + egui::vec2(24.0, 20.0),
            egui::Align2::LEFT_TOP,
            "PoE Combo",
            heading(38.0),
            GOLD,
        );
        for (tagline, there) in taglines.into_iter().filter(|(_, there)| *there > 0.0) {
            paint.text(
                rect.left_top() + egui::vec2(26.0, 66.0),
                egui::Align2::LEFT_TOP,
                tagline,
                egui::FontId::proportional(15.0),
                TEXT.gamma_multiply(there),
            );
        }
        let credit = paint.layout_no_wrap(COPYRIGHT.into(), egui::FontId::proportional(13.0), GOLD);
        let plate = Rect::from_min_size(
            rect.right_bottom() - credit.size() - egui::vec2(24.0, 14.0),
            credit.size() + egui::vec2(16.0, 8.0),
        );
        paint.rect_filled(plate, 12.0, Color32::from_black_alpha(140));
        paint.galley(plate.min + egui::vec2(8.0, 4.0), credit, GOLD);
        rect
    }
}

/// Green when every step was sent, red when the rest was cancelled, gold while running.
pub fn progress_bar(ui: &mut egui::Ui, run: &crate::combo::Progress, width: f32) -> egui::Response {
    let total = run.steps.len().max(1);
    let color = if run.canceled && !run.finished() {
        RED
    } else if run.finished() {
        GREEN
    } else {
        GOLD.gamma_multiply(0.7)
    };
    let text = format!("{} / {total}", run.sent);
    let way = run.sent as f32 / total as f32;
    crate::soft::track(ui, egui::vec2(width, 18.0), way, color, text)
}

pub fn status_color(status: crate::combo::Status) -> Color32 {
    if matches!(
        status,
        crate::combo::Status::Ready | crate::combo::Status::Running
    ) {
        GREEN
    } else {
        RED
    }
}

pub fn heading(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("headings".into()))
}

/// For titles in Vietnamese. The face of [`heading`] lacks some of its letters, and a second
/// face would fill them in within one word.
pub fn heading_vi(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("headings_vi".into()))
}

fn configure_fonts(ctx: &egui::Context) {
    let body = std::env::var_os("WINDIR")
        .and_then(|root| fs::read(PathBuf::from(root).join("Fonts").join("segoeui.ttf")).ok());
    ctx.set_fonts(fonts(body, title_font(), vietnamese_title_font()));
}

/// The faces of Windows where there are any, each followed by those that come with the app.
fn fonts(
    body: Option<Vec<u8>>,
    title: Option<Vec<u8>>,
    vietnamese_title: Option<Vec<u8>>,
) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut faces = fonts.families[&FontFamily::Proportional].clone();
    // It has every arrow of the pages, and some of them are in no other face here.
    faces.insert(1, "Hack".into());
    for (family, name, face) in [
        (FontFamily::Proportional, "windows_body", body),
        (FontFamily::Name("headings".into()), "heading_face", title),
        (
            FontFamily::Name("headings_vi".into()),
            "heading_vi_face",
            vietnamese_title,
        ),
    ] {
        let mut own = faces.clone();
        if let Some(face) = face {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(face)));
            own.insert(0, name.into());
        }
        if family == FontFamily::Proportional {
            // Titles use the body face for what their own lacks.
            faces.clone_from(&own);
        }
        fonts.families.insert(family, own);
    }
    fonts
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

/// Palatino Linotype comes with Windows and has every Vietnamese letter.
fn vietnamese_title_font() -> Option<Vec<u8>> {
    let system = PathBuf::from(std::env::var_os("WINDIR")?);
    fs::read(system.join("Fonts").join("pala.ttf")).ok()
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

/// The part of a picture that fills a window without being stretched. `anchor` is where it stays
/// when some of its height has to go.
fn part_shown(window: egui::Vec2, picture: egui::Vec2, anchor: f32) -> Rect {
    let ratio = (window / picture).max_elem();
    let size = (window / (picture * ratio)).min(egui::Vec2::splat(1.0));
    let origin = pos2((1.0 - size.x) * 0.5, (1.0 - size.y) * anchor);
    Rect::from_min_size(origin, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_background_loads() {
        let decoded = image::load_from_memory(BACKGROUND_PNG).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (1920, 1080));
    }

    #[test]
    fn large_pictures_respect_the_texture_limit() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                max_texture_side: Some(2048),
                ..Default::default()
            },
            |_| {
                let decoded = image::DynamicImage::new_rgb8(4096, 1365);
                let texture = texture_from_image(&ctx, "large picture test", decoded).unwrap();
                let [width, height] = texture.resolution();
                assert_eq!(width, 2048);
                assert!(width.abs_diff(height * 3) <= 2);
            },
        );
        output.textures_delta.clear();
    }

    #[test]
    fn the_vietnamese_title_face_has_every_letter_by_itself() {
        let Some(face) = vietnamese_title_font() else {
            return;
        }; // without Palatino Linotype the body font is used
        let mut fonts = FontDefinitions::empty();
        fonts
            .font_data
            .insert("face".into(), Arc::new(FontData::from_owned(face)));
        fonts
            .families
            .insert(FontFamily::Proportional, vec!["face".into()]);
        fonts
            .families
            .insert(FontFamily::Monospace, vec!["face".into()]);
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let titles = "Tổng giá trị Biểu đồ Tỷ giá Danh sách Đang treo bán · Merchant's Tab";
            assert!(
                ui.ctx()
                    .fonts_mut(|fonts| fonts.has_glyphs(&egui::FontId::proportional(20.0), titles))
            );
        });
        output.textures_delta.clear();
    }

    #[test]
    fn the_signs_on_the_pages_need_no_font_of_windows() {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts(None, None, None));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for sign in "▲▼▶●○≈—·×".chars() {
                let font = egui::FontId::proportional(15.0);
                let known = ui.ctx().fonts_mut(|fonts| fonts.has_glyph(&font, sign));
                assert!(known, "{sign}");
            }
        });
        output.textures_delta.clear();
    }
}
