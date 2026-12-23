//! The frame of a box, and the boxes with the total, its history and the exchange rate.

use super::orbs::{BODY, Ink, Orbs, SMALL};
use super::rows::vanished;
use super::store::Point;
use super::text::{Unit, change, day_and_hour, difference, local_time, midnight, number};
use super::value::{Line, Snapshot, total};
use crate::appearance::{self, GOLD, GREEN, LINE, MUTED, RED};
use eframe::egui::{
    Align, Button, Color32, FontId, Image, Layout, PopupAnchor, Rangef, Rect, RichText, Sense,
    StrokeKind, Tooltip, Ui, UiBuilder, Vec2, vec2,
};
use egui_plot::{AxisHints, GridMark, HoverPosition, Plot, PlotPoints, Points};
use std::cell::Cell;

/// A stash that is no longer there.
pub const FADED: Color32 = Color32::from_rgb(118, 128, 139);
/// Between the frame of a box and what is inside.
pub const INSIDE: Vec2 = vec2(14.0, 12.0);

/// The line with the title of a box.
pub const TITLE: f32 = 28.0;
const AMOUNT: f32 = 36.0;
const CHANGE: f32 = 20.0;
const NOTE: f32 = 17.0;

/// Stands for an amount nobody knows. It counts as nothing.
pub const UNKNOWN: &str = "N/A";

/// One box at an exact place. Nothing inside can push the rest of the page around.
pub fn boxed(ui: &mut Ui, place: Rect, name: &str, margin: Vec2, contents: impl FnOnce(&mut Ui)) {
    let look = appearance::settings_panel();
    ui.painter().rect(
        place,
        look.corner_radius,
        look.fill,
        look.stroke,
        StrokeKind::Inside,
    );
    // Two boxes without a name of their own would mix up what they remember.
    let inside = UiBuilder::new()
        .id_salt(name)
        .max_rect(place.shrink2(margin));
    let mut inside = ui.new_child(inside);
    inside.spacing_mut().item_spacing.y = 0.0;
    contents(&mut inside);
}

/// One line of an exact height, so a box keeps its size whatever the fonts on this computer.
pub fn line(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), height);
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    let inside = UiBuilder::new()
        .max_rect(place)
        .layout(Layout::left_to_right(Align::Center));
    contents(&mut ui.new_child(inside));
}

pub fn title(ui: &mut Ui, text: &str) {
    let font = appearance::heading_vi(20.0);
    ui.label(RichText::new(text).font(font).color(GOLD));
}

/// What a stash is called on the page. The game lets a player leave the name empty.
pub fn stash_name(name: &str) -> &str {
    if name.trim().is_empty() {
        "(không tên)"
    } else {
        name
    }
}

fn text_line(ui: &mut Ui, orbs: Orbs, height: f32, text: &str, ink: Ink) {
    line(ui, height, |ui| orbs.write(ui, text, ink));
}

/// The height of the box with the total when it carries this many notes.
pub fn total_height(notes: usize) -> f32 {
    2.0 * INSIDE.y + TITLE + AMOUNT + CHANGE + NOTE * (1 + notes) as f32
}

/// What is missing. True marks the stashes that vanished since the refresh before.
pub fn notes(now: &Snapshot, before: Option<&Snapshot>, unit: Unit) -> Vec<(String, bool)> {
    let mut notes = Vec::new();
    if now.missing > 0 {
        notes.push((format!("Thiếu {} món", now.missing), false));
    }
    if let Some(before) = before {
        let gone = vanished(&now.list, &before.list);
        if !gone.is_empty() {
            let lines = before.list.iter();
            let worth: f64 = lines
                .filter(|line| gone.contains(&line.stash.as_str()))
                .filter_map(Line::value)
                .sum();
            let worth = amount(worth, before.chaos_per_divine, unit);
            let names: Vec<&str> = gone.into_iter().map(stash_name).collect();
            notes.push((format!("{} {worth}", names.join(", ")), true));
        }
    }
    notes
}

