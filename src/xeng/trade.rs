//! Reads public stashes through the Path of Exile 2 trade site.
//!
//! The site lists at most 100 items per search and shows at most 10 per read. Too many calls block
//! the player's whole network for ten minutes. So a large stash is never read in full: only what
//! the page shows is read, and one more search counts the rest. And nothing is read twice unless
//! it has changed.

use super::http::{Http, Request, Response, encode};
use super::limiter::{Bucket, RateLimiter};
use super::*;
use chrono::DateTime;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet, VecDeque};

const SITE: &str = "https://www.pathofexile.com/api/trade2";
const READ_AT_ONCE: usize = 10;
/// When the site asks to slow down without saying for how long.
const DEFAULT_PAUSE_SECONDS: i64 = 1_800;
/// The third refused call ends a refresh.
const REFUSALS: usize = 3;
/// How long the site may take to list a change that it has already put a date on.
const LATENESS: i64 = 300_000;
/// Then everything is read again, since the site may not call it a change when a stash only gets
/// another name. Every 200 items known add the same again, or a large stash would never rest.
const MEMORY: i64 = 10_800_000;

pub struct TradeSource {
    http: Box<dyn Http>,
    limiter: RateLimiter,
    /// The calls the site refused during this refresh.
    refused: usize,
    /// The site's own time, from its latest answer.
    site_time: Option<i64>,
    memory: Memory,
}

/// From the first number to the last, None for no end.
type Range = (u32, Option<u32>);

/// What to search for among the items of one account.
#[derive(Clone, Copy)]
struct Filter {
    /// Only what others can buy at once, which means a Merchant's Tab.
    on_sale: bool,
    rarity: Option<&'static str>,
    category: Option<&'static str>,
    /// The size of a stack. Gear and gems have none and match no range.
    stack: Option<Range>,
    /// The item level, which is 0 for currency, gems and nearly everything that stacks.
    level: Range,
    /// What has changed last comes first. Otherwise the lowest number does.
    latest_first: bool,
}

const ANYTHING: Filter = Filter {
    on_sale: false,
    rarity: None,
    category: None,
    stack: None,
    level: (0, None),
    latest_first: false,
};
const EVERYTHING: Filter = Filter {
    latest_first: true,
    ..ANYTHING
};
const STACKS: Filter = Filter {
    stack: Some((1, None)),
    ..ANYTHING
};
const UNIQUES: Filter = Filter {
    rarity: Some("unique"),
    ..ANYTHING
};
/// Waystones, tablets and keys to a trial are gear here: they have an item level too.
const GEAR: Filter = Filter {
    rarity: Some("nonunique"),
    level: (1, None),
    ..ANYTHING
};
const GEAR_ON_SALE: Filter = Filter {
    on_sale: true,
    ..GEAR
};
/// Mostly gems. Stacks belong here as well, but those are known by then.
const NO_LEVEL: Filter = Filter {
    level: (0, Some(0)),
    ..ANYTHING
};

impl Filter {
    /// The site sorts by this one: the size of a stack, or else the item level.
    fn range(&self) -> Range {
        self.stack.unwrap_or(self.level)
    }

    fn within(self, range: Range) -> Self {
        if self.stack.is_some() {
            Self {
                stack: Some(range),
                ..self
            }
        } else {
            Self {
                level: range,
                ..self
            }
        }
    }

