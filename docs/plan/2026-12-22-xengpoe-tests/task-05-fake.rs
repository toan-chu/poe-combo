pub fn entry(name: &str, base: &str, code: &str, divine: f64) -> PriceEntry {
    PriceEntry {
        name: name.into(),
        base: base.into(),
        variant: String::new(),
        corrupted: false,
        code: code.into(),
        icon_url: format!("https://assets.poe.ninja/{name}.webp"),
        divine,
    }
}

/// 24.6 Chaos and 300 Exalted for one Divine, as in the spec's examples.
pub fn prices() -> prices::PriceTable {
    prices::PriceTable {
        entries: vec![
            entry("Divine Orb", "", "divine", 1.0),
            entry("Chaos Orb", "", "chaos", 1.0 / 24.6),
            entry("Exalted Orb", "", "exalted", 1.0 / 300.0),
            entry("Headhunter", "Heavy Belt", "", 360.0),
        ],
        fetched_at: 5_000,
    }
}