/// An amount with the sign of its orb.
pub fn amount(divine: f64, chaos_per_divine: f64, unit: Unit) -> String {
    let value = number(unit.convert(divine, chaos_per_divine));
    format!("{value} {}", unit.sign())
}

pub fn total_box(
    ui: &mut Ui,
    now: Option<&Snapshot>,
    before: Option<&Snapshot>,
    unit: Unit,
    orbs: Orbs,
) {
    line(ui, TITLE, |ui| title(ui, "Tổng giá trị"));
    let priced = now.filter(|now| now.chaos_per_divine > 0.0);
    let worth = |of: &Snapshot| amount(total(&of.list), of.chaos_per_divine, unit);
    line(ui, AMOUNT, |ui| {
        let text = priced.map_or_else(|| UNKNOWN.to_owned(), worth);
        as_large_as_fits(ui, orbs, &text, 27.0);
    });
    match (priced, before) {
        (Some(now), Some(before)) => {
            let value = |of: &Snapshot| unit.convert(total(&of.list), of.chaos_per_divine);
            let (now, then) = (value(now), value(before));
            let color = match difference(now, then) {
                more if more > 0.0 => GREEN,
                less if less < 0.0 => RED,
                _ => MUTED,
            };
            text_line(ui, orbs, CHANGE, &change(now, then), Ink { color, ..BODY });
            let time = local_time(before.finished_at);
            let text = format!("Lần trước {} · {time}", worth(before));
            text_line(ui, orbs, NOTE, &text, SMALL);
        }
        (Some(_), None) => text_line(ui, orbs, NOTE, "Chưa có lần trước để so sánh", SMALL),
        (None, _) => {}
    }
    for (text, gone) in now.map_or_else(Vec::new, |now| notes(now, before, unit)) {
        let ink = if gone { faded(SMALL) } else { SMALL };
        text_line(ui, orbs, NOTE, &text, ink);
    }
}

/// For what is no longer there.
pub fn faded(ink: Ink) -> Ink {
    Ink {
        color: FADED,
        struck: true,
        ..ink
    }
}

/// A sum is worth nothing with its last digits cut off, so a long one is written smaller.
fn as_large_as_fits(ui: &mut Ui, orbs: Orbs, text: &str, size: f32) {
    let width = orbs.width(ui, text, Ink { size, ..BODY });
    let size = (size * ui.available_width() / width).floor().min(size);
    orbs.write(ui, text, Ink { size, ..BODY });
}