    /// The site's own division of what this asks for.
    fn kinds(&self) -> &'static [&'static str] {
        match self.category {
            None if self.stack.is_some() || self.level == NO_LEVEL.level => {
                &["currency", "gem", "map"]
            }
            None => &[
                "weapon",
                "armour",
                "accessory",
                "jewel",
                "flask",
                "map",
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
}

enum Step {
    Show(Filter),
    /// Gear outside a Merchant's Tab is not shown, so it is enough to know how much there is.
    CountGear,
    /// The player may have used something up since the first search.
    Recount,
}

/// The way through a stash with more items than one search lists. It ends as soon as every item
/// is accounted for, for most stashes after the fourth of these.
const STEPS: [Step; 6] = [
    Step::Show(STACKS),
    Step::Show(GEAR_ON_SALE),
    Step::Show(UNIQUES),
    Step::CountGear,
    Step::Show(NO_LEVEL),
    Step::Recount,
];

/// An item as the site last showed it.
struct Seen {
    /// None when it could not be read.
    item: Option<StashItem>,
    stack: u32,
    level: u32,
    is_gear: bool,
    /// When the site noticed the last change.
    changed_at: Option<i64>,
}

/// Everything read so far, which outlives a refresh so that the next one has less to read.
#[derive(Default)]
struct Memory {
    account: String,
    league: String,
    begun_at: i64,
    /// The site's time when it last listed everything. All that had changed by then is known.
    asked_at: Option<i64>,
    seen: BTreeMap<String, Seen>,
    /// How many items there were, and how many of them no search would list. None after a refresh
    /// that did not go through.
    complete: Option<(usize, usize)>,
}

/// How far a refresh has come.
struct Reading<'a> {
    memory: &'a mut Memory,
    /// How many items the site counts.
    total: usize,
    /// Those that a search has listed, gone since or not.
    listed: HashSet<String>,
    gear: usize,
}

impl Reading<'_> {
    /// Gear that no search has listed, because the page does not show it.
    fn left_out(&self) -> usize {
        let seen = self.listed.iter().filter_map(|id| self.memory.seen.get(id));
        self.gear
            .saturating_sub(seen.filter(|seen| seen.is_gear).count())
    }

    /// Items that nothing accounts for yet.
    fn unexplained(&self) -> usize {
        self.total
            .saturating_sub(self.listed.len() + self.left_out())
    }
}

/// What one search found.
struct Found {
    search: String,
    ids: Vec<String>,
    /// How many match, listed or not.
    total: usize,
}

impl StashSource for TradeSource {
    fn read(&mut self, profile: &Profile, job: &Job) -> Answer<StashRead> {
        self.refused = 0;
        let now = job.clock.now();
        let mut memory = std::mem::take(&mut self.memory);
        let same_player = memory.account == profile.account && memory.league == profile.league;
        let lifetime = MEMORY * (1 + memory.seen.len() as i64 / 200);
        if !same_player || !(0..lifetime).contains(&(now - memory.begun_at)) {
            memory = Memory {
                account: profile.account.clone(),
                league: profile.league.clone(),
                begun_at: now,
                ..Memory::default()
            };
        }
        let read = self.refresh(profile, &mut memory, job);
        self.memory = memory;
        read
    }

    /// The latest calls, since the site does not forget them either.
    fn notes(&self) -> String {
        json!(self.limiter.calls()).to_string()
    }

    fn recall(&mut self, notes: &str, now: i64) {
        if let Ok(calls) = serde_json::from_str(notes) {
            self.limiter.recall(calls, now);
        }
    }
}

impl TradeSource {
    pub fn new(http: Box<dyn Http>) -> Self {
        Self {
            http,
            limiter: RateLimiter::default(),
            refused: 0,
            site_time: None,
            memory: Memory::default(),
        }
    }

    fn refresh(&mut self, profile: &Profile, memory: &mut Memory, job: &Job) -> Answer<StashRead> {
        let first = self.search(profile, &EVERYTHING, job)?;
        let asked_at = self.site_time;
        let before = memory.complete.take();
        let mut reading = Reading {
            memory,
            total: first.total,
            listed: HashSet::new(),
            gear: 0,
        };
        let new = self.look_at_changes(&first, &mut reading, job)?;
        reading.memory.asked_at = asked_at;
        let unlisted = match (before, new) {
            // As many more as there are new ones: nothing is gone, and the rest is as it was.
            (Some((total, unlisted)), Some(new)) if total + new == first.total => {
                reading.memory.complete = Some((first.total, unlisted));
                unlisted
            }
            _ => self.look_for_everything(profile, &first, &mut reading, job)?,
        };
        let found = reading.total as u32;
        let seen = || memory.seen.values().map(|seen| &seen.item);
        let unreadable = seen().filter(|item| item.is_none()).count();
        Ok(StashRead {
            items: seen().flatten().cloned().collect(),
            found,
            missing: (unlisted + unreadable) as u32,
        })
    }

