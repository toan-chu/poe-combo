//! The change from one page to the other. The covers of the page that is left move and stretch
//! into those of the next one, while what is on them fades out and in.

use crate::soft::{self, Stage, cover_shape};
use eframe::egui::{
    Color32, Pos2, Rect, Shape, Ui,
    emath::easing,
    epaint::{ClippedShape, shape_transform::adjust_colors},
    lerp, remap_clamp,
};

/// How long the change takes, in seconds.
pub const TAKES: f32 = 0.45;
/// What was on the covers is gone after this part of the change, and what comes next begins to
/// show after that one.
const GONE: f32 = 0.3;
const COMES: f32 = 0.4;
/// The longest step within one frame. A page that takes a moment to open does not cut it short.
const STEP: f32 = 1.0 / 30.0;

#[derive(Default)]
pub struct Morph {
    change: Option<Change>,
}

struct Change {
    /// From 0 to 1.
    way: f32,
    /// The covers of the page that was left, and what was on them.
    from: Vec<Rect>,
    left: Vec<ClippedShape>,
}

impl Morph {
    /// Draws a page, or what the change from the page before has made of it so far. `leave` tells
    /// that another page follows in the next frame.
    pub fn show(&mut self, ui: &mut Ui, leave: bool, page: impl FnOnce(&mut Ui)) {
        let ctx = ui.ctx().clone();
        if let Some(change) = &mut self.change {
            change.way += ctx.input(|input| input.unstable_dt).min(STEP) / TAKES;
        }
        self.change.take_if(|change| change.way >= 1.0);

        let moving = leave || self.change.is_some();
        soft::stage(&ctx, |stage| {
            *stage = Stage {
                moving,
                covers: Vec::new(),
            }
        });
        let way = self.change.as_ref().map_or(1.0, |change| change.way);
        let layer = ui.layer_id();
        let painted = || ctx.graphics(|all| all.get(layer).map_or(0, |list| list.next_idx().0));
        let under = ui.painter().add(Shape::Noop);
        let first = painted();
        ui.scope(|ui| {
            ui.multiply_opacity(remap_clamp(way, COMES..=1.0, 0.0..=1.0));
            page(ui);
        });
        let last = painted();
        let covers = soft::stage(&ctx, |stage| std::mem::take(stage).covers);
        if !moving {
            return;
        }

        // Both pages have given up their covers. Here they are, on their way.
        let places = match &self.change {
            Some(change) => on_the_way(&change.from, &covers, easing::cubic_in_out(way)),
            None => covers.into_iter().map(|cover| (cover, 1.0)).collect(),
        };
        let shapes = places
            .iter()
            .map(|(place, strength)| faded(cover_shape(*place), *strength));
        ui.painter().set(under, Shape::Vec(shapes.collect()));
        let strength = remap_clamp(way, 0.0..=GONE, 1.0..=0.0);
        if let Some(change) = self.change.as_ref().filter(|_| strength > 0.0) {
            ctx.graphics_mut(|all| {
                let list = all.entry(layer);
                for left in &change.left {
                    list.add(left.clip_rect, faded(left.shape.clone(), strength));
                }
            });
        }
        if leave {
            let left = ctx.graphics(|all| {
                let list = all
                    .get(layer)
                    .into_iter()
                    .flat_map(|list| list.all_entries());
                list.skip(first).take(last - first).cloned().collect()
            });
            self.change = Some(Change {
                way: 0.0,
                from: places.into_iter().map(|(place, _)| place).collect(),
                left,
            });
        }
        ctx.request_repaint();
    }
}

/// A cover that goes from one place to another, and how strong it is at both.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Move {
    from: (Rect, f32),
    to: (Rect, f32),
}

fn on_the_way(from: &[Rect], to: &[Rect], way: f32) -> Vec<(Rect, f32)> {
    let between = |a: Pos2, b: Pos2| a + way * (b - a);
    let place = |a: Rect, b: Rect| Rect::from_min_max(between(a.min, b.min), between(a.max, b.max));
    moves(from, to)
        .into_iter()
        .map(|Move { from, to }| (place(from.0, to.0), lerp(from.1..=to.1, way)))
        .collect()
}

