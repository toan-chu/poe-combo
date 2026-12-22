//! Reads public stashes through the Path of Exile 2 trade site.
//!
//! The site finds at most 100 items per search and shows at most 10 per read.

use super::http::{Http, Request, encode};
use super::limiter::{Bucket, RateLimiter};
use super::*;
use serde_json::{Value, json};
use std::collections::HashSet;

const SITE: &str = "https://www.pathofexile.com/api/trade2";
const READ_AT_ONCE: usize = 10;
/// When the site asks to slow down without saying for how long.
const DEFAULT_PAUSE_SECONDS: i64 = 1_800;
/// Gear outside a Merchant's Tab is not listed, so in a large stash it is counted, not read.
const GEAR: [&str; 3] = ["normal", "magic", "rare"];
/// Kinds outside `currency` that hold stackable items.
const OTHER_STACKABLES: [&str; 8] = [
    "gem",
    "map.fragment",
    "map.breachstone",
    "map.barya",
    "map.bosskey",
    "map.ultimatum",
    "map.logbook",
    "card",
];

pub struct TradeSource {
    http: Box<dyn Http>,
    limiter: RateLimiter,
}

/// What to search for among the items of one account.
#[derive(Clone, Default)]
struct Filter {
    /// Only what others can buy at once, which means a Merchant's Tab.
    on_sale: bool,
    rarity: Option<&'static str>,
    category: Option<&'static str>,
    dearest_first: bool,
}

/// The site's own division of a category, for when one holds more than a search can show.
fn narrower(category: Option<&str>) -> &'static [&'static str] {
    match category {
        None => &[
            "weapon",
            "armour",
            "accessory",
            "jewel",
            "flask",
            "map",
            "gem",
            "currency",
            "sanctum.relic",
        ],
        Some("weapon") => &[
            "weapon.onemelee",
            "weapon.twomelee",
            "weapon.ranged",
            "weapon.caster",
        ],
        Some("armour") => &[
            "armour.helmet",
            "armour.chest",
            "armour.gloves",
            "armour.boots",
            "armour.quiver",
            "armour.shield",
            "armour.focus",
            "armour.buckler",
        ],
        Some("accessory") => &["accessory.amulet", "accessory.belt", "accessory.ring"],
        Some("flask") => &["flask.life", "flask.mana", "flask.charm"],
        Some("gem") => &["gem.activegem", "gem.supportgem", "gem.metagem"],
        Some("map") => &[
            "map.waystone",
            "map.tablet",
            "map.fragment",
            "map.breachstone",
            "map.logbook",
            "map.barya",
            "map.bosskey",
            "map.ultimatum",
        ],
        Some("currency") => &[
            "currency.omen",
            "currency.socketable",
            "currency.rune",
            "currency.soulcore",
            "currency.idol",
        ],
        Some(_) => &[],
    }
}

/// An item id and the search it came from. The site wants both to show the item.
#[derive(Clone)]
struct Hit {
    search: String,
    id: String,
}

#[derive(Default)]
struct Found {
    hits: Vec<Hit>,
    /// How many items match, seen or not.
    total: usize,
}

impl Found {
    fn add(&mut self, hits: Vec<Hit>) {
        let known = self.ids();
        self.hits
            .extend(hits.into_iter().filter(|hit| !known.contains(&hit.id)));
    }

    fn unseen(&self) -> usize {
        self.total.saturating_sub(self.hits.len())
    }

    fn ids(&self) -> HashSet<String> {
        self.hits.iter().map(|hit| hit.id.clone()).collect()
    }
}

impl StashSource for TradeSource {
    fn read(&mut self, profile: &Profile, job: &Job) -> Answer<StashRead> {
        let all = self.both_ways(profile, &Filter::default(), job)?;
        if all.total == 0 {
            Ok(StashRead::default())
        } else if all.unseen() == 0 {
            self.read_whole(profile, all, job)
        } else {
            self.read_in_parts(profile, all.total, job)
        }
    }
}

impl TradeSource {
    pub fn new(http: Box<dyn Http>) -> Self {
        Self {
            http,
            limiter: RateLimiter::default(),
        }
    }

    /// Every item is within reach of one search, so all of them are read.
    fn read_whole(&mut self, profile: &Profile, all: Found, job: &Job) -> Answer<StashRead> {
        let on_sale = Filter {
            on_sale: true,
            ..Filter::default()
        };
        let on_sale = self.collect(profile, &on_sale, job)?;
        let (items, unreadable) = self.items(&all.hits, &on_sale.ids(), job)?;
        Ok(StashRead {
            items,
            found: all.total as u32,
            missing: (on_sale.unseen() + unreadable) as u32,
        })
    }

