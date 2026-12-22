//! Turns the items of a stash into the lines and totals the page shows.

use super::prices::PriceTable;
use super::*;

/// One line of either list. Money in Divine Orbs.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub stash: String,
    pub name: String,
    pub base: String,
    pub rarity: Rarity,
    pub quantity: u32,
    /// The market price of one, or the asking price of gear on sale. None when unknown.
    pub unit: Option<f64>,
    /// The price is the cheapest of several versions that fit.
    pub approximate: bool,
    /// The price as the player set it. Only for gear on sale.
    pub ask: Option<Ask>,
    pub icon_url: String,
}

impl Line {
    pub fn title(&self) -> String {
        if self.base.is_empty() {
            self.name.clone()
        } else {
            format!("{} {}", self.name, self.base)
        }
    }

    pub fn value(&self) -> Option<f64> {
        self.unit.map(|unit| unit * f64::from(self.quantity))
    }
}

/// The result of one refresh, with the rates of that moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub id: i64,
    pub finished_at: i64,
    pub priced_at: i64,
    pub chaos_per_divine: f64,
    pub missing: u32,
    pub list: Vec<Line>,
    pub sale: Vec<Line>,
}

pub fn total(lines: &[Line]) -> f64 {
    lines.iter().filter_map(Line::value).sum()
}

pub fn unpriced(lines: &[Line]) -> usize {
    lines.iter().filter(|line| line.unit.is_none()).count()
}

/// Gear goes to the sale list when it has an asking price and nowhere otherwise. Everything
/// else is listed at market price, equal items of one stash on one line.
pub fn appraise(read: &StashRead, prices: &PriceTable, now: i64) -> Snapshot {
    let mut snapshot = Snapshot {
        finished_at: now,
        priced_at: prices.fetched_at,
        chaos_per_divine: prices.chaos_per_divine(),
        missing: read.missing,
        ..Snapshot::default()
    };
    for item in &read.items {
        let line = Line {
            stash: item.stash.clone(),
            name: item.name.clone(),
            base: item.base.clone(),
            rarity: item.rarity,
            quantity: item.quantity,
            unit: None,
            approximate: false,
            ask: None,
            icon_url: String::new(),
        };
        if item.rarity.is_gear() {
            if let Some(ask) = &item.ask {
                snapshot.sale.push(Line {
                    unit: prices
                        .currency(&ask.currency)
                        .map(|divine| divine * ask.amount),
                    ask: Some(ask.clone()),
                    ..line
                });
            }
        } else {
            add(&mut snapshot.list, at_market_price(line, item, prices));
        }
    }
    snapshot
}

fn at_market_price(line: Line, item: &StashItem, prices: &PriceTable) -> Line {
    let price = if item.rarity == Rarity::Unique {
        prices.unique(&item.name, &item.base, item.corrupted)
    } else {
        prices.stackable(&item.name).map(|entry| (entry, false))
    };
    match price {
        Some((entry, approximate)) => Line {
            unit: Some(entry.divine),
            approximate,
            icon_url: entry.icon_url.clone(),
            ..line
        },
        None => line,
    }
}

fn add(list: &mut Vec<Line>, line: Line) {
    let same = list.iter_mut().find(|known| {
        known.stash == line.stash
            && known.name == line.name
            && known.base == line.base
            && known.unit == line.unit
            && known.approximate == line.approximate
    });
    match same {
        Some(known) => known.quantity = known.quantity.saturating_add(line.quantity),
        None => list.push(line),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::fake::*;

    fn item(stash: &str, name: &str, base: &str, rarity: Rarity, quantity: u32) -> StashItem {
        StashItem {
            id: String::new(),
            stash: stash.into(),
            name: name.into(),
            base: base.into(),
            rarity,
            corrupted: false,
            quantity,
            ask: None,
        }
    }

    fn asked(stash: &str, amount: f64, code: &str) -> StashItem {
        StashItem {
            ask: Some(Ask {
                amount,
                currency: code.into(),
            }),
            ..item(stash, "Kraken Spiral", "Stellar Amulet", Rarity::Rare, 1)
        }
    }

    #[test]
    fn the_list_adds_up_to_the_example_in_the_spec() {
        let items = vec![
            item("Currency", "Divine Orb", "", Rarity::Other, 40),
            item("Currency", "Chaos Orb", "", Rarity::Other, 120),
            item("Currency", "Exalted Orb", "", Rarity::Other, 900),
            item("Currency", "Divine Orb", "", Rarity::Other, 8),
            item("Quad 1", "Headhunter", "Heavy Belt", Rarity::Unique, 1),
            item("Quad 1", "Heavy Belt", "", Rarity::Unique, 1),
            item("Quad 1", "Dread Coil", "Sapphire Ring", Rarity::Rare, 1),
            item("Dump", "Divine Orb", "", Rarity::Other, 1),
        ];
        let shown = appraise(
            &StashRead {
                items,
                found: 8,
                missing: 2,
            },
            &prices(),
            7_000,
        );
        let lines: Vec<_> = shown
            .list
            .iter()
            .map(|l| (l.stash.as_str(), l.title(), l.quantity))
            .collect();
        assert_eq!(
            lines,
            [
                ("Currency", "Divine Orb".into(), 48),
                ("Currency", "Chaos Orb".into(), 120),
                ("Currency", "Exalted Orb".into(), 900),
                ("Quad 1", "Headhunter Heavy Belt".into(), 1),
                ("Quad 1", "Heavy Belt".into(), 1),
                ("Dump", "Divine Orb".into(), 1),
            ],
            "rares outside a Merchant's Tab are hidden, the same item in two stashes is two lines"
        );
        assert!((total(&shown.list[..3]) - 55.878).abs() < 0.001);
        assert_eq!(
            (
                shown.list[3].value(),
                shown.list[4].value(),
                unpriced(&shown.list)
            ),
            (Some(360.0), None, 1)
        );
        assert_eq!(
            (
                shown.finished_at,
                shown.priced_at,
                shown.missing,
                shown.sale.len()
            ),
            (7_000, 5_000, 2, 0)
        );
        assert!((shown.chaos_per_divine - 24.6).abs() < 1e-9);
    }

    #[test]
    fn asking_prices_convert_and_stay_out_of_the_list() {
        let items = vec![
            asked("Shop 1", 12.0, "divine"),
            asked("Shop 1", 5.0, "divine"),
            asked("Shop 1", 40.0, "exalted"),
            asked("Shop 2", 10.0, "chaos"),
            asked("Shop 2", 3.0, "mystery"),
        ];
        let shown = appraise(
            &StashRead {
                items,
                found: 5,
                missing: 0,
            },
            &prices(),
            0,
        );
        assert_eq!(
            (shown.list.len(), shown.sale.len(), unpriced(&shown.sale)),
            (0, 5, 1)
        );
        assert!(
            (total(&shown.sale[..3]) - 17.133).abs() < 0.001
                && (total(&shown.sale) - 17.5398).abs() < 0.001
        );
    }
}