    /// Looks again at whatever has changed since the last refresh, which the first search lists
    /// first. Returns how many of those are new here, None when there may be more changes than
    /// a search lists.
    fn look_at_changes(
        &mut self,
        first: &Found,
        reading: &mut Reading,
        job: &Job,
    ) -> Answer<Option<usize>> {
        let Some(asked_at) = reading.memory.asked_at else {
            reading.memory.seen.clear();
            return Ok(None);
        };
        let mut new = 0;
        for ids in first.ids.chunks(READ_AT_ONCE) {
            let is_unknown = |id: &&String| !reading.memory.seen.contains_key(*id);
            let unknown: Vec<&String> = ids.iter().filter(is_unknown).collect();
            let progress = |until| Progress::Searching { until };
            self.fetch(ids, &first.search, reading.memory, &progress, job)?;
            reading.listed.extend(ids.iter().cloned());
            let changed_at = |id: &String| reading.memory.seen.get(id)?.changed_at;
            let is_old = |id| changed_at(id).is_some_and(|at| at < asked_at - LATENESS);
            // The page never showed the old ones: gear outside a Merchant's Tab.
            new += unknown.into_iter().filter(|id| !is_old(id)).count();
            let mut dates = ids.iter().filter_map(changed_at).peekable();
            // Without dates that go back in time, a change may be anywhere in the stash.
            if dates.peek().is_none() || !dates.is_sorted_by(|a, b| a >= b) {
                break;
            }
            if ids.iter().any(is_old) {
                return Ok(Some(new));
            }
        }
        if reading.listed.len() >= first.total {
            return Ok(Some(new));
        }
        let Reading { memory, listed, .. } = reading;
        memory.seen.retain(|id, _| listed.contains(id));
        Ok(None)
    }

    /// Goes through the whole stash and reads what is not known yet. Returns how many items no
    /// search would list.
    fn look_for_everything(
        &mut self,
        profile: &Profile,
        first: &Found,
        reading: &mut Reading,
        job: &Job,
    ) -> Answer<usize> {
        if first.ids.len() >= first.total {
            self.look_at(first, reading, job)?;
        }
        let mut unlisted_on_sale = 0;
        let mut steps = STEPS.iter();
        while reading.unexplained() > 0
            && let Some(step) = steps.next()
        {
            match step {
                Step::Show(filter) => {
                    let unlisted = self.show(profile, filter, reading, job)?;
                    if filter.on_sale {
                        unlisted_on_sale = unlisted;
                    }
                }
                Step::CountGear => reading.gear = self.search(profile, &GEAR, job)?.total,
                Step::Recount => reading.total = self.search(profile, &EVERYTHING, job)?.total,
            }
        }
        let unseen = reading.total.saturating_sub(reading.listed.len());
        let unlisted = (reading.unexplained() + unlisted_on_sale).min(unseen);
        // If something came while something else went, the next count would prove nothing.
        let adds_up = reading.listed.len() + reading.left_out() <= reading.total;
        reading.memory.complete = adds_up.then_some((reading.total, unlisted));
        let Reading { memory, listed, .. } = reading;
        memory.seen.retain(|id, _| listed.contains(id));
        Ok(unlisted)
    }

