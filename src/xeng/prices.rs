//! Market prices, counted in Divine Orbs, and where they come from: poe.ninja.

use super::http::{Http, Request, Response, encode};
use super::store::Store;
use super::*;
use serde_json::Value;
use std::collections::HashMap;

const ADDRESS: &str = "https://poe.ninja/poe2/api/economy";
const CURRENCY: &str = "Currency";

/// The groups of stackable items.
pub const EXCHANGE: [&str; 15] = [
    CURRENCY,
    "Fragments",
    "Abyss",
    "UncutGems",
    "LineageSupportGems",
    "Essences",
    "SoulCores",
    "Idols",
    "Runes",
    "Ritual",
    "Expedition",
    "Delirium",
    "Breach",
    "Verisium",
    "Forgemarks",
];

/// The groups of uniques.
pub const UNIQUES: [&str; 8] = [
    "UniqueWeapons",
    "UniqueArmours",
    "UniqueAccessories",
    "UniqueFlasks",
    "UniqueCharms",
    "UniqueJewels",
    "UniqueSanctumRelics",
    "UniqueTablets",
];

/// Prices are good for sixty minutes, even when the player presses refresh.
pub const MAX_AGE: i64 = 3_600_000;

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

pub struct NinjaPrices {
    http: Box<dyn Http>,
}

impl NinjaPrices {
    pub fn new(http: Box<dyn Http>) -> Self {
        Self { http }
    }

    /// Every league poe.ninja follows, the current one first.
    pub fn leagues(&mut self) -> Answer<Vec<String>> {
        let answer = self.get("leagues", None)?.json();
        let known = answer.as_ref().and_then(Value::as_array);
        let names: Vec<String> = known
            .into_iter()
            .flatten()
            .filter_map(|league| league["id"].as_str().map(str::to_owned))
            .collect();
        if names.is_empty() {
            return Err(SourceError::Changed("poe.ninja leagues".into()));
        }
        Ok(names)
    }

    fn get(&mut self, page: &str, etag: Option<&str>) -> Answer<Response> {
        let request = Request {
            url: format!("{ADDRESS}/{page}"),
            body: None,
            etag: etag.map(str::to_owned),
        };
        let answer = self.http.send(&request).map_err(SourceError::Offline)?;
        match answer.status {
            200 | 304 => Ok(answer),
            // A site that turns the app away would do so for every group.
            status @ (401 | 403) => Err(SourceError::Refused(status)),
            status @ (400..=428 | 430..=499) => {
                Err(SourceError::Rejected(format!("HTTP {status}")))
            }
            status => Err(SourceError::Offline(format!("HTTP {status}"))),
        }
    }
}

impl PriceSource for NinjaPrices {
    fn fetch(&mut self, league: &str, kind: &str, etag: Option<&str>) -> Answer<PriceFetch> {
        let unique = UNIQUES.contains(&kind);
        let overview = if unique {
            "stash/current/item"
        } else {
            "exchange/current"
        };
        let page = format!("{overview}/overview?league={}&type={kind}", encode(league));
        let answer = self.get(&page, etag)?;
        if answer.status == 304 {
            return Ok(PriceFetch::Unchanged);
        }
        let entries = answer.json().and_then(|overview| parse(&overview, unique));
        Ok(PriceFetch::New {
            etag: answer.header("ETag").map(str::to_owned),
            entries: entries.ok_or_else(|| SourceError::Changed(format!("poe.ninja {kind}")))?,
        })
    }
}

/// Reads one overview of poe.ninja. None when its structure is not the known one.
pub fn parse(overview: &Value, unique: bool) -> Option<Vec<PriceEntry>> {
    let core = &overview["core"];
    let rate = match core["primary"].as_str()? {
        "divine" => 1.0,
        _ => core["rates"]["divine"].as_f64()?,
    };
    let lines = overview["lines"].as_array()?;
    let entries: Vec<PriceEntry> = if unique {
        let read = |line| unique_price(line, rate);
        lines.iter().filter_map(read).collect()
    } else {
        let items = overview["items"].as_array()?.iter();
        let items: HashMap<&str, &Value> = items
            .filter_map(|item| Some((item["id"].as_str()?, item)))
            .collect();
        let read = |line: &Value| stackable_price(line, items.get(line["id"].as_str()?)?, rate);
        lines.iter().filter_map(read).collect()
    };
    // Lines nobody can read must not pass for a group without prices, which would replace those
    // of the last hour.
    (lines.is_empty() || !entries.is_empty()).then_some(entries)
}

