//! Where the five boxes of the page go.

use eframe::egui::{Rect, pos2, vec2};

/// Between two boxes.
pub const GAP: f32 = 8.0;
/// The bar above the boxes, which does not scroll with them.
pub const BAR: f32 = 76.0;
/// One line of either list.
pub const ROW: f32 = 28.0;
/// The box with the exchange rate.
pub const RATE: f32 = 92.0;

/// So much of the box below the first four stays in view, enough to read its title.
const PEEK: f32 = 44.0;
const SHORTEST: f32 = 420.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bento {
    pub total: Rect,
    pub chart: Rect,
    pub rate: Rect,
    pub list: Rect,
    pub sale: Rect,
}

/// `area` is what can be seen below the bar. `total` and `sale` are the heights those two boxes
/// need. The chart takes what is left of its column.
pub fn bento(area: Rect, total: f32, sale: f32) -> Bento {
    let width = (area.width() * 0.33).clamp(300.0, 420.0);
    let bottom = area.top() + (area.height() - PEEK).max(SHORTEST);
    let in_column =
        |top, bottom| Rect::from_min_max(pos2(area.left(), top), pos2(area.left() + width, bottom));
    let total = in_column(area.top(), area.top() + total);
    let rate = in_column(bottom - RATE, bottom);
    let chart = in_column(total.bottom() + GAP, rate.top() - GAP);
    let list = Rect::from_min_max(
        pos2(total.right() + GAP, area.top()),
        pos2(area.right(), bottom),
    );
    let sale = Rect::from_min_size(pos2(area.left(), bottom + GAP), vec2(area.width(), sale));
    Bento {
        total,
        chart,
        rate,
        list,
        sale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_first_screen_shows_four_boxes_and_the_title_of_the_fifth() {
        for (width, height, left, group) in [
            (920.0, 600.0, 300.0, 420.0),
            (1040.0, 700.0, 332.64, 436.0),
            (1500.0, 950.0, 420.0, 686.0),
        ] {
            let area = Rect::from_min_max(pos2(16.0, 204.0), pos2(width - 16.0, height - 16.0));
            let at = bento(area, 142.0, 200.0);
            assert!((at.total.width() - left).abs() < 0.1 && at.total.width() == at.chart.width());
            assert_eq!(
                (at.list.height(), at.rate.bottom()),
                (group, at.list.bottom())
            );
            assert_eq!(
                (
                    at.chart.top() - at.total.bottom(),
                    at.rate.top() - at.chart.bottom(),
                    at.list.left() - at.total.right()
                ),
                (8.0, 8.0, 8.0)
            );
            assert_eq!(
                (at.sale.top(), at.sale.width()),
                (at.list.bottom() + 8.0, area.width())
            );
            assert!(at.chart.height() >= 170.0);
        }
    }
}
