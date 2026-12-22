//! Puts the lines of a list in the order they are shown: stash by stash, searched and sorted.

use super::value::Line;
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Quantity,
    Unit,
    Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            column: Column::Value,
            descending: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row<'a> {
    Stash {
        name: &'a str,
        count: usize,
        total: f64,
        open: bool,
        /// Was there at the refresh before, and no longer is.
        gone: bool,
    },
    Item {
        line: &'a Line,
        gone: bool,
    },
}

/// The count and the total are those of the items that match, without the vanished stashes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows<'a> {
    pub rows: Vec<Row<'a>>,
    pub count: usize,
    pub total: f64,
}

/// The rows of one list. The richest stash comes first and the vanished ones last. While there
/// is something to search for, every stash that matches is open.
pub fn rows<'a>(
    now: &'a [Line],
    before: &'a [Line],
    collapsed: &HashSet<String>,
    search: &str,
    sort: Sort,
) -> Rows<'a> {
    let search = search.trim().to_lowercase();
    let mut view = Rows::default();
    for section in sections(now.iter(), &search, sort) {
        view.count += section.lines.len();
        view.total += section.total;
        let open = !search.is_empty() || !collapsed.contains(section.name);
        section.add_to(&mut view.rows, open, false);
    }
    let gone = vanished(now, before);
    let gone = before
        .iter()
        .filter(|line| gone.contains(&line.stash.as_str()));
    for section in sections(gone, &search, sort) {
        section.add_to(&mut view.rows, true, true);
    }
    view
}

/// The stashes that were there at the refresh before and no longer are.
pub fn vanished<'a>(now: &[Line], before: &'a [Line]) -> Vec<&'a str> {
    let mut known: HashSet<&str> = now.iter().map(|line| line.stash.as_str()).collect();
    before
        .iter()
        .map(|line| line.stash.as_str())
        .filter(|stash| known.insert(stash))
        .collect()
}

struct Section<'a> {
    name: &'a str,
    /// Each with its title in lower case, to search and to sort by.
    lines: Vec<(String, &'a Line)>,
    total: f64,
}

impl<'a> Section<'a> {
    fn add_to(self, rows: &mut Vec<Row<'a>>, open: bool, gone: bool) {
        rows.push(Row::Stash {
            name: self.name,
            count: self.lines.len(),
            total: self.total,
            open,
            gone,
        });
        if open {
            let items = self.lines.into_iter();
            rows.extend(items.map(|(_, line)| Row::Item { line, gone }));
        }
    }
}

fn sections<'a>(
    lines: impl Iterator<Item = &'a Line>,
    search: &str,
    sort: Sort,
) -> Vec<Section<'a>> {
    let mut sections: Vec<Section> = Vec::new();
    for line in lines {
        let title = line.title().to_lowercase();
        if !title.contains(search) && !line.stash.to_lowercase().contains(search) {
            continue;
        }
        let known = sections
            .iter()
            .position(|section| section.name == line.stash);
        let known = known.unwrap_or_else(|| {
            sections.push(Section {
                name: &line.stash,
                lines: Vec::new(),
                total: 0.0,
            });
            sections.len() - 1
        });
        sections[known].total += line.value().unwrap_or_default();
        sections[known].lines.push((title, line));
    }
    for section in &mut sections {
        section.lines.sort_by(|a, b| in_order(a, b, sort));
    }
    sections.sort_by(|a, b| b.total.total_cmp(&a.total).then(a.name.cmp(b.name)));
    sections
}

