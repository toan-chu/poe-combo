//! Where the five boxes of the page go.

use eframe::egui::{Rect, pos2, vec2};

/// Between two boxes.
pub const GAP: f32 = 14.0;
/// The bar above the boxes, which does not scroll with them.
pub const BAR: f32 = 76.0;
/// One line of either list.
pub const ROW: f32 = 28.0;
/// The box with the exchange rate.
pub const RATE: f32 = 104.0;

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

/// What the bar on top holds, from the left to the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub account: Rect,
    pub search: Rect,
    pub status: Rect,
    pub button: Rect,
}

/// The search is in the middle of the page however long the texts beside it are.
pub fn bar(whole: Rect) -> Bar {
    let inside = whole.shrink2(vec2(14.0, 7.0));
    let half = (whole.width() * 0.14).round().clamp(120.0, 210.0);
    let search = Rect::from_center_size(whole.center(), vec2(2.0 * half, 34.0));
    let (rest, button) = inside.split_left_right_at_x(inside.right() - inside.height());
    Bar {
        account: inside.with_max_x(search.left() - 12.0),
        search,
        status: rest
            .with_min_x(search.right() + 12.0)
            .with_max_x(button.left() - 10.0),
        button,
    }
}

/// `area` is what can be seen below the bar. `total` and `sale` are the heights those two boxes
/// need. The chart takes what is left of its column.
pub fn bento(area: Rect, total: f32, sale: f32) -> Bento {
    let width = (area.width() * 0.33).round().clamp(300.0, 420.0);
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
    fn the_search_sits_in_the_middle_of_the_bar_between_two_texts() {
        for width in [920.0, 1040.0, 1500.0] {
            let whole = Rect::from_min_size(pos2(16.0, 120.0), vec2(width - 32.0, BAR));
            let at = bar(whole);
            assert_eq!(at.search.center(), whole.center());
            let parts = [at.account, at.search, at.status, at.button];
            for pair in parts.windows(2) {
                assert!(pair[0].right() + 8.0 <= pair[1].left(), "{width}: {pair:?}");
            }
            assert!(parts.iter().all(|part| whole.contains_rect(*part)));
            assert!(
                at.account.width() >= 270.0 && at.status.width() >= 220.0,
                "{width}"
            );
            assert!(at.button.width() == at.button.height() && at.button.height() >= 52.0);
        }
    }

    #[test]
    fn the_first_screen_shows_four_boxes_and_the_title_of_the_fifth() {
        for (width, height, left, group) in [
            (920.0, 600.0, 300.0, 420.0),
            (1040.0, 700.0, 333.0, 430.0),
            (1500.0, 950.0, 420.0, 680.0),
        ] {
            let top = 120.0 + BAR + GAP;
            let area = Rect::from_min_max(pos2(16.0, top), pos2(width - 16.0, height - 16.0));
            let at = bento(area, 135.0, 200.0);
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
                (GAP, GAP, GAP)
            );
            assert_eq!(
                (at.sale.top(), at.sale.width()),
                (at.list.bottom() + GAP, area.width())
            );
            assert!(at.chart.height() >= 150.0);
        }
    }
}
