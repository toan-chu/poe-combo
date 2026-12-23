//! Reads public stashes through the Path of Exile 2 trade site.
//!
//! The site lists at most 100 items per search and shows at most 10 per read. Too many searches
//! block the player's whole network for ten minutes, so each of them has to earn its place.

use super::http::{Http, Request, encode};
use super::limiter::{Bucket, RateLimiter};
use super::*;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};

const SITE: &str = "https://www.pathofexile.com/api/trade2";
const READ_AT_ONCE: usize = 10;
/// When the site asks to slow down without saying for how long.
const DEFAULT_PAUSE_SECONDS: i64 = 1_800;
/// The third refused call ends a refresh.
const REFUSALS: usize = 3;
/// Stacks higher than this are not split any further.
const HIGH_STACK: u32 = 1_000;

pub struct TradeSource {
    http: Box<dyn Http>,
    limiter: RateLimiter,
    /// The calls the site refused during this refresh.
    refused: usize,
    /// The site has turned down the filter for stack sizes.
    no_stack_filter: bool,
}

/// What to search for among the items of one account.
#[derive(Clone, Copy)]
struct Filter {
    /// Only what others can buy at once, which means a Merchant's Tab.
    on_sale: bool,
    rarity: Option<&'static str>,
    category: Option<&'static str>,
    stack: Option<Stack>,
    dearest_first: bool,
}

const EVERYTHING: Filter = Filter {
    on_sale: false,
    rarity: None,
    category: None,
    stack: None,
    dearest_first: false,
};

enum Step {
    Show(Filter),
    /// Gear outside a Merchant's Tab is not shown, so it is enough to know how much there is.
    Count(Rarity, &'static str),
    /// The player may have used something up since the first search.
    Recount,
}

/// The way through a stash with more items than one search lists. It ends as soon as every item
/// is accounted for, which seldom takes more than three of these.
const STEPS: [Step; 9] = [
    Step::Show(Filter {
        category: Some("currency"),
        ..EVERYTHING
    }),
    Step::Show(Filter {
        on_sale: true,
        ..EVERYTHING
    }),
    Step::Count(Rarity::Rare, "rare"),
    Step::Show(Filter {
        rarity: Some("unique"),
        ..EVERYTHING
    }),
    Step::Show(Filter {
        category: Some("gem"),
        ..EVERYTHING
    }),
    Step::Show(Filter {
        category: Some("map"),
        ..EVERYTHING
    }),
    Step::Recount,
    Step::Count(Rarity::Normal, "normal"),
    Step::Count(Rarity::Magic, "magic"),
];

/// The lowest and the highest stack, None for no end.
type Stack = (u32, Option<u32>);

/// Both halves of a range of stack sizes. Low stacks are by far the most common.
fn halves((low, high): Stack) -> Vec<Stack> {
    let middle = match high {
        None if low < HIGH_STACK => low * 4,
        Some(high) if low < high => (low + high) / 2,
        _ => return Vec::new(),
    };
    vec![(low, Some(middle)), (middle + 1, high)]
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
            "map.fragment",
            "map.breachstone",
            "map.logbook",
            "map.barya",
            "map.bosskey",
            "map.ultimatum",
            "map.tablet",
            "map.waystone",
        ],
        Some("currency") => &[
            "currency.omen",
            "currency.rune",
            "currency.soulcore",
            "currency.idol",
        ],
        Some(_) => &[],
    }
}

/// Some of the items of an account.
#[derive(Default)]
struct Part {
    /// Those that a search has listed.
    ids: HashSet<String>,
    /// How many there are, listed or not.
    total: usize,
}

impl Part {
    fn unseen(&self) -> usize {
        self.total.saturating_sub(self.ids.len())
    }
}

/// What is known about a stash so far.
#[derive(Default)]
struct Reading {
    all: Part,
    items: Vec<StashItem>,
    unreadable: usize,
    /// How much gear of a rarity there is.
    gear: Vec<(Rarity, usize)>,
    unseen_on_sale: usize,
}

impl Reading {
    /// Items that no search has listed, apart from gear that is left out on purpose.
    fn unexplained(&self) -> usize {
        let left_out = self.gear.iter().map(|(rarity, total)| {
            let read = self.items.iter().filter(|item| item.rarity == *rarity);
            total.saturating_sub(read.count())
        });
        self.all.unseen().saturating_sub(left_out.sum())
    }
}

