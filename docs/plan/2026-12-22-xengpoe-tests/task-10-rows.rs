use super::*;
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