fn unique_price(line: &Value, rate: f64) -> Option<PriceEntry> {
    Some(PriceEntry {
        name: line["name"].as_str()?.to_owned(),
        base: line["baseType"].as_str()?.to_owned(),
        variant: text(&line["variant"]),
        corrupted: line["corrupted"].as_bool().unwrap_or_default(),
        code: String::new(),
        icon_url: text(&line["icon"]),
        divine: line["primaryValue"].as_f64()? * rate,
    })
}

/// The price is in `line`, the name and the picture are in `item`.
fn stackable_price(line: &Value, item: &Value, rate: f64) -> Option<PriceEntry> {
    Some(PriceEntry {
        name: item["name"].as_str()?.to_owned(),
        base: String::new(),
        variant: String::new(),
        corrupted: false,
        code: item["id"].as_str()?.to_owned(),
        icon_url: text(&item["image"]),
        divine: line["primaryValue"].as_f64()? * rate,
    })
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// The prices of a league. Asks only for the groups older than [`MAX_AGE`], and keeps using the
/// old ones when the source does not answer.
pub fn current_prices(
    store: &mut Store,
    source: &mut dyn PriceSource,
    league: &str,
    with_uniques: bool,
    job: &Job,
) -> Answer<PriceTable> {
    let mut kinds = EXCHANGE.to_vec();
    if with_uniques {
        kinds.extend(UNIQUES);
    }
    for kind in &kinds {
        let known = store.price_state(league, kind)?;
        // A negative age means the computer's clock was set back.
        let age = known
            .as_ref()
            .map(|state| job.clock.now() - state.fetched_at);
        if age.is_some_and(|age| (0..=MAX_AGE).contains(&age)) {
            continue;
        }
        job.clock.sleep(0)?;
        (job.report)(Progress::Pricing);
        let etag = known.as_ref().and_then(|state| state.etag.as_deref());
        let error = match source.fetch(league, kind, etag) {
            Ok(PriceFetch::Unchanged) => {
                store.touch_prices(league, kind, job.clock.now())?;
                continue;
            }
            // During the first hours of a league there may be nothing to convert with.
            Ok(PriceFetch::New { entries, .. })
                if *kind == CURRENCY && !entries.iter().any(|entry| entry.code == "chaos") =>
            {
                SourceError::Changed("no price for Chaos Orb".into())
            }
            Ok(PriceFetch::New { etag, entries }) => {
                store.save_prices(league, kind, etag.as_deref(), &entries, job.clock.now())?;
                continue;
            }
            Err(error) => error,
        };
        if *kind == CURRENCY && known.is_none() {
            return Err(error);
        }
        // One group that is gone does not hold back the others. Anything else would fail again.
        if !matches!(error, SourceError::Rejected(_) | SourceError::Changed(_)) {
            break;
        }
    }
    store.prices(league, &kinds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::fake::*;
    use std::cell::Cell;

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

    #[derive(Default)]
    struct FakeSource {
        asked: Vec<(String, Option<String>)>,
        down: bool,
        unchanged: bool,
        renamed: Option<&'static str>,
    }

    impl PriceSource for FakeSource {
        fn fetch(&mut self, _: &str, kind: &str, etag: Option<&str>) -> Answer<PriceFetch> {
            self.asked.push((kind.into(), etag.map(str::to_owned)));
            if self.down {
                return Err(SourceError::Offline("down".into()));
            }
            if self.renamed == Some(kind) {
                return Err(SourceError::Rejected("HTTP 404".into()));
            }
            if self.unchanged {
                return Ok(PriceFetch::Unchanged);
            }
            let entries = if kind == "Currency" {
                prices().entries[..3].to_vec()
            } else {
                vec![]
            };
            Ok(PriceFetch::New {
                etag: Some("a1".into()),
                entries,
            })
        }
    }

    /// How many groups were asked for, and the age of the prices that came back.
    fn ask(
        store: &mut Store,
        source: &mut FakeSource,
        clock: &FakeClock,
        uniques: bool,
    ) -> Answer<(usize, i64)> {
        source.asked.clear();
        let table = current_prices(
            store,
            source,
            "Standard",
            uniques,
            &Job {
                clock,
                report: &|_| {},
            },
        )?;
        assert!((table.chaos_per_divine() - 24.6).abs() < 1e-9);
        Ok((source.asked.len(), table.fetched_at))
    }

    #[test]
    fn prices_are_asked_for_again_only_after_sixty_minutes() {
        let (mut store, mut source, clock) = (
            Store::in_memory(),
            FakeSource::default(),
            FakeClock::default(),
        );
        assert_eq!(ask(&mut store, &mut source, &clock, false), Ok((15, 0)));
        clock.sleep(3_600_000).unwrap();
        assert_eq!(ask(&mut store, &mut source, &clock, false), Ok((0, 0)));
        assert_eq!(
            ask(&mut store, &mut source, &clock, true),
            Ok((8, 0)),
            "unique groups never fetched before are fetched at once"
        );
        clock.sleep(1).unwrap();
        source.unchanged = true;
        assert_eq!(
            ask(&mut store, &mut source, &clock, false),
            Ok((15, 3_600_001))
        );
        assert_eq!(source.asked[0], ("Currency".into(), Some("a1".into())));
        assert_eq!(
            ask(&mut store, &mut source, &clock, false),
            Ok((0, 3_600_001)),
            "unchanged prices are good for another sixty minutes"
        );
    }

    #[test]
    fn old_prices_are_used_when_the_site_is_down() {
        let (mut store, mut source, clock) = (
            Store::in_memory(),
            FakeSource::default(),
            FakeClock::default(),
        );
        source.down = true;
        assert_eq!(
            ask(&mut store, &mut source, &clock, false),
            Err(SourceError::Offline("down".into()))
        );
        source.down = false;
        ask(&mut store, &mut source, &clock, false).unwrap();
        clock.sleep(3_600_001).unwrap();
        source.down = true;
        assert_eq!(
            ask(&mut store, &mut source, &clock, false),
            Ok((1, 0)),
            "a network failure stops asking for the other groups"
        );
    }

    #[test]
    fn a_renamed_group_does_not_hold_back_the_others() {
        let (mut store, mut source, clock) = (
            Store::in_memory(),
            FakeSource::default(),
            FakeClock::default(),
        );
        source.renamed = Some("Fragments");
        assert_eq!(ask(&mut store, &mut source, &clock, false), Ok((15, 0)));
        assert_eq!(ask(&mut store, &mut source, &clock, false), Ok((1, 0)));
    }

    #[test]
    fn a_clock_set_back_does_not_freeze_the_prices() {
        let (mut store, mut source, clock) = (
            Store::in_memory(),
            FakeSource::default(),
            FakeClock::default(),
        );
        clock.sleep(9_000_000).unwrap();
        ask(&mut store, &mut source, &clock, false).unwrap();
        clock.sleep(-5_000_000).unwrap();
        assert_eq!(
            ask(&mut store, &mut source, &clock, false),
            Ok((15, 4_000_000))
        );
    }

    #[test]
    fn both_kinds_of_overview_become_prices_in_divine() {
        let read = |json: &str, unique| parse(&serde_json::from_str(json).unwrap(), unique);
        let stack = r#"{"core":{"primary":"exalted","rates":{"divine":0.005}},"items":[{"id":"chaos","name":"Chaos Orb","image":"https://assets.poe.ninja/Chaos Orb.webp"}],"lines":[{"id":"chaos","primaryValue":8.0}]}"#;
        assert_eq!(
            read(stack, false),
            Some(vec![entry("Chaos Orb", "", "chaos", 0.04)])
        );
        let unique = r#"{"core":{"primary":"divine"},"lines":[{"name":"Headhunter","baseType":"Heavy Belt","corrupted":true,"primaryValue":360.0,"icon":"https://assets.poe.ninja/Headhunter.webp"}]}"#;
        assert_eq!(
            read(unique, true),
            Some(vec![PriceEntry {
                corrupted: true,
                ..entry("Headhunter", "Heavy Belt", "", 360.0)
            }])
        );
        assert_eq!(read(r#"{"lines":[]}"#, true), None);
    }

    /// Answers every call the same way.
    struct Always(u16, &'static str);

    impl Http for Always {
        fn send(&mut self, _: &Request) -> Result<Response, String> {
            Ok(reply(self.0, &[("ETag", "a1")], self.1))
        }
    }

    #[test]
    fn a_site_that_refuses_the_app_is_not_asked_for_the_other_groups() {
        let fetch = |status, body| {
            NinjaPrices::new(Box::new(Always(status, body))).fetch("Standard", "Currency", None)
        };
        assert_eq!(fetch(304, ""), Ok(PriceFetch::Unchanged));
        assert_eq!(fetch(403, "{}"), Err(SourceError::Refused(403)));
        assert_eq!(
            fetch(404, "{}"),
            Err(SourceError::Rejected("HTTP 404".into()))
        );
        for busy in [429, 503] {
            assert_eq!(
                fetch(busy, "{}"),
                Err(SourceError::Offline(format!("HTTP {busy}")))
            );
        }
        assert!(matches!(fetch(200, "<html>"), Err(SourceError::Changed(_))));

        let (mut store, clock, asked) = (Store::in_memory(), FakeClock::default(), Cell::new(0));
        store
            .save_prices(
                "Standard",
                "Currency",
                None,
                &prices().entries[..3],
                -MAX_AGE - 1,
            )
            .unwrap();
        let job = Job {
            clock: &clock,
            report: &|_| asked.set(asked.get() + 1),
        };
        let mut ninja = NinjaPrices::new(Box::new(Always(403, "")));
        assert!(current_prices(&mut store, &mut ninja, "Standard", false, &job).is_ok());
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn a_new_league_without_prices_keeps_the_old_ones_or_none() {
        let empty = r#"{"core":{"primary":"divine"},"items":[],"lines":[]}"#;
        let (mut store, clock) = (Store::in_memory(), FakeClock::default());
        let mut ninja = NinjaPrices::new(Box::new(Always(200, empty)));
        let mut ask_ninja = |store: &mut Store| {
            let job = Job {
                clock: &clock,
                report: &|_| {},
            };
            current_prices(store, &mut ninja, "Standard", false, &job)
        };
        assert!(matches!(
            ask_ninja(&mut store),
            Err(SourceError::Changed(_))
        ));
        store
            .save_prices(
                "Standard",
                "Currency",
                None,
                &prices().entries[..3],
                -MAX_AGE - 1,
            )
            .unwrap();
        assert!((ask_ninja(&mut store).unwrap().chaos_per_divine() - 24.6).abs() < 1e-9);
    }

    #[test]
    fn an_overview_whose_lines_cannot_be_read_has_changed() {
        let read = |json: &str, unique| parse(&serde_json::from_str(json).unwrap(), unique);
        let renamed = r#"{"core":{"primary":"divine"},"items":[{"id":"a","name":"A"}],"lines":[{"id":"a","value":1.0}]}"#;
        // Taken for an empty group, it would wipe out the prices of the last hour.
        assert_eq!((read(renamed, false), read(renamed, true)), (None, None));
        let empty = r#"{"core":{"primary":"divine"},"items":[],"lines":[]}"#;
        assert_eq!(
            (read(empty, false), read(empty, true)),
            (Some(vec![]), Some(vec![]))
        );
    }
}