/// What one search found.
struct Found {
    search: String,
    ids: Vec<String>,
    total: usize,
}

impl StashSource for TradeSource {
    fn read(&mut self, profile: &Profile, job: &Job) -> Answer<StashRead> {
        self.refused = 0;
        let mut reading = Reading::default();
        reading.all.total = self.look(profile, &EVERYTHING, &mut reading, job)?.total;
        let mut steps = VecDeque::from(STEPS);
        while reading.unexplained() > 0
            && let Some(step) = steps.pop_front()
        {
            match step {
                Step::Show(filter) => {
                    let part = self.show(profile, &filter, &mut reading, job)?;
                    if filter.on_sale {
                        reading.unseen_on_sale = part.unseen();
                    }
                }
                Step::Count(rarity, name) => {
                    let gear = Filter {
                        rarity: Some(name),
                        ..EVERYTHING
                    };
                    let total = self.search(profile, &gear, job)?.total;
                    reading.gear.push((rarity, total));
                    if rarity == Rarity::Rare && 2 * reading.unexplained() < reading.all.unseen() {
                        // Mostly rares, so the rest is likely to be gear too. Those are the last two.
                        steps.rotate_right(2);
                    }
                }
                Step::Recount => {
                    reading.all.total = self.look(profile, &EVERYTHING, &mut reading, job)?.total;
                }
            }
        }
        // Whatever is left over is reported, never hidden.
        let missing = reading.unexplained() + reading.unseen_on_sale;
        let missing = missing.min(reading.all.unseen()) + reading.unreadable;
        Ok(StashRead {
            items: reading.items,
            found: reading.all.total as u32,
            missing: missing as u32,
        })
    }
}

impl TradeSource {
    pub fn new(http: Box<dyn Http>) -> Self {
        Self {
            http,
            limiter: RateLimiter::default(),
            refused: 0,
            no_stack_filter: false,
        }
    }