    /// Reads what is listed and only counts the gear that is not. Whatever is left over
    /// between the parts and the total is reported, never hidden.
    fn read_in_parts(&mut self, profile: &Profile, total: usize, job: &Job) -> Answer<StashRead> {
        let (mut wanted, mut counted, mut missing) = (Found::default(), 0, 0);
        for rarity in GEAR {
            let part = Filter {
                on_sale: true,
                rarity: Some(rarity),
                ..Filter::default()
            };
            let part = self.collect(profile, &part, job)?;
            missing += part.unseen();
            wanted.add(part.hits);
        }
        let on_sale = wanted.ids();

        for rarity in GEAR {
            let part = Filter {
                rarity: Some(rarity),
                ..Filter::default()
            };
            counted += self.search(profile, &part, job)?.total;
        }
        let uniques = Filter {
            rarity: Some("unique"),
            ..Filter::default()
        };
        let currency = Filter {
            category: Some("currency"),
            ..Filter::default()
        };
        for part in [uniques, currency] {
            let part = self.collect(profile, &part, job)?;
            counted += part.total;
            missing += part.unseen();
            wanted.add(part.hits);
        }
        let mut others = HashSet::new();
        for category in OTHER_STACKABLES {
            if counted >= total {
                break;
            }
            let part = Filter {
                category: Some(category),
                ..Filter::default()
            };
            let part = self.collect(profile, &part, job)?;
            counted += part.total;
            missing += part.unseen();
            others.extend(part.ids());
            wanted.add(part.hits);
        }

        let (items, unreadable) = self.items(&wanted.hits, &on_sale, job)?;
        // Those other kinds also hold a few items that were already counted by their rarity.
        let counted_twice = items
            .iter()
            .filter(|item| item.rarity != Rarity::Other && others.contains(&item.id))
            .count();
        missing += total.saturating_sub(counted - counted_twice) + unreadable;
        Ok(StashRead {
            items,
            found: total as u32,
            missing: missing as u32,
        })
    }

    /// As many of the matching items as the site lets one see, category by category if needed.
    fn collect(&mut self, profile: &Profile, filter: &Filter, job: &Job) -> Answer<Found> {
        let mut found = self.both_ways(profile, filter, job)?;
        for category in narrower(filter.category) {
            if found.unseen() == 0 {
                break;
            }
            let part = Filter {
                category: Some(category),
                ..filter.clone()
            };
            found.add(self.collect(profile, &part, job)?.hits);
        }
        Ok(found)
    }

    /// Cheapest first, then dearest first when one search cannot show everything.
    fn both_ways(&mut self, profile: &Profile, filter: &Filter, job: &Job) -> Answer<Found> {
        let mut found = self.search(profile, filter, job)?;
        if found.unseen() > 0 {
            let other_way = Filter {
                dearest_first: true,
                ..filter.clone()
            };
            found.add(self.search(profile, &other_way, job)?.hits);
        }
        Ok(found)
    }

    fn search(&mut self, profile: &Profile, filter: &Filter, job: &Job) -> Answer<Found> {
        let status = if filter.on_sale { "securable" } else { "any" };
        let order = if filter.dearest_first { "desc" } else { "asc" };
        let mut query = json!({
            "query": {
                "status": {"option": status},
                "stats": [{"type": "and", "filters": []}],
                "filters": {
                    "trade_filters": {"filters": {
                        "account": {"input": profile.account},
                        "sale_type": {"option": "any"},
                    }},
                },
            },
            "sort": {"price": order},
        });
        for (name, option) in [("rarity", filter.rarity), ("category", filter.category)] {
            if let Some(option) = option {
                query["query"]["filters"]["type_filters"]["filters"][name] =
                    json!({"option": option});
            }
        }
        let request = Request {
            url: format!("{SITE}/search/poe2/{}", encode(&profile.league)),
            body: Some(query.to_string()),
            etag: None,
        };
        let answer = self.call(Bucket::Search, &request, Progress::Searching, job)?;
        let (Some(search), Some(total), Some(ids)) = (
            answer["id"].as_str(),
            answer["total"].as_u64(),
            answer["result"].as_array(),
        ) else {
            return Err(SourceError::Changed("search".into()));
        };
        let hits = ids
            .iter()
            .filter_map(Value::as_str)
            .map(|id| Hit {
                search: search.to_owned(),
                id: id.to_owned(),
            })
            .collect();
        Ok(Found {
            hits,
            total: total as usize,
        })
    }