/// The total after every refresh, each at its own exchange rate.
pub fn chart_box(ui: &mut Ui, history: &[Point], unit: Unit, orbs: Orbs) {
    line(ui, TITLE, |ui| title(ui, "Biểu đồ"));
    let [first, .., last] = history else {
        let text = "Cần ít nhất 2 lần tải để vẽ biểu đồ";
        text_line(ui, orbs, NOTE, text, SMALL);
        return;
    };
    let (first, last) = (first.finished_at, last.finished_at);
    let one_day = midnight(first) == midnight(last);
    let points: Vec<[f64; 2]> = history
        .iter()
        .map(|point| {
            let worth = unit.convert(point.total_divine, point.chaos_per_divine);
            [point.finished_at as f64, worth]
        })
        .collect();
    let amounts = || points.iter().map(|[_, amount]| *amount);
    let (lowest, highest) = (
        amounts().fold(f64::INFINITY, f64::min),
        amounts().fold(f64::NEG_INFINITY, f64::max),
    );
    let axis = |hints: AxisHints<'static>| {
        hints
            .tick_label_color(MUTED)
            .tick_label_font(FontId::proportional(12.0))
    };
    let times = AxisHints::new_x()
        .label_spacing(Rangef::new(30.0, 40.0))
        .formatter(move |mark, _| {
            let (day, hour) = day_and_hour(mark.value as i64);
            if one_day { hour } else { day }
        });
    let amounts = AxisHints::new_y()
        .label_spacing(Rangef::new(15.0, 22.0))
        .formatter(|mark, _| number(mark.value));
    let under_pointer = Cell::new(None);
    // Without dragging and zooming the wheel keeps scrolling the page.
    let plot = Plot::new("history")
        .height(ui.available_height())
        .sense(Sense::hover())
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_axis_zoom_drag(false)
        .allow_double_click_reset(false)
        .show_crosshair(false)
        .grid_color(LINE)
        .custom_x_axes(vec![axis(times)])
        .custom_y_axes(vec![axis(amounts)])
        .x_grid_spacer(move |_| time_marks(first, last, one_day))
        .y_grid_spacer(move |input| amount_marks(lowest, highest, input.bounds))
        .label_formatter(|hover| {
            // The plot can only write text, so the label with the orb is drawn below.
            if let HoverPosition::NearDataPoint { position, .. } = hover {
                under_pointer.set(Some(*position));
            }
            None
        })
        .show(ui, |plot| {
            plot.line(egui_plot::Line::new("", PlotPoints::from(points.clone())).color(GOLD));
            if points.len() <= MOST_DOTS {
                plot.points(Points::new("", points).radius(3.0).color(GOLD));
            }
        })
        .response;
    if let Some(point) = under_pointer.get() {
        let (ctx, layer, id) = (plot.ctx.clone(), plot.layer_id, plot.id);
        let label = Tooltip::always_open(ctx, layer, id, PopupAnchor::Pointer);
        label.gap(12.0).show(|ui| {
            ui.label(local_time(point.x as i64));
            let worth = format!("{} {}", number(point.y), unit.sign());
            ui.horizontal(|ui| orbs.write(ui, &worth, BODY));
        });
    }
}

const MINUTE: f64 = 60_000.0;
const DAY: f64 = 1_440.0 * MINUTE;
/// More would cover the line. Hovering finds the refreshes without them too.
const MOST_DOTS: usize = 60;

/// A round number that puts up to four marks into `span`.
fn round_step(span: f64) -> f64 {
    let least = (span / 4.0).max(1e-9);
    let power = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 2.5, 5.0]
        .map(|digit| digit * power)
        .into_iter()
        .find(|step| *step >= least)
        .unwrap_or(10.0 * power)
}

/// Even times of the clock while everything happened within one day, and whole days otherwise.
fn time_step(span: f64, one_day: bool) -> f64 {
    let (unit, steps) = if one_day {
        (MINUTE, [1.0, 5.0, 10.0, 30.0, 60.0, 180.0, 360.0, 720.0])
    } else {
        (DAY, [1.0, 2.0, 7.0, 14.0, 30.0, 90.0, 180.0, 365.0])
    };
    let least = span / 3.0;
    steps
        .map(|step| step * unit)
        .into_iter()
        .find(|step| *step >= least)
        .unwrap_or(least)
}

/// Up to four marks between the lowest and the highest amount, and at least two if possible.
fn amount_marks(lowest: f64, highest: f64, bounds: (f64, f64)) -> Vec<GridMark> {
    let step = round_step(bounds.1 - bounds.0);
    let marks = marks_between((lowest, highest), step, 0.0);
    if marks.len() < 2 {
        marks_between(bounds, step, 0.0)
    } else {
        marks
    }
}

/// Up to three marks between the first and the last refresh.
fn time_marks(first: i64, last: i64, one_day: bool) -> Vec<GridMark> {
    let (from, to) = (first as f64, last as f64);
    let step = time_step(to - from, one_day);
    marks_between((from, to), step, midnight(first) as f64)
}

/// Every mark within the bounds, counted from `start`.
fn marks_between((from, to): (f64, f64), step_size: f64, start: f64) -> Vec<GridMark> {
    let first = ((from - start) / step_size).ceil() as i64;
    let last = ((to - start) / step_size).floor() as i64;
    (first..=last)
        .map(|index| GridMark {
            value: start + index as f64 * step_size,
            step_size,
        })
        .collect()
}

