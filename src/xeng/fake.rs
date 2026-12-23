//! A made-up trade site and a made-up poe.ninja. No real player's data.
use super::{http::*, *};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a check waits for the background thread before it gives up. Only a check that fails
/// takes this long. A refresh with new prices flushes the file some 55 times in a row, so on a
/// slow disk it takes many seconds.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// Sleeping only moves the hands forward.
#[derive(Clone, Default)]
pub struct FakeClock {
    pub now: Arc<AtomicI64>,
}

impl Clock for FakeClock {
    fn now(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }

    fn sleep(&self, milliseconds: i64) -> Answer<()> {
        self.now.fetch_add(milliseconds, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Clone)]
pub struct FakeItem {
    pub id: u32,
    pub stash: String,
    pub name: String,
    pub base: String,
    /// Empty for currency, which has no rarity on the site.
    pub rarity: &'static str,
    pub category: &'static str,
    /// 0 for gear, which has no stack size on the site.
    pub stack: u32,
    /// The item level, 0 for currency and gems.
    pub level: u32,
    /// When the site last noticed a change, by the fake clock.
    pub changed_at: i64,
    pub price: Option<(f64, &'static str)>,
    pub merchant: bool,
}

pub fn id(number: u32) -> String {
    format!("{number:064x}")
}

pub fn orb(id: u32, name: &str, stack: u32) -> FakeItem {
    FakeItem {
        id,
        stash: "Currency".into(),
        name: String::new(),
        base: name.into(),
        rarity: "",
        category: "currency",
        stack,
        level: 0,
        changed_at: 0,
        price: None,
        merchant: false,
    }
}

pub fn gear(id: u32, stash: &str, rarity: &'static str) -> FakeItem {
    FakeItem {
        id,
        stash: stash.into(),
        name: format!("Item {id}"),
        base: "Sapphire Ring".into(),
        rarity,
        category: "accessory.ring",
        stack: 0,
        level: 80,
        changed_at: 0,
        price: None,
        merchant: false,
    }
}

/// Gear with an asking price in a Merchant's Tab.
pub fn sale(id: u32, rarity: &'static str, amount: f64, code: &'static str) -> FakeItem {
    FakeItem {
        price: Some((amount, code)),
        merchant: true,
        ..gear(id, "Shop 1", rarity)
    }
}

pub fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> Response {
    let headers = headers
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    Response {
        status,
        headers,
        body: body.into(),
    }
}

/// A plain 22 × 22 picture.
pub fn webp() -> Vec<u8> {
    let mut file = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgba8(22, 22)
        .write_to(&mut file, image::ImageFormat::WebP)
        .unwrap();
    file.into_inner()
}

/// Something the player does with the stash.
pub type Act = fn(&mut Vec<FakeItem>);

#[derive(Default)]
pub struct FakeSite {
    pub items: Vec<FakeItem>,
    /// Items taken away after the search: reading them gives null.
    pub gone: HashSet<u32>,
    /// Served one by one to the next calls to the trade site.
    pub answers: Vec<Response>,
    /// A search as its JSON body, a read as "fetch", anything else as its address.
    pub calls: Vec<String>,
    /// The fullest any rate limit window has ever been, 1.0 being the site's own limit.
    pub peak: f64,
    pub ninja_down: bool,
    /// The site no longer sorts by the date of the last change, without saying so.
    pub undated: bool,
    /// What the player does as soon as that many searches have been answered.
    pub meanwhile: Option<(usize, Act)>,
    /// The site also has limits that it never tells, and blocks every call for ten minutes.
    pub untold: bool,
    /// The calls to block for ten minutes, counted from 1.
    pub block_at: Vec<usize>,
    /// How many calls were refused because of that.
    pub refused: usize,
    blocked_until: i64,
    sent: [Vec<i64>; 2],
}

fn date(milliseconds: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp_millis(milliseconds).unwrap()
}

/// Each call takes 400 ms on the fake clock.
#[derive(Clone, Default)]
pub struct FakeHttp {
    pub site: Arc<Mutex<FakeSite>>,
    pub clock: FakeClock,
}

impl FakeHttp {
    pub fn with(items: Vec<FakeItem>) -> Self {
        let http = Self::default();
        http.site.lock().unwrap().items = items;
        http
    }

    pub fn answer_with(&self, answers: Vec<Response>) {
        self.site.lock().unwrap().answers = answers;
    }

