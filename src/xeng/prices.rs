//! Market prices, counted in Divine Orbs.

use super::*;

/// Every known price of one league.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceTable {
    pub entries: Vec<PriceEntry>,
    /// When the oldest group in use was last confirmed.
    pub fetched_at: i64,
}

impl PriceTable {
    pub fn stackable(&self, name: &str) -> Option<&PriceEntry> {
        self.entries
            .iter()
            .find(|entry| entry.base.is_empty() && entry.name == name)
    }

    /// The cheapest version that fits, and whether that is a guess: several versions fit, or
    /// only one that is corrupted when the item is not, or the other way round.
    pub fn unique(&self, name: &str, base: &str, corrupted: bool) -> Option<(&PriceEntry, bool)> {
        let versions = || {
            self.entries
                .iter()
                .filter(|entry| !entry.base.is_empty() && entry.name == name && entry.base == base)
        };
        let exact = versions().filter(|entry| entry.corrupted == corrupted);
        let guess = exact.clone().count() != 1;
        let cheapest = |a: &&PriceEntry, b: &&PriceEntry| a.divine.total_cmp(&b.divine);
        exact
            .min_by(cheapest)
            .or_else(|| versions().min_by(cheapest))
            .map(|entry| (entry, guess))
    }

    /// What one unit of a currency is worth, by the trade site's code such as `exalted`.
    pub fn currency(&self, code: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|entry| !entry.code.is_empty() && entry.code == code)
            .map(|entry| entry.divine)
    }

    /// 0 while there is no price for Chaos Orbs.
    pub fn chaos_per_divine(&self) -> f64 {
        self.currency("chaos")
            .filter(|chaos| *chaos > 0.0)
            .map_or(0.0, |chaos| 1.0 / chaos)
    }
}

#[cfg(test)]
mod tests {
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
}
