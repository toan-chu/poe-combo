//! The two lists of the page: what the stash holds, and what is on sale.

use super::boxes::{INSIDE, SUNK, TITLE, UNKNOWN, amount, faded, stash_name, title};
use super::layout::ROW;
use super::orbs::{BODY, Ink, Orbs};
use super::rows::{Column, Row, Rows, Sort, rows};
use super::text::{Unit, number};
use super::value::Line;
use super::*;
use crate::appearance::{GOLD, MUTED, TEXT};
use crate::soft::{self, line};
use eframe::egui::{
    Align, Color32, CursorIcon, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder,
    Vec2, load::SizedTexture, pos2, vec2,
};
use std::collections::{HashMap, HashSet};

/// The titles of the columns.
const HEAD: f32 = 28.0;
/// Keeps the numbers clear of the scroll bar.
const EDGE: f32 = 16.0;
const INDENT: f32 = 6.0;
const ICON: f32 = 22.0;
/// With more rows than this the items on sale scroll within their box.
const MOST_ON_SALE: usize = 12;
/// A column of numbers.
struct Numbers {
    title: &'static str,
    width: f32,
    /// Has the picture of the orb beside its title.
    money: bool,
    /// None where different currencies stand below each other, which no order would suit.
    sort: Option<Column>,
}

/// From the right to the left. The names take the rest.
const LISTED: [Numbers; 3] = [
    Numbers {
        title: "Tổng giá",
        width: 120.0,
        money: true,
        sort: Some(Column::Value),
    },
    Numbers {
        title: "Đơn giá",
        width: 100.0,
        money: true,
        sort: Some(Column::Unit),
    },
    Numbers {
        title: "SL",
        width: 60.0,
        money: false,
        sort: Some(Column::Quantity),
    },
];
const ON_SALE: [Numbers; 2] = [
    Numbers {
        title: "Quy đổi",
        width: 120.0,
        money: true,
        sort: Some(Column::Value),
    },
    Numbers {
        title: "Giá treo",
        width: 240.0,
        money: false,
        sort: None,
    },
];

/// The colors the game gives to names.
pub fn color(rarity: Rarity) -> Color32 {
    match rarity {
        Rarity::Normal => Color32::from_rgb(0xC8, 0xC8, 0xC8),
        Rarity::Magic => Color32::from_rgb(0x88, 0x88, 0xFF),
        Rarity::Rare => Color32::from_rgb(0xFF, 0xFF, 0x77),
        Rarity::Unique => Color32::from_rgb(0xAF, 0x60, 0x25),
        Rarity::Other => TEXT,
    }
}

/// The height the box with the items on sale needs for this many rows.
pub fn sale_height(rows: usize) -> f32 {
    let titled = 2.0 * (INSIDE.y + SUNK.y) + TITLE;
    if rows == 0 {
        titled + 30.0
    } else {
        titled + HEAD + 10.0 + ROW * rows.min(MOST_ON_SALE) as f32
    }
}

/// What a list shows, and how.
pub struct Table<'a> {
    pub now: &'a [Line],
    pub before: &'a [Line],
    pub collapsed: &'a HashSet<String>,
    pub search: &'a str,
    pub sort: Sort,
    pub unit: Unit,
    /// Chaos Orbs for one Divine Orb, 0 when unknown.
    pub rate: f64,
    /// The same at the refresh before, for the stashes that vanished since.
    pub old_rate: f64,
    /// The names behind the codes of asking prices.
    pub names: &'a HashMap<String, String>,
    pub icons: &'a dyn Fn(&str) -> Option<SizedTexture>,
    pub orbs: Orbs,
}

/// What the player clicked in this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clicked {
    /// The stash to fold or to open.
    pub stash: Option<String>,
    pub sort: Option<Sort>,
}

/// One row, ready to be drawn.
struct Strip<'a> {
    name: (String, Color32),
    /// In the order of the columns. The name takes the place of those left out.
    numbers: Vec<(String, Color32)>,
    /// The address of a picture. Its frame stays empty while there is none.
    icon: Option<&'a str>,
    /// The line a stash begins with, which stands above its items.
    raised: bool,
    gone: bool,
}

