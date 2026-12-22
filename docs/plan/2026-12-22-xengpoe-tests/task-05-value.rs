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
