//! The large button at the end of the bar. It reads the stash again, or stops that.

use crate::appearance::{GOLD, TEXT};
use eframe::egui::{
    Color32, CursorIcon, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo,
};
use std::f32::consts::FRAC_PI_2;

/// Dark on gold, like the other main buttons.
const INK: Color32 = Color32::from_rgb(32, 21, 13);
/// The edge of a main button, and all of it under the pointer.
const LIGHT: Color32 = Color32::from_rgb(255, 227, 173);

/// True when the player pressed it.
pub fn refresh_button(ui: &mut Ui, place: Rect, running: bool) -> bool {
    let name = if running { "Dừng" } else { "Tải lại" };
    let response = ui
        .allocate_rect(place, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    let painter = ui.painter();
    if running {
        let look = ui.style().interact(&response);
        painter.rect(
            place,
            3.0,
            look.weak_bg_fill,
            look.bg_stroke,
            StrokeKind::Inside,
        );
        let square = Rect::from_center_size(place.center(), Vec2::splat(18.0));
        painter.rect_filled(square, 2.0, TEXT);
    } else {
        let fill = if response.hovered() || response.has_focus() {
            LIGHT
        } else {
            GOLD
        };
        painter.rect(
            place,
            3.0,
            fill,
            Stroke::new(1.0, LIGHT),
            StrokeKind::Inside,
        );
        round_arrow(painter, place.center(), 15.0);
    }
    response.clicked()
}

/// Goes round clockwise from the right, and leaves a gap between its tip and where it began.
fn round_arrow(painter: &Painter, center: Pos2, radius: f32) {
    let (from, to) = (20_f32.to_radians(), 315_f32.to_radians());
    let at = |angle: f32, radius: f32| center + radius * Vec2::angled(angle);
    let steps = (0..=48).map(|step| from + (to - from) * step as f32 / 48.0);
    let round = steps.map(|angle| at(angle, radius)).collect();
    painter.add(Shape::line(round, Stroke::new(4.0, INK)));
    let ahead = Vec2::angled(to + FRAC_PI_2);
    let head = vec![
        at(to, radius - 7.5),
        at(to, radius + 7.5),
        at(to, radius) + 10.0 * ahead,
    ];
    painter.add(Shape::convex_polygon(head, INK, Stroke::NONE));
}