    /// Reads what matches, page by page. Returns how much of it no search would list.
    fn show(
        &mut self,
        profile: &Profile,
        filter: &Filter,
        reading: &mut Reading,
        job: &Job,
    ) -> Answer<usize> {
        let (mut listed, mut total) = (HashSet::new(), 0);
        let mut pages = VecDeque::from([*filter]);
        while let Some(page) = pages.pop_front() {
            let found = self.search(profile, &page, job)?;
            self.look_at(&found, reading, job)?;
            total = total.max(found.total);
            if !found.ids.is_empty() && found.ids.len() < found.total {
                let (low, high) = page.range();
                let sorted_by = |id: &String| {
                    let seen = reading.memory.seen.get(id)?;
                    Some(match page.stack {
                        Some(_) => seen.stack,
                        None => seen.level,
                    })
                };
                let last = found.ids.iter().rev().find_map(sorted_by);
                if let Some(last) = last.filter(|last| *last > low) {
                    // There may be more of that last size or level.
                    pages.push_front(page.within((last, high)));
                } else {
                    // More of one size or level than a search lists. The rest of those last,
                    // divided by kind.
                    if high.is_none_or(|high| high > low) {
                        pages.push_front(page.within((low + 1, high)));
                    }
                    let kind = |category: &&'static str| Filter {
                        category: Some(category),
                        ..page.within((low, Some(low)))
                    };
                    pages.extend(page.kinds().iter().map(kind));
                }
            }
            listed.extend(found.ids);
            if listed.len() >= total || reading.unexplained() == 0 {
                break;
            }
        }
        Ok(total.saturating_sub(listed.len()))
    }

    /// Reads whatever a search has listed and is not known yet.
    fn look_at(&mut self, found: &Found, reading: &mut Reading, job: &Job) -> Answer<()> {
        let is_unknown =
            |id: &&String| !reading.memory.seen.contains_key(*id) && !reading.listed.contains(*id);
        let unknown: Vec<String> = found.ids.iter().filter(is_unknown).cloned().collect();
        reading.listed.extend(found.ids.iter().cloned());
        let total = reading.listed.len() as u32;
        let mut done = total.saturating_sub(unknown.len() as u32);
        for ids in unknown.chunks(READ_AT_ONCE) {
            let progress = |until| Progress::Reading { done, total, until };
            self.fetch(ids, &found.search, reading.memory, &progress, job)?;
            done += ids.len() as u32;
        }
        Ok(())
    }

    /// Reads ten items at most.
    fn fetch(
        &mut self,
        ids: &[String],
        search: &str,
        memory: &mut Memory,
        progress: &dyn Fn(Option<i64>) -> Progress,
        job: &Job,
    ) -> Answer<()> {
        let request = Request {
            url: format!("{SITE}/fetch/{}?query={search}", ids.join(",")),
            ..Request::default()
        };
        let answer = self.call(Bucket::Fetch, &request, progress, job)?;
        let Some(entries) = answer["result"].as_array() else {
            return Err(SourceError::Changed("fetch".into()));
        };
        for (id, entry) in ids.iter().zip(entries) {
            // Null is an item that was sold or put away since the search.
            if entry.is_null() {
                memory.seen.remove(id);
                continue;
            }
            let changed_at = entry["listing"]["indexed"].as_str();
            let changed_at = changed_at.and_then(|at| DateTime::parse_from_rfc3339(at).ok());
            let details = &entry["item"];
            let level = number(&details["ilvl"]);
            let seen = Seen {
                item: item(entry),
                stack: number(&details["stackSize"]),
                level,
                is_gear: level > 0 && details["rarity"] != "Unique",
                changed_at: changed_at.map(|at| at.timestamp_millis()),
            };
            memory.seen.insert(id.clone(), seen);
        }
        let mut items = memory.seen.values().map(|seen| &seen.item).peekable();
        if items.peek().is_some() && items.all(Option::is_none) {
            // Saving that would show everything as lost.
            return Err(SourceError::Changed("items".into()));
        }
        Ok(())
    }

    fn search(&mut self, profile: &Profile, filter: &Filter, job: &Job) -> Answer<Found> {
        let status = if filter.on_sale { "securable" } else { "any" };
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
        });
        let (sorted_by, order) = match filter.stack {
            _ if filter.latest_first => ("indexed", "desc"),
            Some(_) => ("stack_size", "asc"),
            None => ("ilvl", "asc"),
        };
        query["sort"][sorted_by] = json!(order);
        let filters = &mut query["query"]["filters"];
        for (name, option) in [("rarity", filter.rarity), ("category", filter.category)] {
            if let Some(option) = option {
                filters["type_filters"]["filters"][name] = json!({"option": option});
            }
        }
        if filter.level != ANYTHING.level {
            filters["type_filters"]["filters"]["ilvl"] = limits(filter.level);
        }
        if let Some(stack) = filter.stack {
            filters["misc_filters"]["filters"]["stack_size"] = limits(stack);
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
            self.site_time = site_time(&answer);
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

fn site_time(answer: &Response) -> Option<i64> {
    let date = DateTime::parse_from_rfc2822(answer.header("date")?).ok()?;
    Some(date.timestamp_millis())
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
        // Keys to a trial: nobody lists a price for those, so they are treated like waystones.
        _ if number(&item["ilvl"]) > 0 && item["stackSize"].is_null() => Rarity::Normal,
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
        quantity: number(&item["stackSize"]).max(1),
        ask,
    })
}

/// A number of the site's, 0 when there is none.
fn number(value: &Value) -> u32 {
    let number = value.as_u64().unwrap_or(0);
    number.try_into().unwrap_or(u32::MAX)
}