    /// The items behind `hits`, and how many of them could not be understood.
    fn items(
        &mut self,
        hits: &[Hit],
        on_sale: &HashSet<String>,
        job: &Job,
    ) -> Answer<(Vec<StashItem>, usize)> {
        let (mut items, mut unreadable, mut done) = (Vec::new(), 0, 0);
        for same_search in hits.chunk_by(|a, b| a.search == b.search) {
            for batch in same_search.chunks(READ_AT_ONCE) {
                let ids: Vec<&str> = batch.iter().map(|hit| hit.id.as_str()).collect();
                let request = Request {
                    url: format!("{SITE}/fetch/{}?query={}", ids.join(","), batch[0].search),
                    ..Request::default()
                };
                let progress = Progress::Reading {
                    done,
                    total: hits.len() as u32,
                };
                let answer = self.call(Bucket::Fetch, &request, progress, job)?;
                let Some(entries) = answer["result"].as_array() else {
                    return Err(SourceError::Changed("fetch".into()));
                };
                // Null is an item that was sold or put away since the search.
                for entry in entries.iter().filter(|entry| !entry.is_null()) {
                    match item(entry, on_sale) {
                        Some(item) => items.push(item),
                        None => unreadable += 1,
                    }
                }
                done += batch.len() as u32;
            }
        }
        if items.is_empty() && unreadable > 0 {
            return Err(SourceError::Changed("items".into()));
        }
        Ok((items, unreadable))
    }

    /// Every call to the site goes through here, one at a time and never faster than allowed.
    fn call(
        &mut self,
        bucket: Bucket,
        request: &Request,
        progress: Progress,
        job: &Job,
    ) -> Answer<Value> {
        loop {
            let now = job.clock.now();
            let wait = self.limiter.wait_ms(bucket, now);
            if wait == 0 {
                break;
            }
            (job.report)(Progress::Waiting { until: now + wait });
            job.clock.sleep(wait)?;
        }
        (job.report)(progress);
        job.clock.sleep(0)?;
        self.limiter.sent(bucket, job.clock.now());
        let answer = self.http.send(request).map_err(SourceError::Offline)?;
        let now = job.clock.now();
        self.limiter.observe(bucket, &answer, now);
        match answer.status {
            200 => answer
                .json()
                .ok_or_else(|| SourceError::Changed("not JSON".into())),
            401 | 403 => Err(SourceError::Refused(answer.status)),
            400 | 404 => {
                let reason = answer.json().unwrap_or_default();
                let reason = reason["error"]["message"].as_str().unwrap_or_default();
                Err(SourceError::Rejected(reason.to_owned()))
            }
            429 => {
                let seconds = answer
                    .header("retry-after")
                    .and_then(|seconds| seconds.parse().ok())
                    .filter(|seconds| *seconds > 0)
                    .unwrap_or(DEFAULT_PAUSE_SECONDS);
                Err(SourceError::Limited {
                    until: now + seconds * 1000,
                })
            }
            other => Err(SourceError::Offline(format!("HTTP {other}"))),
        }
    }
}