/// Shows the exchange rate and returns the unit the player wants everything in.
pub fn rate_box(ui: &mut Ui, chaos_per_divine: f64, unit: Unit, orbs: Orbs) -> Unit {
    let mut wanted = unit;
    line(ui, TITLE, |ui| {
        title(ui, "Tỷ giá");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().button_padding.y = 3.0;
            for choice in [Unit::Chaos, Unit::Divine] {
                let (chosen, name) = (choice == unit, choice.label());
                let button = match orbs.picture(choice) {
                    Some(picture) => {
                        let size = Vec2::splat(20.0);
                        let picture = Image::from_texture(picture).fit_to_exact_size(size);
                        Button::selectable(chosen, picture.alt_text(name))
                    }
                    None => Button::selectable(chosen, name),
                };
                let button = ui.add(button.min_size(vec2(44.0, 26.0)));
                if button.on_hover_text(name).clicked() {
                    wanted = choice;
                }
            }
        });
    });
    let known = |rate: f64| {
        if chaos_per_divine > 0.0 {
            number(rate)
        } else {
            UNKNOWN.into()
        }
    };
    let (divine, chaos) = (Unit::Divine.sign(), Unit::Chaos.sign());
    let text = format!("1 {divine} = {} {chaos}", known(chaos_per_divine));
    text_line(ui, orbs, 22.0, &text, BODY);
    let text = format!("1 {chaos} = {} {divine}", known(1.0 / chaos_per_divine));
    text_line(ui, orbs, 18.0, &text, SMALL);
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_of_the_chart_are_round_and_few() {
        for (span, step) in [(82.0, 25.0), (33.0, 10.0), (0.02, 0.005), (150.0, 50.0)] {
            assert!((round_step(span) / step - 1.0).abs() < 1e-9, "{span}");
        }
        let marks = marks_between((393.0, 427.0), 10.0, 0.0);
        let values: Vec<f64> = marks.iter().map(|mark| mark.value).collect();
        assert_eq!(values, [400.0, 410.0, 420.0]);
    }

    #[test]
    fn amounts_are_marked_within_the_data_unless_too_few_fit() {
        let marks = |lowest, highest, bounds| {
            let marks = amount_marks(lowest, highest, bounds);
            marks.iter().map(|mark| mark.value).collect::<Vec<_>>()
        };
        let climbing = marks(799.0, 858.0, (796.0, 861.0));
        assert_eq!(climbing, [800.0, 820.0, 840.0]);
        let too_few = marks(9_560.0, 10_486.0, (9_514.0, 10_532.0));
        assert_eq!(too_few, [10_000.0, 10_500.0]);
        assert_eq!(marks(48.3, 48.3, (47.8, 48.8)), [48.0, 48.25, 48.5, 48.75]);
    }

    #[test]
    fn time_marks_fall_on_even_hours_or_on_midnights() {
        let (hour, day) = (3_600_000.0, 86_400_000.0);
        assert_eq!(time_step(7.0 * hour, true), 3.0 * hour);
        assert_eq!(time_step(20.0 * 60_000.0, true), 10.0 * 60_000.0);
        assert_eq!(time_step(20.0 * 60_000.0, false), day);
        assert_eq!(time_step(10.0 * day, false), 7.0 * day);
        assert!(time_step(4_000.0 * day, false) >= 4_000.0 * day / 4.0);
    }

    #[test]
    fn no_mark_lies_before_the_first_or_after_the_last_refresh() {
        let (hour, start) = (3_600_000, midnight(1_766_400_000_000));
        let marks = time_marks(start + hour, start + 71 * hour, false);
        let after = |mark: &GridMark| (mark.value as i64 - start) / hour;
        assert_eq!(marks.iter().map(after).collect::<Vec<_>>(), [24, 48]);
    }
}