/// A range as the site's filters take it.
fn limits((low, high): Range) -> Value {
    let mut limits = json!({});
    if low > 0 {
        limits["min"] = json!(low);
    }
    if let Some(high) = high {
        limits["max"] = json!(high);
    }
    limits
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
    fn page(read: &StashRead) -> Vec<&StashItem> {
        let shown = |item: &&StashItem| !item.rarity.is_gear() || item.ask.is_some();
        read.items.iter().filter(shown).collect()
    }

    fn shown(read: &StashRead) -> usize {
        page(read).len()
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
        http.site.lock().unwrap().untold = true;
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (139, 139, 0));
        assert_eq!((http.searches(), http.fetches()), (4, 15));
        assert_eq!(http.site.lock().unwrap().refused, 0);
    }

    /// Djinn Barya and the like have an item level, but neither a rarity nor a stack size.
    fn trial_key(number: u32) -> FakeItem {
        FakeItem {
            stash: "Dump".into(),
            category: "map.barya",
            level: 80,
            ..orb(number, "Djinn Barya", 0)
        }
    }

    /// The make-up of the first stash with more than a hundred items on the real site: 38 things
    /// that stack, 49 on sale, 18 uniques, and tablets and trial keys in ordinary tabs.
    fn first_large() -> Vec<FakeItem> {
        let mut items: Vec<_> = (0..38)
            .map(|n| orb(n, &format!("Orb {n}"), n + 1))
            .collect();
        items.extend((100..144).map(|n| sale(n, "Rare", 5.0, "chaos")));
        items.extend((144..149).map(|n| sale(n, "Unique", 1.0, "chaos")));
        items.extend((200..213).map(|n| gear(n, "Dump", "Unique")));
        items.extend((300..371).map(|n| FakeItem {
            category: "map.tablet",
            ..gear(n, "Dump", ["Normal", "Magic", "Rare"][n as usize % 3])
        }));
        items.extend((400..461).map(trial_key));
        items
    }

    #[test]
    fn a_stash_like_the_first_large_one_takes_sixteen_calls() {
        let http = FakeHttp::with(first_large());
        http.site.lock().unwrap().untold = true;
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (100, 232, 0));
        assert_eq!(shown(&read), 100);
        assert_eq!((http.searches(), http.fetches()), (5, 11));
        assert!(http.clock.now() < 20_000);
        assert_eq!(http.site.lock().unwrap().refused, 0);
    }

    #[test]
    fn keys_to_a_trial_follow_the_same_rule_as_waystones() {
        let on_sale = FakeItem {
            price: Some((2.0, "exalted")),
            merchant: true,
            ..trial_key(2)
        };
        let read = read(&FakeHttp::with(vec![trial_key(1), on_sale])).unwrap();
        let asks = |number| {
            let item = read.items.iter().find(|item| item.id == id(number));
            item.map(|item| (item.rarity.is_gear(), item.ask.is_some()))
        };
        assert_eq!(
            [asks(1), asks(2)],
            [Some((true, false)), Some((true, true))]
        );
    }

    #[test]
    fn gems_are_found_though_they_have_neither_a_stack_nor_a_level() {
        let mut items = first_large();
        items.extend((500..520).map(|n| FakeItem {
            category: "gem.supportgem",
            ..orb(n, "Her Declaration", 0)
        }));
        let http = FakeHttp::with(items);
        http.site.lock().unwrap().untold = true;
        let read = read(&http).unwrap();
        assert_eq!((shown(&read), read.found, read.missing), (120, 252, 0));
        assert_eq!((http.searches(), http.fetches()), (6, 13));
    }

    #[test]
    fn a_dump_tab_with_all_kinds_of_gear_costs_one_more_search() {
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
        assert_eq!((http.searches(), http.fetches()), (5, 15));
        assert!(http.clock.now() < 20_000);
    }

    #[test]
    fn something_used_up_between_two_searches_is_not_missing() {
        let http = FakeHttp::with(currency_tab());
        http.site.lock().unwrap().meanwhile = Some((1, |items| drop(items.pop())));
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (138, 138, 0));
        assert!(http.clock.now() < 60_000);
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
            http.site.lock().unwrap().untold = true;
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
        for blocked in [1, 2, 8] {
            let http = FakeHttp::with(currency_tab());
            http.site.lock().unwrap().block_at = vec![blocked];
            let read = read(&http).unwrap();
            assert_eq!((read.items.len(), read.missing), (139, 0));
            assert_eq!(http.site.lock().unwrap().calls.len(), 4 + 15 + 1);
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
    fn a_site_that_counts_more_than_it_ever_lists_is_not_asked_forever() {
        let http = FakeHttp::default();
        http.answer_with(vec![
            reply(200, &[], r#"{"id":"Q","total":500,"result":[]}"#);
            20
        ]);
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.missing), (0, 500));
        assert_eq!(http.searches(), 5);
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
        assert_eq!((read.items.len(), read.found, read.missing), (88, 359, 0));
        assert_eq!(shown(&read), 88);
        assert!(http.site.lock().unwrap().peak <= 0.75);
    }

    /// Neither a level, a stack nor a kind that the app knows to ask for.
    fn mystery(number: u32) -> FakeItem {
        FakeItem {
            stash: "Odd".into(),
            category: "mystery",
            ..orb(number, "Mystery", 0)
        }
    }

    #[test]
    fn whatever_the_searches_cannot_reach_is_reported() {
        let mut items: Vec<_> = quad(270).collect();
        items.extend((400..520).map(mystery));
        let read = read(&FakeHttp::with(items)).unwrap();
        assert_eq!((shown(&read), read.missing), (100, 20));
    }

    #[test]
    fn a_merchants_tab_with_250_rares_is_read_page_by_page() {
        let items = (0..250).map(|n| FakeItem {
            level: 40 + n % 43,
            ..sale(n, "Rare", 1.0, "chaos")
        });
        let http = FakeHttp::with(items.collect());
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.missing), (250, 0));
        // The first one, no stacks, and three pages.
        assert_eq!(http.searches(), 5);
        assert!(http.site.lock().unwrap().peak <= 0.75);
    }

    #[test]
    fn gear_on_sale_that_no_search_lists_is_missing() {
        let one_of_a_kind = (0..250).map(|n| sale(n, "Rare", 1.0, "chaos"));
        let http = FakeHttp::with(one_of_a_kind.chain(quad(50)).collect());
        let read = read(&http).unwrap();
        assert!((100..250).contains(&shown(&read)));
        assert_eq!(shown(&read) + read.missing as usize, 250);
    }

    #[test]
    fn a_hundred_and_sixty_stacks_take_two_pages() {
        let mut items: Vec<_> = (0..90).map(|n| orb(n, "Essence", 1)).collect();
        items.extend((100..170).map(|n| orb(n, "Essence", n - 98)));
        let http = FakeHttp::with(items);
        let read = read(&http).unwrap();
        assert_eq!((read.items.len(), read.found, read.missing), (160, 160, 0));
        assert_eq!((http.searches(), http.fetches()), (3, 16));
    }

    #[test]
    fn more_than_a_hundred_single_things_are_split_by_kind() {
        let kinds = ["currency.omen", "currency.rune", "currency.soulcore"];
        let items = (0..240).map(|n| FakeItem {
            category: kinds[n as usize % 3],
            ..orb(n, "Single", 1)
        });
        let read = read(&FakeHttp::with(items.collect())).unwrap();
        assert_eq!((read.items.len(), read.missing), (240, 0));
    }

    #[test]
    fn a_stack_with_a_level_does_not_hide_a_gap() {
        let mut items: Vec<_> = quad(270).collect();
        items.extend((400..505).map(mystery));
        // Read as a stack and counted once more among the gear.
        items.extend((600..605).map(|n| FakeItem {
            level: 80,
            ..orb(n, "Expedition Logbook", 1)
        }));
        let read = read(&FakeHttp::with(items)).unwrap();
        assert_eq!((shown(&read), read.missing), (105, 5));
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

    /// An app that stays open from one refresh to the next.
    struct App {
        http: FakeHttp,
        source: TradeSource,
        profile: Profile,
        counted: (usize, usize),
    }

    impl App {
        fn new(items: Vec<FakeItem>) -> Self {
            let http = FakeHttp::with(items);
            http.site.lock().unwrap().untold = true;
            // Everything in the stash is a day old.
            http.clock.sleep(86_400_000).unwrap();
            Self {
                source: TradeSource::new(Box::new(http.clone())),
                http,
                profile: Profile {
                    id: 1,
                    account: "Ten#1234".into(),
                    league: "Conquerors of Wraeclast".into(),
                },
                counted: (0, 0),
            }
        }

        fn read(&mut self) -> StashRead {
            let job = Job {
                clock: &self.http.clock,
                report: &|_| {},
            };
            self.source.read(&self.profile, &job).unwrap()
        }

        /// The searches and reads since the last time this was asked.
        fn cost(&mut self) -> (usize, usize) {
            let before = self.counted;
            self.counted = (self.http.searches(), self.http.fetches());
            (self.counted.0 - before.0, self.counted.1 - before.1)
        }

        /// The player does something in the game after some minutes.
        fn after(&self, minutes: i64, change: impl FnOnce(&mut Vec<FakeItem>, i64)) {
            self.http.clock.sleep(minutes * 60_000).unwrap();
            change(
                &mut self.http.site.lock().unwrap().items,
                self.http.clock.now(),
            );
        }
    }

    #[test]
    fn a_second_refresh_looks_only_at_what_has_changed() {
        for (items, first) in [(first_large(), (5, 11)), (small(), (1, 9))] {
            let mut app = App::new(items);
            let mut expected = app.read();
            assert_eq!(app.cost(), first);
            app.after(20, |items, now| {
                (items[1].stack, items[1].changed_at) = (900, now);
            });
            let after = app.read();
            assert_eq!(app.cost(), (1, 1));
            expected.items[1].quantity = 900;
            assert_eq!(page(&after), page(&expected));
        }
    }

    #[test]
    fn something_new_takes_no_more_than_something_changed() {
        let mut app = App::new(first_large());
        app.read();
        app.cost();
        app.after(20, |items, now| {
            items.push(FakeItem {
                changed_at: now,
                ..orb(900, "Mirror of Kalandra", 1)
            });
            items.push(FakeItem {
                changed_at: now,
                ..gear(901, "Dump", "Rare")
            });
        });
        let read = app.read();
        assert_eq!((shown(&read), read.found, read.missing), (101, 234, 0));
        assert_eq!(app.cost(), (1, 1));
    }

    #[test]
    fn something_gone_is_looked_for_without_reading_the_rest_again() {
        let mut app = App::new(first_large());
        app.read();
        app.cost();
        app.after(20, |items, _| drop(items.remove(3)));
        let read = app.read();
        assert!(!read.items.iter().any(|item| item.id == id(3)));
        assert_eq!((shown(&read), read.found, read.missing), (99, 231, 0));
        assert_eq!(app.cost(), (5, 1));
        // One in and one out leave the same number.
        app.after(20, |items, now| {
            items.remove(3);
            items.push(FakeItem {
                changed_at: now,
                ..orb(900, "Mirror of Kalandra", 1)
            });
        });
        let read = app.read();
        let has = |number| read.items.iter().any(|item| item.id == id(number));
        assert_eq!((has(4), has(900), read.missing), (false, true, 0));
        assert_eq!(app.cost(), (5, 1));
    }

    #[test]
    fn something_that_came_during_a_refresh_does_not_hide_what_goes_after_it() {
        let mut app = App::new(first_large());
        let come: Act = |items| items.push(orb(900, "Mirror of Kalandra", 1));
        app.http.site.lock().unwrap().meanwhile = Some((1, come));
        assert_eq!(shown(&app.read()), 101);
        app.after(20, |items, _| drop(items.remove(3)));
        assert_eq!(shown(&app.read()), 100);
    }

    #[test]
    fn a_change_the_site_noticed_late_is_not_overlooked() {
        let mut app = App::new(first_large());
        app.after(60, |_, _| {});
        app.read();
        app.after(20, |items, now| {
            // It happened before the last refresh, which could not see it yet.
            (items[1].stack, items[1].changed_at) = (900, now - 25 * 60_000);
        });
        assert_eq!(page(&app.read())[1].quantity, 900);
    }

    #[test]
    fn a_site_that_stops_sorting_by_date_costs_time_but_nothing_else() {
        let mut items = first_large();
        for (n, item) in items.iter_mut().enumerate() {
            item.changed_at = n as i64 * 1_000;
        }
        let mut app = App::new(items);
        app.read();
        app.http.site.lock().unwrap().undated = true;
        app.after(20, |items, now| {
            (items[1].stack, items[1].changed_at) = (900, now);
        });
        assert_eq!(page(&app.read())[1].quantity, 900);
    }

    #[test]
    fn more_changes_than_a_search_lists_are_all_seen() {
        let mut app = App::new(first_large());
        app.read();
        app.after(20, |items, now| {
            for (n, item) in items.iter_mut().enumerate() {
                item.changed_at = now - n as i64;
                item.stack *= 2;
            }
        });
        let read = app.read();
        assert_eq!((read.found, read.missing), (232, 0));
        let fresh = FakeHttp::with(app.http.site.lock().unwrap().items.clone());
        assert_eq!(page(&read), page(&self::read(&fresh).unwrap()));
        assert_eq!(page(&read)[1].quantity, 4);
    }

    #[test]
    fn everything_is_read_again_every_three_hours_and_for_another_player() {
        let mut app = App::new(first_large());
        app.read();
        app.cost();
        // The site does not call a new name of a stash a change.
        app.after(170, |items, _| items[1].stash = "Another name".into());
        assert_eq!(page(&app.read())[1].stash, "Currency");
        assert_eq!(app.cost(), (1, 1));
        app.after(11, |_, _| {});
        assert_eq!(page(&app.read())[1].stash, "Another name");
        assert_eq!(app.cost(), (5, 11));
        app.after(20, |_, _| {});
        app.profile.league = "Standard".into();
        app.read();
        assert_eq!(app.cost(), (5, 11));
    }

    #[test]
    fn a_stash_that_takes_long_to_read_is_remembered_for_longer() {
        let mut app = App::new((0..250).map(|n| orb(n, "Orb", n + 1)).collect());
        app.read();
        app.cost();
        app.after(5 * 60, |_, _| {});
        app.read();
        assert_eq!(app.cost(), (1, 1));
    }

    /// A player who presses stop after so many reads.
    struct Impatient<'a>(&'a FakeHttp, usize);

    impl Clock for Impatient<'_> {
        fn now(&self) -> i64 {
            self.0.clock.now()
        }

        fn sleep(&self, milliseconds: i64) -> Answer<()> {
            if self.0.fetches() == self.1 {
                return Err(SourceError::Stopped);
            }
            self.0.clock.sleep(milliseconds)
        }
    }

    #[test]
    fn a_refresh_that_was_stopped_goes_on_where_it_was() {
        let mut app = App::new(first_large());
        let http = app.http.clone();
        let job = Job {
            clock: &Impatient(&http, 6),
            report: &|_| {},
        };
        assert_eq!(
            app.source.read(&app.profile, &job),
            Err(SourceError::Stopped)
        );
        assert_eq!(app.cost(), (3, 6));
        let read = app.read();
        assert_eq!((shown(&read), read.found, read.missing), (100, 232, 0));
        // One of these six looks for changes, the other five read the rest.
        assert_eq!(app.cost(), (5, 6));
    }

    #[test]
    fn whatever_happens_between_two_refreshes_the_page_is_right() {
        let mut random = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = |below: usize| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random as usize % below
        };
        let mut app = App::new(first_large());
        for round in 0..150 {
            let read = app.read();
            let items = app.http.site.lock().unwrap().items.clone();
            let mut fresh = App::new(items);
            fresh.http.site.lock().unwrap().untold = false;
            let fresh = fresh.read();
            assert_eq!(page(&read), page(&fresh), "round {round}");
            assert_eq!(
                (read.found, read.missing),
                (fresh.found, fresh.missing),
                "round {round}"
            );
            let changes = [0, 1, 3, 12, 150][next(5)];
            app.after(1 + next(30) as i64, |items, now| {
                for _ in 0..changes {
                    // The site is up to five minutes late.
                    let changed_at = now - next(300_000) as i64;
                    let (n, new) = (next(items.len()), 10_000 + round * 200 + next(200) as u32);
                    match next(5) {
                        0 => drop(items.remove(n)),
                        1 if items.iter().all(|item| item.id != new) => {
                            let kind = [
                                orb(new, "New orb", 1 + next(300) as u32),
                                gear(new, "Dump", ["Rare", "Unique"][next(2)]),
                                sale(new, "Magic", 1.0, "chaos"),
                            ];
                            let kind = kind[next(3)].clone();
                            items.push(FakeItem { changed_at, ..kind });
                        }
                        _ => {
                            let item = &mut items[n];
                            item.changed_at = changed_at;
                            if item.stack > 0 {
                                item.stack = 1 + next(500) as u32;
                            } else if let Some((amount, _)) = &mut item.price {
                                *amount += 1.0;
                            }
                        }
                    }
                }
            });
        }
        let site = app.http.site.lock().unwrap();
        assert_eq!(site.refused, 0);
    }
}