impl<'a> Table<'a> {
    pub fn rows(&self) -> Rows<'a> {
        rows(
            self.now,
            self.before,
            self.collapsed,
            self.search,
            self.sort,
        )
    }

    /// Currency, everything else that stacks, and uniques, at market prices.
    pub fn list(&self, ui: &mut Ui) -> Clicked {
        let view = self.rows();
        let remark = if self.searching() {
            format!("{} Món khớp · {}", view.count, self.sum(view.total))
        } else {
            format!("{} Món", view.count)
        };
        self.headline(ui, "Danh sách", &remark);
        soft::well(ui, SUNK, |ui| {
            if view.rows.is_empty() {
                return self.nothing(ui, "Chưa có món nào");
            }
            self.table(ui, &view, &LISTED, true, &|line, rate| {
                let near = if line.approximate { "≈ " } else { "" };
                let price = |divine| format!("{near}{}", self.money(divine, rate));
                let quantity = number(f64::from(line.quantity));
                vec![price(line.value()), price(line.unit), quantity]
            })
        })
    }

    /// Gear in a Merchant's Tab, at the prices the player asks for it.
    pub fn sale(&self, ui: &mut Ui) -> Clicked {
        let view = self.rows();
        let mut remark = String::new();
        if view.count > 0 {
            let what = if self.searching() {
                "Món khớp"
            } else {
                "Món"
            };
            remark = format!("Tổng {} · {} {what}", self.sum(view.total), view.count);
        }
        self.headline(ui, "Đang treo bán · Merchant's Tab", &remark);
        soft::well(ui, SUNK, |ui| {
            if view.rows.is_empty() {
                return self.nothing(ui, "Chưa treo món nào trong Merchant's Tab");
            }
            self.table(ui, &view, &ON_SALE, false, &|line, rate| {
                let ask = line.ask.as_ref().map_or_else(String::new, |ask| {
                    let amount = number(ask.amount);
                    match Unit::of_code(&ask.currency) {
                        Some(orb) => format!("{amount} {}", orb.sign()),
                        None => {
                            let name = self.names.get(&ask.currency).unwrap_or(&ask.currency);
                            format!("{amount} {name}")
                        }
                    }
                });
                vec![self.money(line.unit, rate), ask]
            })
        })
    }

    fn searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    fn money(&self, divine: Option<f64>, rate: f64) -> String {
        match divine {
            Some(divine) if rate > 0.0 => number(self.unit.convert(divine, rate)),
            _ => UNKNOWN.into(),
        }
    }

    fn sum(&self, divine: f64) -> String {
        if self.rate > 0.0 {
            amount(divine, self.rate, self.unit)
        } else {
            UNKNOWN.into()
        }
    }

    fn nothing(&self, ui: &mut Ui, otherwise: &str) -> Clicked {
        let text = if self.searching() {
            "Không có món nào khớp"
        } else {
            otherwise
        };
        ui.label(RichText::new(text).color(MUTED));
        Clicked::default()
    }

    /// `numbers` are those of one item, given the exchange rate of its refresh.
    fn table(
        &self,
        ui: &mut Ui,
        view: &Rows,
        columns: &[Numbers],
        with_icons: bool,
        numbers: &dyn Fn(&Line, f64) -> Vec<String>,
    ) -> Clicked {
        let mut clicked = Clicked {
            sort: self.head(ui, columns),
            stash: None,
        };
        // Draws only what is in view, so thousands of rows do no harm.
        let area = ScrollArea::vertical().id_salt("rows").auto_shrink(false);
        area.show_rows(ui, ROW, view.rows.len(), |ui, in_view| {
            for row in &view.rows[in_view] {
                let (strip, stash) = match *row {
                    Row::Item { line, gone } => {
                        let numbers = numbers(line, self.rate_when(gone)).into_iter();
                        let strip = Strip {
                            name: (line.title(), color(line.rarity)),
                            numbers: numbers.map(|text| (text, TEXT)).collect(),
                            icon: with_icons.then_some(&line.icon_url),
                            raised: false,
                            gone,
                        };
                        (strip, None)
                    }
                    Row::Stash {
                        name,
                        count,
                        total,
                        open,
                        gone,
                    } => {
                        let arrow = if open { '▼' } else { '▶' };
                        let total = self.money(Some(total), self.rate_when(gone));
                        let strip = Strip {
                            name: (format!("{arrow} {}", stash_name(name)), GOLD),
                            numbers: vec![(total, TEXT), (format!("{count} Món"), MUTED)],
                            icon: None,
                            raised: true,
                            gone,
                        };
                        // A search keeps every stash open, and a vanished one always is.
                        let foldable = !gone && !self.searching();
                        (strip, foldable.then_some(name))
                    }
                };
                let sense = if stash.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let size = vec2(ui.available_width(), ROW);
                let (place, response) = ui.allocate_exact_size(size, sense);
                self.draw(ui, place, columns, strip);
                if let Some(stash) = stash
                    && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
                {
                    clicked.stash = Some(stash.to_owned());
                }
            }
        });
        clicked
    }

    fn rate_when(&self, gone: bool) -> f64 {
        if gone { self.old_rate } else { self.rate }
    }

    fn draw(&self, ui: &mut Ui, place: Rect, columns: &[Numbers], strip: Strip) {
        if strip.raised {
            ui.painter()
                .add(soft::strip_shape(place.shrink2(vec2(0.0, 1.0))));
        }
        let ink = |color| {
            let ink = Ink { color, ..BODY };
            if strip.gone { faded(ink) } else { ink }
        };
        let mut left = place.left() + INDENT;
        if let Some(url) = strip.icon {
            self.icon(ui, pos2(left, place.center().y), url, strip.gone);
            left += ICON + 10.0;
        }
        let (names, cells) = split(place, &columns[..strip.numbers.len()]);
        let (name, color) = strip.name;
        self.write(ui, names.with_min_x(left), Align::Min, &name, ink(color));
        for (cell, (number, color)) in cells.into_iter().zip(strip.numbers) {
            self.write(ui, cell, Align::Max, &number, ink(color));
        }
    }

    fn icon(&self, ui: &Ui, left: Pos2, url: &str, gone: bool) {
        let frame = Rect::from_min_size(left - vec2(0.0, ICON / 2.0), Vec2::splat(ICON));
        ui.painter().add(soft::well_shape(frame, 6.0));
        if let Some(icon) = (self.icons)(url) {
            let size = icon.size * ((ICON - 2.0) / icon.size.max_elem());
            let place = Rect::from_center_size(frame.center(), size);
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let tint = Color32::from_white_alpha(if gone { 90 } else { 255 });
            ui.painter().image(icon.id, place, whole, tint);
        }
    }

    /// The titles of the columns. Returns the new order when the player clicked one.
    fn head(&self, ui: &mut Ui, columns: &[Numbers]) -> Option<Sort> {
        let size = vec2(ui.available_width(), HEAD);
        let (place, _) = ui.allocate_exact_size(size, Sense::hover());
        let (names, cells) = split(place, columns);
        let mut wanted = None;
        if self.column(ui, names, Align::Min, "Vật phẩm", None, Some(Column::Name)) {
            wanted = Some(Column::Name);
        }
        for (cell, column) in cells.into_iter().zip(columns) {
            let unit = column.money.then_some(self.unit);
            if self.column(ui, cell, Align::Max, column.title, unit, column.sort) {
                wanted = column.sort;
            }
        }
        // The same column again turns its order around. Names begin with A, numbers with the
        // largest.
        wanted.map(|column| Sort {
            column,
            descending: if column == self.sort.column {
                !self.sort.descending
            } else {
                column != Column::Name
            },
        })
    }

    /// One column title, with the unit once its picture is there. True when the player clicked it
    /// to sort.
    fn column(
        &self,
        ui: &mut Ui,
        place: Rect,
        align: Align,
        title: &str,
        unit: Option<Unit>,
        sort: Option<Column>,
    ) -> bool {
        let arrow = match sort {
            Some(column) if column == self.sort.column && self.sort.descending => " ▼",
            Some(column) if column == self.sort.column => " ▲",
            _ => "",
        };
        // Its name would not fit here, and the boxes on the left tell it as well.
        let unit = unit.filter(|unit| self.orbs.picture(*unit).is_some());
        let unit = unit.map_or_else(String::new, |unit| format!(" {}", unit.sign()));
        let ink = Ink {
            color: MUTED,
            ..BODY
        };
        self.write(ui, place, align, &format!("{title}{unit}{arrow}"), ink);
        sort.is_some()
            && ui
                .interact(place, ui.scope_id().with(title), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
    }

    /// The title of a box, and a remark in its other corner.
    fn headline(&self, ui: &mut Ui, name: &str, remark: &str) {
        let ink = Ink {
            color: MUTED,
            ..BODY
        };
        line(ui, TITLE, |ui| {
            title(ui, name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.orbs.write(ui, remark, ink);
            });
        });
    }

    /// Text in the middle of its place.
    fn write(&self, ui: &mut Ui, place: Rect, align: Align, text: &str, ink: Ink) {
        let layout = if align == Align::Max {
            Layout::right_to_left(Align::Center)
        } else {
            Layout::left_to_right(Align::Center)
        };
        let inside = UiBuilder::new().max_rect(place).layout(layout);
        self.orbs.write(&mut ui.new_child(inside), text, ink);
    }
}

/// The place for the names, and one for each column of numbers.
fn split(row: Rect, columns: &[Numbers]) -> (Rect, Vec<Rect>) {
    let mut rest = row.with_max_x(row.right() - EDGE);
    let cells = columns.iter().map(|column| {
        let (left, cell) = rest.split_left_right_at_x(rest.right() - column.width);
        rest = left;
        cell
    });
    let cells = cells.collect();
    (rest, cells)
}
