use super::*;
use crate::xeng::fake::*;

#[test]
fn several_versions_of_a_unique_give_the_lowest_price_marked_as_near() {
    let version = |corrupted, variant: &str, divine| PriceEntry {
        corrupted,
        variant: variant.into(),
        ..entry("Grip", "Ring", "", divine)
    };
    let table = PriceTable {
        entries: vec![
            version(false, "a", 9.0),
            version(false, "b", 4.0),
            version(true, "", 2.0),
        ],
        fetched_at: 0,
    };
    let price = |table: &PriceTable, name, base, corrupted| {
        table
            .unique(name, base, corrupted)
            .map(|(e, near)| (e.divine, near))
    };
    assert_eq!(price(&table, "Grip", "Ring", false), Some((4.0, true)));
    assert_eq!(price(&table, "Grip", "Ring", true), Some((2.0, false)));
    assert_eq!(price(&table, "Grip", "Belt", false), None);
    // Only the uncorrupted version has a price: still used, but marked as near.
    assert_eq!(
        price(&prices(), "Headhunter", "Heavy Belt", true),
        Some((360.0, true))
    );
}