fn item(entry: &Value, on_sale: &HashSet<String>) -> Option<StashItem> {
    let (listing, item) = (&entry["listing"], &entry["item"]);
    let id = entry["id"].as_str()?.to_owned();
    let line = plain(item["typeLine"].as_str()?);
    let own_name = plain(item["name"].as_str().unwrap_or_default());
    let (name, base) = if own_name.is_empty() {
        (line, String::new())
    } else {
        let base = item["baseType"].as_str().unwrap_or_default();
        (own_name, plain(base))
    };
    let rarity = match item["rarity"].as_str() {
        Some("Normal") => Rarity::Normal,
        Some("Magic") => Rarity::Magic,
        Some("Rare") => Rarity::Rare,
        Some("Unique") => Rarity::Unique,
        _ => Rarity::Other,
    };
    let ask = if rarity.is_gear() && on_sale.contains(&id) {
        ask(&listing["price"])
    } else {
        None
    };
    Some(StashItem {
        id,
        stash: listing["stash"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        name,
        base,
        rarity,
        corrupted: item["corrupted"].as_bool().unwrap_or(false),
        quantity: item["stackSize"]
            .as_u64()
            .and_then(|size| size.try_into().ok())
            .unwrap_or(1),
        ask,
    })
}

fn ask(price: &Value) -> Option<Ask> {
    Some(Ask {
        amount: price["amount"].as_f64()?,
        currency: price["currency"].as_str()?.to_owned(),
    })
}

/// Drops the site's markup: `[Emerald|Emerald]` reads Emerald, `<<set:MS>>` reads nothing.
fn plain(text: &str) -> String {
    let (mut plain, mut rest) = (String::new(), text);
    while let Some(start) = rest.find(['[', '<']) {
        plain.push_str(&rest[..start]);
        let marked = &rest[start..];
        let tag = |open, close| marked.strip_prefix(open)?.split_once(close);
        if let Some((_, after)) = tag("<<", ">>") {
            rest = after;
        } else if let Some((words, after)) = tag("[", "]") {
            plain.push_str(words.rsplit('|').next().unwrap_or(words));
            rest = after;
        } else {
            plain.push_str(&marked[..1]);
            rest = &marked[1..];
        }
    }
    plain.push_str(rest);
    plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::fake::*;

    fn read(http: &FakeHttp) -> Answer<StashRead> {
        let profile = Profile {
            id: 1,
            account: "Ten#1234".into(),
            league: "Conquerors of Wraeclast".into(),
        };
        TradeSource::new(Box::new(http.clone())).read(
            &profile,
            &Job {
                clock: &http.clock,
                report: &|_| {},
            },
        )
    }

    /// 88 things like the stash of the trial: 41 currency, 1 rare in an ordinary tab, and 41 rares
    /// and 5 uniques in a Merchant's Tab.
    fn small() -> Vec<FakeItem> {
        let mut items: Vec<_> = (0..41)
            .map(|n| orb(n, &format!("Orb {n}"), n + 1))
            .collect();
        items.push(gear(41, "Dump", "Rare"));
        items.extend((42..83).map(|n| sale(n, "Rare", 5.0, "chaos")));
        items.extend((83..88).map(|n| sale(n, "Unique", 1.0, "chaos")));
        items
    }

    #[test]
    fn a_small_stash_takes_two_searches_and_nine_reads() {
        let http = FakeHttp::with(small());
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (88, 88, 0));
        assert_eq!((http.searches(), http.fetches()), (2, 9));
        assert!(http.site.lock().unwrap().peak <= 0.75);
        let orb = StashItem {
            id: id(2),
            stash: "Currency".into(),
            name: "Orb 2".into(),
            base: String::new(),
            rarity: Rarity::Other,
            corrupted: false,
            quantity: 3,
            ask: None,
        };
        assert_eq!(read.items[2], orb);
        assert_eq!(
            (read.items[42].name.as_str(), read.items[42].base.as_str()),
            ("Item 42", "Sapphire Ring")
        );
        let asks: Vec<bool> = [41, 42, 83]
            .iter()
            .map(|n| read.items[*n].ask.is_some())
            .collect();
        assert_eq!(
            asks,
            [false, true, false],
            "only rare, magic and normal gear in a Merchant's Tab has an asking price"
        );
        assert_eq!(
            read.items[42].ask,
            Some(Ask {
                amount: 5.0,
                currency: "chaos".into()
            })
        );
    }

    #[test]
    fn up_to_two_hundred_things_take_one_more_search() {
        let mut items = small();
        items.extend((100..162).map(|n| gear(n, "Quad", "Rare")));
        let http = FakeHttp::with(items);
        let read = read(&http).unwrap();
        assert_eq!(
            (read.items.len(), read.missing, http.searches()),
            (150, 0, 3)
        );
    }

    #[test]
    fn an_item_sold_between_search_and_read_is_not_missing() {
        let http = FakeHttp::with(small());
        http.site.lock().unwrap().gone.insert(42);
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.missing), (87, 0));
    }

    #[test]
    fn an_unreadable_item_is_counted_as_missing() {
        let http = FakeHttp::default();
        http.answer_with(vec![
        reply(200, &[], r#"{"id":"Q","total":2,"result":["a","b"]}"#),
        reply(200, &[], r#"{"id":"R","total":0,"result":[]}"#),
        reply(200, &[], r#"{"result":[{"id":"a","listing":{"stash":{"name":"S"}},"item":{"name":"","typeLine":"Chaos Orb","stackSize":2}},{"id":"b","listing":{},"item":{}}]}"#),
    ]);
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (1, 2, 1));
        assert_eq!(
            (read.items[0].name.as_str(), read.items[0].quantity),
            ("Chaos Orb", 2)
        );
    }

    #[test]
    fn an_empty_account_is_not_an_error() {
        assert_eq!(read(&FakeHttp::default()), Ok(StashRead::default()));
    }

    #[test]
    fn a_refusal_or_an_odd_answer_stops_after_one_call() {
        for (answer, error) in [
            (reply(403, &[], ""), SourceError::Refused(403)),
            (
                reply(429, &[("Retry-After", "120")], ""),
                SourceError::Limited { until: 120_400 },
            ),
            (
                reply(429, &[], ""),
                SourceError::Limited { until: 1_800_400 },
            ),
            (
                reply(400, &[], r#"{"error":{"message":"Unknown league"}}"#),
                SourceError::Rejected("Unknown league".into()),
            ),
            (reply(503, &[], ""), SourceError::Offline("HTTP 503".into())),
        ] {
            let http = FakeHttp::with(small());
            http.answer_with(vec![answer]);
            assert_eq!(read(&http), Err(error));
            assert_eq!(http.site.lock().unwrap().calls.len(), 1);
        }
        let http = FakeHttp::with(small());
        http.answer_with(vec![reply(200, &[], "<html>Just a moment</html>")]);
        assert!(matches!(read(&http), Err(SourceError::Changed(_))));
    }

    #[test]
    fn names_lose_the_sites_markup() {
        assert_eq!(
            plain("Glowing [Emerald|Emerald] of <<set:MS>>Haste"),
            "Glowing Emerald of Haste"
        );
        assert_eq!(plain("[Waystone] (Tier 15)"), "Waystone (Tier 15)");
    }

    fn quad(count: u32) -> impl Iterator<Item = FakeItem> {
        (100..100 + count).map(|n| gear(n, "Quad", "Rare"))
    }

    #[test]
    fn a_large_stash_skips_gear_outside_the_merchants_tab() {
        let mut items = small();
        items.extend(quad(270));
        items.push(FakeItem {
            stash: "Gems".into(),
            category: "gem",
            ..orb(400, "Uncut Skill Gem", 2)
        });
        let http = FakeHttp::with(items);
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (88, 359, 0));
        assert!(
            read.items
                .iter()
                .all(|item| item.stash != "Quad" && item.stash != "Dump")
        );
        let unique: std::collections::HashSet<_> = read.items.iter().map(|item| &item.id).collect();
        assert_eq!(unique.len(), 88);
        assert!(http.site.lock().unwrap().peak <= 0.75);
    }

    #[test]
    fn whatever_the_searches_cannot_reach_is_reported() {
        let mut items = small();
        items.extend(quad(270));
        items.extend((400..420).map(|n| FakeItem {
            stash: "Odd".into(),
            category: "mystery",
            ..orb(n, "Mystery", 1)
        }));
        let read = read(&FakeHttp::with(items)).unwrap();
        assert_eq!((read.items.len(), read.missing), (87, 20));
    }

    #[test]
    fn a_merchants_tab_with_250_rares_is_read_in_full() {
        let kinds = ["accessory.ring", "armour.helmet", "weapon.bow"];
        let items = (0..250).map(|n| FakeItem {
            category: kinds[n as usize % 3],
            ..sale(n, "Rare", 1.0, "chaos")
        });
        let http = FakeHttp::with(items.collect());
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.missing), (250, 0));
        assert!(http.site.lock().unwrap().peak <= 0.75);
    }

    #[test]
    fn currency_beyond_one_search_is_split_by_kind() {
        let mut items: Vec<_> = (0..60).map(|n| orb(n, "Orb", 1)).collect();
        let kinds = [("currency.rune", 60), ("currency.omen", 20)];
        for (first, (category, count)) in [100, 200].into_iter().zip(kinds) {
            items.extend((first..first + count).map(|n| FakeItem {
                category,
                ..orb(n, "Rune", 1)
            }));
        }
        let http = FakeHttp::with(items);
        // Sorting by price cannot tell unpriced items apart, whichever way it goes.
        http.site.lock().unwrap().unpriced_last = true;
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (140, 140, 0));
    }

    #[test]
    fn gear_among_the_other_kinds_does_not_hide_a_gap() {
        let mut items = small();
        items.extend(quad(270));
        items.extend((400..405).map(|n| FakeItem {
            category: "map.logbook",
            ..gear(n, "Maps", "Normal")
        }));
        items.extend((500..505).map(|n| FakeItem {
            category: "mystery",
            ..orb(n, "Mystery", 1)
        }));
        assert_eq!(read(&FakeHttp::with(items)).unwrap().missing, 5);
    }

    #[test]
    fn a_site_where_no_item_can_be_read_has_changed() {
        let http = FakeHttp::default();
        http.answer_with(vec![
            reply(200, &[], r#"{"id":"Q","total":2,"result":["a","b"]}"#),
            reply(200, &[], r#"{"id":"R","total":0,"result":[]}"#),
            reply(
                200,
                &[],
                r#"{"result":[{"id":"a","thing":{}},{"id":"b","thing":{}}]}"#,
            ),
        ]);
        // Saving it would show everything as lost.
        assert_eq!(read(&http), Err(SourceError::Changed("items".into())));
    }
}