/// Items without a price stay last whichever way the column is sorted.
fn in_order(a: &(String, &Line), b: &(String, &Line), sort: Sort) -> Ordering {
    let way = |order: Ordering| {
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    };
    let money = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => way(a.total_cmp(&b)),
        (a, b) => b.is_some().cmp(&a.is_some()),
    };
    let names = a.0.cmp(&b.0);
    match sort.column {
        Column::Name => way(names),
        Column::Quantity => way(a.1.quantity.cmp(&b.1.quantity)).then(names),
        Column::Unit => money(a.1.unit, b.1.unit).then(names),
        Column::Value => money(a.1.value(), b.1.value()).then(names),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::Rarity;
    use std::collections::HashSet;

    fn line(stash: &str, name: &str, quantity: u32, unit: Option<f64>) -> Line {
        Line {
            stash: stash.into(),
            name: name.into(),
            base: String::new(),
            rarity: Rarity::Other,
            quantity,
            unit,
            approximate: false,
            ask: None,
            icon_url: String::new(),
        }
    }

    fn example() -> Vec<Line> {
        vec![
            line("Currency", "Exalted Orb", 900, Some(1.0 / 300.0)),
            line("Currency", "Chaos Orb", 120, Some(1.0 / 24.6)),
            line("Currency", "Divine Orb", 48, Some(1.0)),
            line("Quad 1", "Heavy Belt", 1, None),
            line("Quad 1", "Kalandra's Touch", 1, Some(63.5)),
            line("Quad 1", "Eshtera's Path", 1, Some(8.9)),
        ]
    }

    /// Each row as text: `v` is an open stash, `>` a folded one, `~` one that vanished.
    fn shown(view: &Rows) -> Vec<String> {
        view.rows
            .iter()
            .map(|row| match row {
                Row::Stash {
                    name,
                    count,
                    open,
                    gone,
                    ..
                } => {
                    format!(
                        "{}{} {name} {count}",
                        if *gone { "~" } else { "" },
                        if *open { "v" } else { ">" }
                    )
                }
                Row::Item { line, .. } => line.name.clone(),
            })
            .collect()
    }

    fn folded(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn stashes_are_sections_with_the_richest_first() {
        let now = example();
        let view = rows(&now, &[], &folded(&[]), "", Sort::default());
        assert_eq!(
            shown(&view),
            [
                "v Quad 1 3",
                "Kalandra's Touch",
                "Eshtera's Path",
                "Heavy Belt",
                "v Currency 3",
                "Divine Orb",
                "Chaos Orb",
                "Exalted Orb",
            ]
        );
        assert_eq!(view.count, 6);
        assert!((view.total - 128.278).abs() < 0.001);
    }

    #[test]
    fn a_search_opens_a_folded_stash_and_counts_only_what_matches() {
        let (now, fold) = (example(), folded(&["Currency"]));
        let view = |search| rows(&now, &[], &fold, search, Sort::default());
        assert_eq!(shown(&view(""))[4..], ["> Currency 3"]);
        assert_eq!(shown(&view(" exALTed ")), ["v Currency 1", "Exalted Orb"]);
        assert!((view("orb").total - 55.878).abs() < 0.001);
        assert_eq!(
            shown(&view("quad")).len(),
            4,
            "a stash name that matches shows the whole stash"
        );
    }

    #[test]
    fn a_stash_that_vanished_is_shown_once_and_counts_for_nothing() {
        let first = vec![
            line("Currency", "Divine Orb", 1, Some(1.0)),
            line("Dump 1", "Chaos Orb", 10, Some(0.04)),
        ];
        let second = vec![line("Currency", "Divine Orb", 1, Some(1.0))];
        let view = rows(&second, &first, &folded(&["Dump 1"]), "", Sort::default());
        assert_eq!(
            shown(&view),
            ["v Currency 1", "Divine Orb", "~v Dump 1 1", "Chaos Orb"]
        );
        assert_eq!(
            (view.count, view.total, vanished(&second, &first)),
            (1, 1.0, vec!["Dump 1"])
        );
        assert_eq!(
            rows(&second, &second, &folded(&[]), "", Sort::default())
                .rows
                .len(),
            2
        );
        assert!(
            rows(&first, &second, &folded(&[]), "", Sort::default())
                .rows
                .iter()
                .all(|row| !matches!(row, Row::Stash { gone: true, .. }))
        );
    }

    #[test]
    fn sorting_stays_inside_a_stash_and_keeps_unpriced_items_last() {
        let now = example();
        let sorted = |column, descending| {
            shown(&rows(
                &now,
                &[],
                &folded(&[]),
                "quad",
                Sort { column, descending },
            ))[1..]
                .to_vec()
        };
        assert_eq!(
            sorted(Column::Value, false),
            ["Eshtera's Path", "Kalandra's Touch", "Heavy Belt"]
        );
        assert_eq!(
            sorted(Column::Unit, true),
            ["Kalandra's Touch", "Eshtera's Path", "Heavy Belt"]
        );
        assert_eq!(
            sorted(Column::Name, false),
            ["Eshtera's Path", "Heavy Belt", "Kalandra's Touch"]
        );
    }
}
