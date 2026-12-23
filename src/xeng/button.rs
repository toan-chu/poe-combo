//! The round button at the end of the bar. It reads the stash again, or stops that.

use super::*;
use crate::appearance::{GOLD, TEXT};
use crate::soft::{self, INK, Touch, arc};
use eframe::egui::{
    CursorIcon, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
};
use std::f32::consts::{FRAC_PI_2, TAU};

/// The ring around the button is this wide.
const RING: f32 = 8.0;

/// True when the player pressed it. The ring around it fills up while the stash is being read.
pub fn refresh_button(ui: &mut Ui, place: Rect, progress: Option<&Progress>) -> bool {
    let name = if progress.is_some() {
        "Dừng"
    } else {
        "Tải lại"
    };
    let (middle, radius) = (place.center(), place.height() / 2.0);
    let response = ui.allocate_rect(place, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    // The corners around the circle are not part of it.
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let beside = pointer.is_some_and(|pos| pos.distance(middle) > radius);
    let mut touch = Touch::of(ui, &response, progress.is_none());
    if beside && !response.has_focus() {
        touch.near = 0.0;
    }
    let painter = ui.painter();
    painter.add(soft::well_shape(place, radius));
    let around = |way: f32, width: f32, strength: f32| {
        let line = arc(middle, radius - 0.45 * RING, -FRAC_PI_2, way * TAU);
        let stroke = Stroke::new(width, GOLD.gamma_multiply(strength));
        painter.add(Shape::line(line, stroke));
    };
    around(1.0, 1.0, if progress.is_some() { 0.5 } else { 0.25 });
    if let Some(Progress::Reading { done, total, .. }) = progress {
        let way = *done as f32 / (*total).max(1) as f32;
        around(way, 5.0, 0.35);
        around(way, 2.5, 1.0);
    }
    let disc = Rect::from_center_size(middle, Vec2::splat(2.0 * (radius - RING)));
    painter.add(soft::button_shape(disc, touch, 5.0));
    let middle = middle + Vec2::new(0.0, touch.down);
    if progress.is_some() {
        let square = Rect::from_center_size(middle, Vec2::splat(14.0));
        painter.rect_filled(square, 3.0, TEXT);
    } else {
        round_arrow(painter, middle, 11.5);
    }
    if beside && response.hovered() {
        return false;
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.on_hover_text(name).clicked()
}

/// Goes round clockwise from the right, and leaves a gap between its tip and where it began.
fn round_arrow(painter: &Painter, center: Pos2, radius: f32) {
    let (from, to) = (20_f32.to_radians(), 315_f32.to_radians());
    let line = arc(center, radius, from, to - from);
    painter.add(Shape::line(line, Stroke::new(3.2, INK)));
    let at = |radius: f32| center + radius * Vec2::angled(to);
    let ahead = Vec2::angled(to + FRAC_PI_2);
    let head = vec![at(radius - 6.0), at(radius + 6.0), at(radius) + 8.5 * ahead];
    painter.add(Shape::convex_polygon(head, INK, Stroke::NONE));
}
