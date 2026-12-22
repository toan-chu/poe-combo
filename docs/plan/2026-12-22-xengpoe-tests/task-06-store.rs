use super::*;
use crate::xeng::fake::*;
use std::path::{Path, PathBuf};

fn temporary(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("xeng-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder.join("PoECombo").join("xengpoe.db")
}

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
        icon_url: format!("https://assets.poe.ninja/{name}.webp"),
    }
}

fn snapshot(finished_at: i64, list: Vec<Line>) -> Snapshot {
    let ask = Some(Ask {
        amount: 10.0,
        currency: "chaos".into(),
    });
    let sale = Line {
        rarity: Rarity::Magic,
        icon_url: String::new(),
        ask,
        ..line("Shop", "Glowing", 1, None)
    };
    Snapshot {
        id: 0,
        finished_at,
        priced_at: 1_000,
        chaos_per_divine: 24.6,
        missing: 1,
        list,
        sale: vec![sale],
    }
}

#[test]
fn a_snapshot_survives_a_restart() {
    let file = temporary("restart");
    let mut store = Store::open(&file).unwrap();
    let profile = store.profile("Ten#1234", "Standard").unwrap();
    let unique = Line {
        base: "Heavy Belt".into(),
        rarity: Rarity::Unique,
        approximate: true,
        ..line("Quad", "Headhunter", 1, Some(360.0))
    };
    let mut saved = snapshot(
        9_000,
        vec![
            line("Currency", "Divine Orb", 3, Some(1.0)),
            line("Currency", "Odd", 1, None),
            unique,
        ],
    );
    saved.id = store.save_snapshot(profile.id, "trade", &saved).unwrap();
    drop(store);
    let store = Store::open(&file).unwrap();
    assert_eq!(store.profile("Ten#1234", "Standard").unwrap(), profile);
    assert_eq!(store.snapshot(profile.id, 0).unwrap(), Some(saved));
    assert_eq!(store.snapshot(profile.id, 1).unwrap(), None);
    assert_eq!(
        store.history(profile.id).unwrap(),
        [Point {
            finished_at: 9_000,
            total_divine: 363.0,
            chaos_per_divine: 24.6
        }]
    );
    drop(store);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn a_snapshot_is_saved_whole_or_not_at_all() {
    let mut store = Store::in_memory();
    let profile = store.profile("Ten#1234", "Standard").unwrap();
    let mut broken = snapshot(1_000, vec![line("Currency", "Divine Orb", 1, Some(1.0))]);
    broken.sale[0].ask = Some(Ask {
        amount: f64::NAN,
        currency: "chaos".into(),
    }); // refused by SQLite on the very last line
    assert!(matches!(
        store.save_snapshot(profile.id, "trade", &broken),
        Err(SourceError::Storage(_))
    ));
    assert!(store.history(profile.id).unwrap().is_empty());
}

#[test]
fn accounts_stay_apart_and_the_newest_is_the_last_one_saved() {
    let mut store = Store::in_memory();
    let (a, b) = (
        store.profile("A#1", "Standard").unwrap().id,
        store.profile("B#1", "Standard").unwrap().id,
    );
    store
        .save_snapshot(a, "trade", &snapshot(9_000, vec![]))
        .unwrap();
    store
        .save_snapshot(a, "trade", &snapshot(4_000, vec![]))
        .unwrap(); // the computer's clock was just set back
    assert_eq!(store.snapshot(a, 0).unwrap().unwrap().finished_at, 4_000);
    assert_eq!(store.snapshot(a, 1).unwrap().unwrap().finished_at, 9_000);
    assert_eq!(
        store
            .history(a)
            .unwrap()
            .iter()
            .map(|p| p.finished_at)
            .collect::<Vec<_>>(),
        [4_000, 9_000]
    );
    assert!(store.snapshot(b, 0).unwrap().is_none());
    store.set_collapsed(a, ListBox::List, "Quad", true).unwrap();
    let folded = |profile, which| store.collapsed(profile, which).unwrap().contains("Quad");
    assert_eq!(
        [
            folded(a, ListBox::List),
            folded(a, ListBox::Sale),
            folded(b, ListBox::List)
        ],
        [true, false, false]
    );
    store
        .set_collapsed(a, ListBox::List, "Quad", false)
        .unwrap();
    assert!(!store.collapsed(a, ListBox::List).unwrap().contains("Quad"));
}

#[test]
fn an_icon_is_wanted_until_it_is_saved() {
    let mut store = Store::in_memory();
    let profile = store.profile("A#1", "Standard").unwrap().id;
    let refresh = store
        .save_snapshot(
            profile,
            "trade",
            &snapshot(1_000, vec![line("C", "Divine Orb", 1, None)]),
        )
        .unwrap();
    let url = "https://assets.poe.ninja/Divine Orb.webp";
    assert_eq!(store.wanted_icons(refresh).unwrap(), [url]);
    store.save_icon(url, b"RIFF").unwrap();
    assert!(store.wanted_icons(refresh).unwrap().is_empty());
    assert_eq!(store.icon(url).unwrap().as_deref(), Some(&b"RIFF"[..]));
}

#[test]
fn prices_come_back_with_the_age_of_their_oldest_group() {
    let mut store = Store::in_memory();
    store
        .save_prices(
            "Standard",
            "Currency",
            Some("a1"),
            &prices().entries[..3],
            8_000,
        )
        .unwrap();
    store
        .save_prices(
            "Standard",
            "UniqueAccessories",
            None,
            &prices().entries[3..],
            3_000,
        )
        .unwrap();
    assert_eq!(
        store.prices("Standard", &["Currency"]).unwrap().fetched_at,
        8_000
    );
    let both = store
        .prices("Standard", &["Currency", "UniqueAccessories", "Runes"])
        .unwrap();
    assert_eq!(
        (both.fetched_at, both.entries.len(), both.currency("divine")),
        (3_000, 4, Some(1.0))
    );
    assert_eq!(
        store.currency_names("Standard").unwrap()["exalted"],
        "Exalted Orb"
    );
    store.touch_prices("Standard", "Currency", 9_000).unwrap();
    let state = PriceState {
        etag: Some("a1".into()),
        fetched_at: 9_000,
    };
    assert_eq!(
        store.price_state("Standard", "Currency").unwrap(),
        Some(state)
    );
    assert_eq!(store.price_state("Hardcore", "Currency").unwrap(), None);
}

#[test]
fn a_broken_file_is_an_error_and_is_left_alone() {
    let file = temporary("broken");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "not a database ".repeat(40)).unwrap();
    assert!(matches!(Store::open(&file), Err(SourceError::Storage(_))));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .starts_with("not a database")
    );
    std::fs::remove_file(file).unwrap();
    // SQLite would quietly keep everything in a temporary file.
    assert!(matches!(
        Store::open(Path::new("")),
        Err(SourceError::Storage(_))
    ));
}