    pub fn searches(&self) -> usize {
        let site = self.site.lock().unwrap();
        site.calls
            .iter()
            .filter(|call| call.starts_with('{'))
            .count()
    }

    pub fn fetches(&self) -> usize {
        let site = self.site.lock().unwrap();
        site.calls.iter().filter(|call| *call == "fetch").count()
    }
}

impl Http for FakeHttp {
    fn send(&mut self, request: &Request) -> Result<Response, String> {
        let mut site = self.site.lock().unwrap();
        let now = self.clock.now();
        self.clock.sleep(400).unwrap();
        if !request.url.starts_with("https://www.pathofexile.com/") {
            site.calls.push(request.url.clone());
            return if site.ninja_down {
                Err("the site is down".into())
            } else {
                Ok(ninja(&request.url))
            };
        }
        let reading = request.url.contains("/fetch/");
        site.calls.push(match &request.body {
            Some(body) if !reading => body.clone(),
            _ => "fetch".into(),
        });
        if !site.answers.is_empty() {
            return Ok(site.answers.remove(0));
        }
        if site.blocks(now) {
            site.refused += 1;
            let why = r#"{"error":{"code":3,"message":"Rate limit exceeded"}}"#;
            return Ok(reply(429, &[("Retry-After", "600")], why));
        }
        let headers = site.count(usize::from(reading), now);
        let body = if reading {
            site.read(&request.url)
        } else {
            site.search(request.body.as_ref().expect("a search has a body"))
        };
        if let Some((searches, act)) = site.meanwhile
            && !reading
            && searches == site.sent[0].len()
        {
            act(&mut site.items);
        }
        Ok(Response {
            status: 200,
            headers,
            body: body.to_string().into_bytes(),
        })
    }
}

/// The limits measured on the real site, as calls per seconds: searches, then reads.
const LIMITS: [&[(usize, i64)]; 2] = [
    &[(5, 10), (15, 60), (30, 300), (600, 21_600)],
    &[(12, 4), (16, 12), (50, 300), (1_000, 21_600)],
];
/// For searches and reads together, as far as anyone can tell.
const UNTOLD: [(usize, i64); 2] = [(30, 600), (94, 5_280)];

impl FakeSite {
    fn blocks(&mut self, now: i64) -> bool {
        let too_many = |(most, seconds): &(usize, i64)| {
            let since = now - seconds * 1000;
            self.sent.iter().flatten().filter(|at| **at > since).count() >= *most
        };
        let too_many = self.untold && UNTOLD.iter().any(too_many);
        if too_many || self.block_at.contains(&self.calls.len()) {
            self.blocked_until = self.blocked_until.max(now + 600_000);
        }
        now < self.blocked_until
    }

    fn count(&mut self, lane: usize, now: i64) -> Vec<(String, String)> {
        self.sent[lane].push(now);
        let (mut limits, mut state) = (vec![], vec![]);
        for (most, seconds) in LIMITS[lane] {
            let since = now - seconds * 1000;
            let used = self.sent[lane].iter().filter(|at| **at > since).count();
            self.peak = self.peak.max(used as f64 / *most as f64);
            limits.push(format!("{most}:{seconds}:60"));
            state.push(format!("{used}:{seconds}:0"));
        }
        vec![
            (
                "Date".into(),
                date(now).format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
            ),
            ("X-Rate-Limit-Rules".into(), "Ip".into()),
            ("X-Rate-Limit-Ip".into(), limits.join(",")),
            ("X-Rate-Limit-Ip-State".into(), state.join(",")),
        ]
    }