    /// Reads what matches, as far as the site lists it, part by part if needed.
    fn show(
        &mut self,
        profile: &Profile,
        filter: &Filter,
        reading: &mut Reading,
        job: &Job,
    ) -> Answer<Part> {
        let mut shown = self.look(profile, filter, reading, job)?;
        if filter.on_sale && shown.unseen() > 0 {
            // Everything on sale has a price, so the same list has another end. Items without a
            // price come last from either end.
            let other_end = Filter {
                dearest_first: true,
                ..*filter
            };
            let part = self.look(profile, &other_end, reading, job)?;
            shown.ids.extend(part.ids);
        }
        let mut parts = self.parts(filter);
        while shown.unseen() > 0
            && let Some(part) = parts.pop_front()
        {
            match self.show(profile, &part, reading, job) {
                Ok(part) => shown.ids.extend(part.ids),
                Err(SourceError::Rejected(_)) if part.stack.is_some() && !self.no_stack_filter => {
                    self.no_stack_filter = true;
                    parts = self.parts(filter);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(shown)
    }

    /// One search, and a look at everything it lists for the first time. Reading right away makes
    /// use of the time until the next search may go.
    fn look(
        &mut self,
        profile: &Profile,
        filter: &Filter,
        reading: &mut Reading,
        job: &Job,
    ) -> Answer<Part> {
        let found = self.search(profile, filter, job)?;
        let mut done = reading.all.ids.len() as u32;
        let is_new = |id: &&String| reading.all.ids.insert(id.to_string());
        let new: Vec<&str> = found
            .ids
            .iter()
            .filter(is_new)
            .map(String::as_str)
            .collect();
        let total = done + new.len() as u32;
        for ids in new.chunks(READ_AT_ONCE) {
            let request = Request {
                url: format!("{SITE}/fetch/{}?query={}", ids.join(","), found.search),
                ..Request::default()
            };
            let progress = |until| Progress::Reading { done, total, until };
            let answer = self.call(Bucket::Fetch, &request, &progress, job)?;
            let Some(entries) = answer["result"].as_array() else {
                return Err(SourceError::Changed("fetch".into()));
            };
            // Null is an item that was sold or put away since the search.
            for entry in entries.iter().filter(|entry| !entry.is_null()) {
                match item(entry) {
                    Some(item) => reading.items.push(item),
                    None => reading.unreadable += 1,
                }
            }
            done += ids.len() as u32;
        }
        if reading.items.is_empty() && reading.unreadable > 0 {
            return Err(SourceError::Changed("items".into()));
        }
        Ok(Part {
            ids: found.ids.into_iter().collect(),
            total: found.total,
        })
    }

    /// Currency is split by the size of the stacks, everything else by the site's categories.
    fn parts(&self, filter: &Filter) -> VecDeque<Filter> {
        if filter.category == Some("currency") && !self.no_stack_filter {
            let stacks = halves(filter.stack.unwrap_or((1, None)));
            if !stacks.is_empty() {
                let part = |stack| Filter {
                    stack: Some(stack),
                    ..*filter
                };
                return stacks.into_iter().map(part).collect();
            }
        }
        // Waystones and tablets are gear too.
        let any_rarity = !filter.on_sale && filter.rarity.is_none();
        let shown =
            |category: &&&str| !(any_rarity && matches!(**category, "map.waystone" | "map.tablet"));
        let part = |category: &&'static str| Filter {
            category: Some(category),
            ..*filter
        };
        narrower(filter.category)
            .iter()
            .filter(shown)
            .map(part)
            .collect()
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
        if let Some((low, high)) = filter.stack {
            let mut size = json!({"min": low});
            if let Some(high) = high {
                size["max"] = json!(high);
            }
            query["query"]["filters"]["misc_filters"]["filters"]["stack_size"] = size;
        }
        let request = Request {
            url: format!("{SITE}/search/poe2/{}", encode(&profile.league)),
            body: Some(query.to_string()),
            etag: None,
        };
        let progress = |until| Progress::Searching { until };
        let answer = self.call(Bucket::Search, &request, &progress, job)?;
        let (Some(search), Some(total), Some(ids)) = (
            answer["id"].as_str(),
            answer["total"].as_u64(),
            answer["result"].as_array(),
        ) else {
            return Err(SourceError::Changed("search".into()));
        };
        let ids = ids.iter().filter_map(Value::as_str);
        Ok(Found {
            search: search.to_owned(),
            ids: ids.map(str::to_owned).collect(),
            total: total as usize,
        })
    }

    /// Every call to the site goes through here, one at a time and never faster than allowed.
    /// A refused call goes out again after the pause, so what has been read stays read.
    fn call(
        &mut self,
        bucket: Bucket,
        request: &Request,
        progress: &dyn Fn(Option<i64>) -> Progress,
        job: &Job,
    ) -> Answer<Value> {
        loop {
            loop {
                let now = job.clock.now();
                let wait = self.limiter.wait_ms(bucket, now);
                if wait == 0 {
                    break;
                }
                (job.report)(progress(Some(now + wait)));
                job.clock.sleep(wait)?;
            }
            (job.report)(progress(None));
            job.clock.sleep(0)?;
            self.limiter.sent(bucket, job.clock.now());
            let answer = self.http.send(request).map_err(SourceError::Offline)?;
            let now = job.clock.now();
            self.limiter.observe(bucket, &answer, now);
            return match answer.status {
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
                    let pause = answer
                        .header("retry-after")
                        .and_then(|seconds| seconds.parse().ok())
                        .filter(|seconds| *seconds > 0)
                        .unwrap_or(DEFAULT_PAUSE_SECONDS)
                        * 1000;
                    let until = now + pause;
                    (job.report)(Progress::Blocked { until });
                    if answer.header("x-rate-limit-rules").is_none() {
                        self.limiter.blocked(now);
                    }
                    self.refused += 1;
                    if self.refused == REFUSALS {
                        return Err(SourceError::Limited { until });
                    }
                    job.clock.sleep(pause)?;
                    continue;
                }
                other => Err(SourceError::Offline(format!("HTTP {other}"))),
            };
        }
    }
}

fn item(entry: &Value) -> Option<StashItem> {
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
    // Only a purchase from a Merchant's Tab costs gold. The token is there for a player signed in.
    let on_sale = !listing["fee"].is_null() || !listing["hideout_token"].is_null();
    let ask = if rarity.is_gear() && on_sale {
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

    /// The items the page has a line for. Other gear is read by chance and left out later.
    fn shown(read: &StashRead) -> usize {
        let shown = |item: &&StashItem| !item.rarity.is_gear() || item.ask.is_some();
        read.items.iter().filter(shown).count()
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
    fn a_small_stash_takes_one_search_and_nine_reads() {
        let http = FakeHttp::with(small());
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (88, 88, 0));
        assert_eq!((http.searches(), http.fetches()), (1, 9));
        assert!(http.site.lock().unwrap().peak <= 0.75);
        let item = |number: u32| {
            read.items
                .iter()
                .find(|item| item.id == id(number))
                .unwrap()
        };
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
        assert_eq!(*item(2), orb);
        let rare = item(42);
        assert_eq!(
            (rare.name.as_str(), rare.base.as_str()),
            ("Item 42", "Sapphire Ring")
        );
        let ask = Ask {
            amount: 5.0,
            currency: "chaos".into(),
        };
        assert_eq!(
            [41, 42, 83].map(|number| item(number).ask.clone()),
            [None, Some(ask), None],
            "only rare, magic and normal gear in a Merchant's Tab has an asking price"
        );
    }

    #[test]
    fn a_price_in_an_ordinary_tab_is_no_offer() {
        let http = FakeHttp::with(vec![FakeItem {
            merchant: false,
            ..sale(1, "Rare", 5.0, "chaos")
        }]);
        assert_eq!(read(&http).unwrap().items[0].ask, None);
    }

    /// What stopped the first player to try: 49 things in a Merchant's Tab and a full Currency Tab.
    fn currency_tab() -> Vec<FakeItem> {
        let mut items: Vec<_> = (0..45).map(|n| sale(n, "Rare", 5.0, "chaos")).collect();
        items.extend((45..49).map(|n| sale(n, "Unique", 1.0, "chaos")));
        items.extend((100..190).map(|n| orb(n, &format!("Orb {n}"), n)));
        items
    }

    #[test]
    fn a_full_currency_tab_stays_clear_of_the_limit_the_site_never_tells() {
        let http = FakeHttp::with(currency_tab());
        http.site.lock().unwrap().untold = 9;
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (139, 139, 0));
        assert_eq!((http.searches(), http.fetches()), (2, 14));
        assert_eq!(http.site.lock().unwrap().refused, 0);
    }

    #[test]
    fn the_order_in_which_the_site_lists_things_does_not_matter() {
        let http = FakeHttp::with(currency_tab());
        http.site.lock().unwrap().unpriced_first = true;
        let read = read(&http).unwrap();
        assert_eq!(
            (read.items.len(), read.missing, http.searches()),
            (139, 0, 3)
        );
    }

    #[test]
    fn a_stray_rare_in_the_currency_tab_costs_two_more_searches() {
        let mut items = currency_tab();
        items.push(gear(200, "Currency", "Rare"));
        let http = FakeHttp::with(items);
        let read = read(&http).unwrap();
        assert_eq!((shown(&read), read.found, read.missing), (139, 140, 0));
        assert_eq!(http.searches(), 4);
    }

    #[test]
    fn a_dump_tab_with_all_kinds_of_gear_is_done_within_a_minute() {
        let mut items = currency_tab();
        let kinds = ["map.waystone", "accessory.ring", "weapon.bow"];
        items.extend((1_000..1_500).map(|n| FakeItem {
            category: kinds[n as usize % 3],
            ..gear(
                n,
                "Dump",
                ["Rare", "Rare", "Normal", "Rare", "Magic"][n as usize % 5],
            )
        }));
        let http = FakeHttp::with(items);
        let read = read(&http).unwrap();
        assert_eq!((shown(&read), read.found, read.missing), (139, 639, 0));
        assert!(http.searches() <= 6 && http.clock.now() < 60_000);
    }

    #[test]
    fn something_used_up_between_two_searches_is_not_missing() {
        let http = FakeHttp::with(currency_tab());
        http.site.lock().unwrap().used_up_after = 1;
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (138, 138, 0));
        assert!(http.searches() <= 8 && http.clock.now() < 60_000);
    }

