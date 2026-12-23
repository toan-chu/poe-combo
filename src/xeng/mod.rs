//! XèngPOE: what the player's public Path of Exile 2 stashes are worth.
//!
//! The rest of the module only knows the types below, never where the data comes from.
//! Times are Unix milliseconds. Money is counted in Divine Orbs and converted when shown.

pub mod boxes;
pub mod button;
#[cfg(test)]
pub mod fake;
pub mod http;
pub mod icons;
pub mod layout;
pub mod limiter;
pub mod orbs;
pub mod prices;
pub mod rows;
pub mod setup;
pub mod store;
pub mod tables;
pub mod text;
pub mod trade;
pub mod value;
pub mod view;
pub mod worker;

pub type Answer<T> = Result<T, SourceError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
    /// Currency and every other stackable without a rarity.
    Other,
}

impl Rarity {
    /// Gear has no market price here. It is only listed while on sale in a Merchant's Tab.
    pub fn is_gear(self) -> bool {
        matches!(self, Self::Normal | Self::Magic | Self::Rare)
    }
}

/// The price a player put on an item. `currency` is the trade site's code, such as `divine`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub amount: f64,
    pub currency: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StashItem {
    pub id: String,
    pub stash: String,
    pub name: String,
    /// Empty for items without a name of their own.
    pub base: String,
    pub rarity: Rarity,
    pub corrupted: bool,
    pub quantity: u32,
    /// Only for normal, magic and rare gear in a Merchant's Tab.
    pub ask: Option<Ask>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StashRead {
    pub items: Vec<StashItem>,
    /// Every item the site counted, including those skipped on purpose.
    pub found: u32,
    /// Items the site counted but would not hand over.
    pub missing: u32,
}

/// One account in one league. Each pair has its own history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: i64,
    pub account: String,
    pub league: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceError {
    /// The player pressed stop.
    Stopped,
    Offline(String),
    /// Too many requests. No call is welcome before `until`.
    Limited {
        until: i64,
    },
    /// 401 or 403.
    Refused(u16),
    /// 400 or 404: the site does not know this account, league or price group.
    Rejected(String),
    /// The answer no longer has the known structure.
    Changed(String),
    /// The SQLite file could not be read or written.
    Storage(String),
}

impl From<rusqlite::Error> for SourceError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

/// What a running refresh is doing. `until` is when it goes on, while it waits for its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Searching {
        until: Option<i64>,
    },
    Reading {
        done: u32,
        total: u32,
        until: Option<i64>,
    },
    /// The trade site refused a call and takes no other before `until`.
    Blocked {
        until: i64,
    },
    Pricing,
}

impl Progress {
    /// When the refresh goes on, None unless it is waiting.
    pub fn until(self) -> Option<i64> {
        match self {
            Self::Searching { until } | Self::Reading { until, .. } => until,
            Self::Blocked { until } => Some(until),
            Self::Pricing => None,
        }
    }
}

pub trait Clock {
    fn now(&self) -> i64;
    /// Fails with `Stopped` as soon as the player presses stop, even for 0 ms.
    fn sleep(&self, milliseconds: i64) -> Answer<()>;
}

/// Time, the stop signal and progress reports of one refresh.
pub struct Job<'a> {
    pub clock: &'a dyn Clock,
    pub report: &'a dyn Fn(Progress),
}

pub trait StashSource {
    fn read(&mut self, profile: &Profile, job: &Job) -> Answer<StashRead>;
    /// What must not be forgotten when the app is closed, in the source's own words.
    fn notes(&self) -> String;
    /// Takes those notes back after a restart.
    fn recall(&mut self, notes: &str, now: i64);
}

#[derive(Clone, Debug, PartialEq)]
pub struct PriceEntry {
    pub name: String,
    /// Only uniques have one.
    pub base: String,
    pub variant: String,
    pub corrupted: bool,
    /// The trade site's code when the entry can be used to pay, such as `chaos`.
    pub code: String,
    pub icon_url: String,
    pub divine: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PriceFetch {
    Unchanged,
    New {
        etag: Option<String>,
        entries: Vec<PriceEntry>,
    },
}

pub trait PriceSource {
    /// One group of prices, such as `Currency`.
    fn fetch(&mut self, league: &str, kind: &str, etag: Option<&str>) -> Answer<PriceFetch>;
}