    fn search(&self, body: &str) -> Value {
        let asked: Value = serde_json::from_str(body).unwrap();
        let filters = &asked["query"]["filters"];
        let kind = &filters["type_filters"]["filters"];
        let any_price = filters["trade_filters"]["filters"]["sale_type"]["option"] == "any";
        let anywhere = asked["query"]["status"]["option"] == "any";
        let range = |asked: &Value| {
            asked["min"].as_u64().unwrap_or(0)..=asked["max"].as_u64().unwrap_or(u64::MAX)
        };
        let stack = range(&filters["misc_filters"]["filters"]["stack_size"]);
        let level = range(&kind["ilvl"]);
        let mut found: Vec<&FakeItem> = self
            .items
            .iter()
            .filter(|item| anywhere || item.merchant)
            .filter(|item| any_price || item.price.is_some())
            .filter(|item| match kind["rarity"]["option"].as_str() {
                Some("nonunique") => item.rarity != "Unique",
                Some(rarity) => item.rarity.eq_ignore_ascii_case(rarity),
                None => true,
            })
            .filter(|item| match kind["category"]["option"].as_str() {
                Some(category) => {
                    item.category == category || item.category.starts_with(&format!("{category}."))
                }
                None => true,
            })
            .filter(|item| stack.contains(&u64::from(item.stack)))
            .filter(|item| level.contains(&u64::from(item.level)))
            .collect();
        let number = |item: &FakeItem| match asked["sort"].as_object().unwrap().iter().next() {
            Some((by, order)) if by == "stack_size" && order == "asc" => i64::from(item.stack),
            Some((by, order)) if by == "ilvl" && order == "asc" => i64::from(item.level),
            Some((by, _)) if by == "indexed" && self.undated => 0,
            Some((by, order)) if by == "indexed" && order == "desc" => -item.changed_at,
            other => panic!("never tried on the real site: {other:?}"),
        };
        // Equals come in no particular order, and in another one with every search.
        let turn = self.sent[0].len() as u64 * 7_919;
        found.sort_by_key(|item| {
            let order = (u64::from(item.id) + turn).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            (number(item), order >> 32)
        });
        let shown: Vec<String> = found.iter().take(100).map(|item| id(item.id)).collect();
        json!({"id": "Q", "total": found.len(), "result": shown})
    }

    fn read(&self, url: &str) -> Value {
        let list = url.split("/fetch/").nth(1).unwrap();
        let ids: Vec<&str> = list.split('?').next().unwrap().split(',').collect();
        assert!(
            ids.len() <= 10,
            "the site reads at most ten items at a time"
        );
        let result = ids.iter().map(|wanted| {
            let number = u32::from_str_radix(&wanted[56..], 16).unwrap();
            let item = self.items.iter().find(|item| item.id == number);
            let item = item.expect("only ids from a search are read");
            if self.gone.contains(&item.id) {
                return Value::Null;
            }
            let mut listing = json!({
                "stash": {"name": item.stash},
                "indexed": date(item.changed_at).to_rfc3339(),
            });
            if let Some((amount, currency)) = item.price {
                listing["price"] = json!({"type": "~b/o", "amount": amount, "currency": currency});
            }
            if item.merchant {
                listing["fee"] = json!(150);
            }
            let mut details = json!({
                "name": item.name,
                "typeLine": item.base,
                "baseType": item.base,
                "ilvl": item.level,
            });
            if item.rarity.is_empty() {
                details["frameTypeId"] = json!("Currency");
            } else {
                details["frameTypeId"] = json!(item.rarity);
                details["rarity"] = json!(item.rarity);
            }
            if item.stack > 0 {
                details["stackSize"] = json!(item.stack);
            }
            json!({"id": wanted, "listing": listing, "item": details})
        });
        json!({"result": result.collect::<Vec<_>>()})
    }
}

/// poe.ninja and the two picture hosts. Chaos Orb's icon sits on a host the app must not call.
fn ninja(url: &str) -> Response {
    let body = if url.ends_with("/leagues") {
        json!([{"id": "Conquerors of Wraeclast"}, {"id": "Standard"}])
    } else if url.contains("type=Currency") {
        json!({
            "core": {"primary": "divine"},
            "items": [
                {"id": "divine", "name": "Divine Orb", "image": "https://assets.poe.ninja/d.webp"},
                {"id": "chaos", "name": "Chaos Orb", "image": "https://evil.example/c.webp"},
            ],
            "lines": [{"id": "divine", "primaryValue": 1.0}, {"id": "chaos", "primaryValue": 0.04}],
        })
    } else if url.contains("/overview") {
        json!({"core": {"primary": "divine"}, "items": [], "lines": []})
    } else {
        return Response {
            status: 200,
            headers: vec![],
            body: webp(),
        };
    };
    reply(200, &[("ETag", "e1")], &body.to_string())
}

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

impl FakeHttp {
    /// Every connection the worker opens leads to this same site.
    pub fn connect(&self) -> worker::Connect {
        let http = self.clone();
        Arc::new(move || Box::new(http.clone()))
    }
}