    /// Every stash here holds more than one search can list.
    #[test]
    fn no_stash_trips_the_limit_the_site_never_tells() {
        let dump = |count: u32| (5_000..5_000 + count).map(|n| gear(n, "Dump", "Rare"));
        let tabs = |kind: &'static str, count: u32| {
            let first = 1_000 + kind.len() as u32 * 200;
            (first..first + count).map(move |n| FakeItem {
                category: kind,
                ..orb(n, kind, n % 40 + 1)
            })
        };
        for (name, more, reads) in [
            ("a dump tab", dump(576).collect::<Vec<_>>(), 139),
            ("omens", tabs("currency.omen", 30).collect(), 169),
            ("essences", tabs("currency", 80).collect(), 219),
            ("runes", tabs("currency.rune", 144).collect(), 283),
            ("gems", tabs("gem", 60).chain(dump(50)).collect(), 199),
        ] {
            let http = FakeHttp::with(currency_tab().into_iter().chain(more).collect());
            http.site.lock().unwrap().untold = 9;
            let read = read(&http).unwrap();
            let site = http.site.lock().unwrap();
            assert_eq!(
                (shown(&read), read.missing, site.refused),
                (reads, 0, 0),
                "{name}"
            );
            assert!(site.peak <= 0.75, "{name}");
        }
    }

    #[test]
    fn a_blocked_call_goes_out_again_and_nothing_is_read_twice() {
        for blocked in [1, 2, 7] {
            let http = FakeHttp::with(currency_tab());
            http.site.lock().unwrap().block_at = vec![blocked];
            let read = read(&http).unwrap();
            assert_eq!((read.items.len(), read.missing), (139, 0));
            assert_eq!(http.site.lock().unwrap().calls.len(), 2 + 14 + 1);
            assert!((600_000..700_000).contains(&http.clock.now()));
        }
    }

    #[test]
    fn a_third_block_ends_the_refresh() {
        let http = FakeHttp::with(currency_tab());
        http.site.lock().unwrap().block_at = vec![2, 6, 9];
        assert!(matches!(read(&http), Err(SourceError::Limited { .. })));
        assert_eq!(http.site.lock().unwrap().calls.len(), 9);
        // The next one starts with a clean slate.
        http.site.lock().unwrap().block_at = vec![10];
        assert_eq!(read(&http).unwrap().items.len(), 139);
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
        // Without a word about the time, half an hour.
        let http = FakeHttp::with(small());
        http.answer_with(vec![reply(429, &[], "")]);
        assert_eq!(read(&http).unwrap().items.len(), 88);
        assert!((1_800_000..1_900_000).contains(&http.clock.now()));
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
        assert_eq!((shown(&read), read.found, read.missing), (88, 359, 0));
        let unique: HashSet<_> = read.items.iter().map(|item| &item.id).collect();
        assert_eq!(unique.len(), read.items.len());
        // Of the 270 in the quad tab only the few that the first search happened to list.
        assert!(http.fetches() <= 11);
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
        assert_eq!((shown(&read), read.missing), (87, 20));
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

    /// Too many essences for one search, some of them single and some in stacks.
    fn essences() -> Vec<FakeItem> {
        let mut items: Vec<_> = (0..90).map(|n| orb(n, "Essence", 1)).collect();
        items.extend((100..170).map(|n| orb(n, "Essence", n - 98)));
        items
    }

    #[test]
    fn more_than_a_hundred_of_one_kind_are_split_by_stack_size() {
        let http = FakeHttp::with(essences());
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (160, 160, 0));
    }

    #[test]
    fn a_site_without_that_filter_is_asked_once_and_the_rest_is_reported() {
        let mut items = essences();
        items.extend((200..320).map(|n| FakeItem {
            category: "currency.rune",
            ..orb(n, "Rune", 1)
        }));
        let http = FakeHttp::with(items);
        http.site.lock().unwrap().no_stack_filter = true;
        let read = read(&http).unwrap();
        assert_eq!(read.items.len() + read.missing as usize, 280);
        assert!(read.missing > 0);
        let site = http.site.lock().unwrap();
        let asked = |call: &&String| call.contains("stack_size");
        assert_eq!(site.calls.iter().filter(asked).count(), 1);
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