/// Every cover of the next page comes out of the one that was there before. One that splits up
/// goes to its largest part as a whole while the others appear, and one that nothing comes out of
/// disappears into the cover that takes its place.
fn moves(from: &[Rect], to: &[Rect]) -> Vec<Move> {
    let came_from: Vec<_> = to.iter().map(|place| closest(*place, from)).collect();
    let mut moves = Vec::new();
    let mut heir = vec![None; from.len()];
    for (n, whole) in from.iter().enumerate() {
        let parts: Vec<_> = (0..to.len()).filter(|t| came_from[*t] == Some(n)).collect();
        let around = around(parts.iter().map(|t| to[*t]));
        heir[n] = parts
            .iter()
            .copied()
            .max_by(|a, b| nearness(*whole, to[*a]).total_cmp(&nearness(*whole, to[*b])));
        for t in parts {
            let from = if heir[n] == Some(t) {
                (*whole, 1.0)
            } else {
                (same_part(to[t], around, *whole), 0.0)
            };
            moves.push(Move {
                from,
                to: (to[t], 1.0),
            });
        }
    }
    let goes_to: Vec<_> = (0..from.len())
        .map(|n| heir[n].or_else(|| closest(from[n], to)))
        .collect();
    for (n, place) in from.iter().enumerate().filter(|(n, _)| heir[*n].is_none()) {
        let end = goes_to[n].map_or(*place, |t| {
            let together = (0..from.len()).filter(|other| goes_to[*other] == Some(t));
            same_part(*place, around(together.map(|other| from[other])), to[t])
        });
        moves.push(Move {
            from: (*place, 1.0),
            to: (end, 0.0),
        });
    }
    if from.is_empty() {
        moves.extend(to.iter().map(|place| Move {
            from: (*place, 0.0),
            to: (*place, 1.0),
        }));
    }
    moves
}

/// The one that shares the most room with a place, or else the nearest.
fn closest(place: Rect, among: &[Rect]) -> Option<usize> {
    let near = |n: &usize| nearness(place, among[*n]);
    (0..among.len()).max_by(|a, b| near(a).total_cmp(&near(b)))
}

fn nearness(a: Rect, b: Rect) -> f32 {
    let shared = a.intersect(b);
    if shared.is_positive() {
        shared.area()
    } else {
        -a.center().distance(b.center())
    }
}

fn around(places: impl Iterator<Item = Rect>) -> Rect {
    places.fold(Rect::NOTHING, Rect::union)
}

/// The part of `target` that lies in it as `place` lies in `whole`.
fn same_part(place: Rect, whole: Rect, target: Rect) -> Rect {
    let at = |pos: Pos2| target.min + (pos - whole.min) / whole.size() * target.size();
    Rect::from_min_max(at(place.min), at(place.max))
}

fn faded(mut shape: Shape, strength: f32) -> Shape {
    if strength < 1.0 {
        adjust_colors(&mut shape, move |color| {
            if *color != Color32::PLACEHOLDER {
                *color = color.gamma_multiply(strength);
            }
        });
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn at(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(width, height))
    }

    /// The covers of both pages in a window of 1040 x 700.
    fn pages() -> [Vec<Rect>; 2] {
        let combo = vec![
            at(16.0, 124.0, 1008.0, 52.0),
            at(16.0, 190.0, 250.0, 447.0),
            at(280.0, 190.0, 365.0, 447.0),
            at(659.0, 190.0, 365.0, 447.0),
        ];
        let xeng = vec![
            at(16.0, 124.0, 1008.0, 76.0),
            at(16.0, 214.0, 333.0, 135.0),
            at(16.0, 363.0, 333.0, 159.0),
            at(16.0, 536.0, 333.0, 104.0),
            at(363.0, 214.0, 661.0, 426.0),
            at(16.0, 654.0, 1008.0, 30.0),
        ];
        [combo, xeng]
    }

    #[test]
    fn a_change_begins_as_one_page_and_ends_as_the_other() {
        let [combo, xeng] = pages();
        for (from, to) in [(&combo, &xeng), (&xeng, &combo)] {
            for (way, page) in [(0.0, from), (1.0, to)] {
                let mut shown = on_the_way(from, to, way);
                shown.retain(|(_, strength)| *strength > 0.0);
                assert_eq!(shown.len(), page.len(), "each cover once");
                for cover in page {
                    let same = |(place, strength): &(Rect, f32)| {
                        let near = place.min.distance(cover.min) + place.max.distance(cover.max);
                        *strength == 1.0 && near < 0.01
                    };
                    assert!(shown.iter().any(same), "{cover:?} at {way}");
                }
            }
        }
    }

    #[test]
    fn the_left_column_splits_into_three_and_the_list_into_both_cards() {
        let [combo, xeng] = pages();
        let part_of = |whole: Rect, moves: Vec<Move>, to: &[Rect]| {
            let inside = |step: &&Move| to.contains(&step.to.0);
            let inside = moves.iter().filter(inside);
            inside
                .filter(|step| whole.contains_rect(step.from.0))
                .count()
        };
        assert_eq!(part_of(combo[1], moves(&combo, &xeng), &xeng[1..4]), 3);
        assert_eq!(part_of(xeng[4], moves(&xeng, &combo), &combo[2..]), 2);
    }

    #[test]
    fn covers_come_out_of_nowhere_when_the_page_before_had_none() {
        let [combo, _] = pages();
        let half = combo.iter().map(|cover| (*cover, 0.5)).collect::<Vec<_>>();
        assert_eq!(on_the_way(&[], &combo, 0.5), half);
        assert_eq!(on_the_way(&combo, &[], 0.5), half);
    }
}
