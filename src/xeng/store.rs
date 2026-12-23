//! Everything XèngPOE keeps between two starts, in one SQLite file next to `settings.json`.
//!
//! It holds the account name and a list of the player's items, but no password, cookie or token.

use super::prices::PriceTable;
use super::text::Unit;
use super::value::{Line, Snapshot, total, unpriced};
use super::*;
use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

const SCHEMA: &str = include_str!("schema.sql");
const SCHEMA_VERSION: i64 = 1;

pub struct Store {
    db: Connection,
}

/// One refresh as the chart needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub finished_at: i64,
    pub total_divine: f64,
    pub chaos_per_divine: f64,
}

/// When a group of prices was last confirmed, and the tag to ask for changes with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriceState {
    pub etag: Option<String>,
    pub fetched_at: i64,
}

/// The two lists of the page remember their folded stashes apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListBox {
    List,
    Sale,
}

impl ListBox {
    fn key(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Sale => "sale",
        }
    }
}

impl Store {
    pub fn open(path: &Path) -> Answer<Self> {
        // For an empty path SQLite would quietly keep everything in a temporary file.
        if path.as_os_str().is_empty() {
            return Err(SourceError::Storage(
                "không có thư mục Local AppData".into(),
            ));
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .map_err(|error| SourceError::Storage(error.to_string()))?;
        }
        Self::prepare(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn prepare(db: Connection) -> Answer<Self> {
        // The page and the background thread each have their own connection.
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "foreign_keys", true)?;
        match db.query_row("PRAGMA user_version", [], |row| row.get(0))? {
            0 => db.execute_batch(&format!("BEGIN IMMEDIATE; {SCHEMA} COMMIT;"))?,
            SCHEMA_VERSION => {}
            _ => {
                let reason = "file này của bản ứng dụng mới hơn";
                return Err(SourceError::Storage(reason.into()));
            }
        }
        Ok(Self { db })
    }

    fn one<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnOnce(&Row) -> rusqlite::Result<T>,
    ) -> Answer<Option<T>> {
        Ok(self.db.query_row(sql, params, read).optional()?)
    }

    fn all<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Answer<Vec<T>> {
        let mut statement = self.db.prepare(sql)?;
        let rows = statement.query_map(params, read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn setting(&self, key: &str) -> Answer<Option<String>> {
        self.one("SELECT value FROM setting WHERE key = ?1", [key], |row| {
            row.get(0)
        })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Answer<()> {
        self.db.execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// The profile of an account in a league, created on first use.
    pub fn profile(&self, account: &str, league: &str) -> Answer<Profile> {
        self.db.execute(
            "INSERT OR IGNORE INTO profile (account, league) VALUES (?1, ?2)",
            [account, league],
        )?;
        Ok(self.db.query_row(
            "SELECT id, account, league FROM profile WHERE account = ?1 AND league = ?2",
            [account, league],
            read_profile,
        )?)
    }

    pub fn profile_by_id(&self, id: i64) -> Answer<Option<Profile>> {
        self.one(
            "SELECT id, account, league FROM profile WHERE id = ?1",
            [id],
            read_profile,
        )
    }

    /// Saves everything or nothing, and returns the id of the refresh.
    pub fn save_snapshot(
        &mut self,
        profile: i64,
        source: &str,
        snapshot: &Snapshot,
    ) -> Answer<i64> {
        let transaction = self.db.transaction()?;
        transaction.execute(
            "INSERT INTO refresh (profile_id, source, finished_at, priced_at, chaos_per_divine,
                                  total_divine, unpriced_count, missing_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                profile,
                source,
                snapshot.finished_at,
                snapshot.priced_at,
                snapshot.chaos_per_divine,
                total(&snapshot.list),
                unpriced(&snapshot.list) as i64,
                snapshot.missing,
            ],
        )?;
        let refresh = transaction.last_insert_rowid();
        {
            let mut add_icon =
                transaction.prepare("INSERT OR IGNORE INTO icon (url) VALUES (?1)")?;
            let mut find_icon = transaction.prepare("SELECT id FROM icon WHERE url = ?1")?;
            let mut add_line = transaction.prepare(
                "INSERT INTO refresh_line (refresh_id, line, stash, item, base, is_unique,
                                           quantity, unit_divine, approximate, icon_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            for (number, line) in snapshot.list.iter().enumerate() {
                let mut icon: Option<i64> = None;
                if !line.icon_url.is_empty() {
                    add_icon.execute([&line.icon_url])?;
                    icon = Some(find_icon.query_row([&line.icon_url], |row| row.get(0))?);
                }
                add_line.execute(params![
                    refresh,
                    number as i64,
                    line.stash,
                    line.name,
                    line.base,
                    line.rarity == Rarity::Unique,
                    line.quantity,
                    line.unit,
                    line.approximate,
                    icon,
                ])?;
            }
            let mut add_sale = transaction.prepare(
                "INSERT INTO sale_line (refresh_id, line, stash, item, base, rarity,
                                        ask_amount, ask_currency, ask_divine)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for (number, line) in snapshot.sale.iter().enumerate() {
                let Some(ask) = &line.ask else { continue };
                add_sale.execute(params![
                    refresh,
                    number as i64,
                    line.stash,
                    line.name,
                    line.base,
                    rarity_name(line.rarity),
                    ask.amount,
                    ask.currency,
                    line.unit,
                ])?;
            }
        }
        transaction.commit()?;
        Ok(refresh)
    }

    /// The refresh `back` places before the newest one. The newest is the last one saved, even
    /// when the computer's clock was set back in between.
    pub fn snapshot(&self, profile: i64, back: u32) -> Answer<Option<Snapshot>> {
        let found = self.one(
            "SELECT id, finished_at, priced_at, chaos_per_divine, missing_count FROM refresh
             WHERE profile_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2",
            params![profile, back],
            |row| {
                Ok(Snapshot {
                    id: row.get(0)?,
                    finished_at: row.get(1)?,
                    priced_at: row.get(2)?,
                    chaos_per_divine: row.get(3)?,
                    missing: row.get(4)?,
                    ..Snapshot::default()
                })
            },
        )?;
        let Some(mut snapshot) = found else {
            return Ok(None);
        };
        snapshot.list = self.all(
            "SELECT stash, item, base, is_unique, quantity, unit_divine, approximate,
                    COALESCE(url, '')
             FROM refresh_line LEFT JOIN icon ON icon.id = icon_id
             WHERE refresh_id = ?1 ORDER BY line",
            [snapshot.id],
            |row| {
                let unique: bool = row.get(3)?;
                Ok(Line {
                    stash: row.get(0)?,
                    name: row.get(1)?,
                    base: row.get(2)?,
                    rarity: if unique {
                        Rarity::Unique
                    } else {
                        Rarity::Other
                    },
                    quantity: row.get(4)?,
                    unit: row.get(5)?,
                    approximate: row.get(6)?,
                    ask: None,
                    icon_url: row.get(7)?,
                })
            },
        )?;
        snapshot.sale = self.all(
            "SELECT stash, item, base, rarity, ask_amount, ask_currency, ask_divine
             FROM sale_line WHERE refresh_id = ?1 ORDER BY line",
            [snapshot.id],
            |row| {
                let rarity: String = row.get(3)?;
                Ok(Line {
                    stash: row.get(0)?,
                    name: row.get(1)?,
                    base: row.get(2)?,
                    rarity: rarity_from(&rarity),
                    quantity: 1,
                    unit: row.get(6)?,
                    approximate: false,
                    ask: Some(Ask {
                        amount: row.get(4)?,
                        currency: row.get(5)?,
                    }),
                    icon_url: String::new(),
                })
            },
        )?;
        Ok(Some(snapshot))
    }

    /// Every refresh of a profile, in the order of the calendar.
    pub fn history(&self, profile: i64) -> Answer<Vec<Point>> {
        self.all(
            "SELECT finished_at, total_divine, chaos_per_divine FROM refresh
             WHERE profile_id = ?1 ORDER BY finished_at, id",
            [profile],
            |row| {
                Ok(Point {
                    finished_at: row.get(0)?,
                    total_divine: row.get(1)?,
                    chaos_per_divine: row.get(2)?,
                })
            },
        )
    }

    pub fn collapsed(&self, profile: i64, which: ListBox) -> Answer<HashSet<String>> {
        let stashes = self.all(
            "SELECT stash FROM collapsed WHERE profile_id = ?1 AND box = ?2",
            params![profile, which.key()],
            |row| row.get(0),
        )?;
        Ok(stashes.into_iter().collect())
    }

    pub fn set_collapsed(&self, profile: i64, which: ListBox, stash: &str, on: bool) -> Answer<()> {
        let sql = if on {
            "INSERT OR IGNORE INTO collapsed (profile_id, box, stash) VALUES (?1, ?2, ?3)"
        } else {
            "DELETE FROM collapsed WHERE profile_id = ?1 AND box = ?2 AND stash = ?3"
        };
        self.db.execute(sql, params![profile, which.key(), stash])?;
        Ok(())
    }

    pub fn price_state(&self, league: &str, kind: &str) -> Answer<Option<PriceState>> {
        self.one(
            "SELECT etag, fetched_at FROM price_fetch WHERE league = ?1 AND kind = ?2",
            [league, kind],
            |row| {
                Ok(PriceState {
                    etag: row.get(0)?,
                    fetched_at: row.get(1)?,
                })
            },
        )
    }

    /// Replaces one group of prices.
    pub fn save_prices(
        &mut self,
        league: &str,
        kind: &str,
        etag: Option<&str>,
        entries: &[PriceEntry],
        now: i64,
    ) -> Answer<()> {
        let transaction = self.db.transaction()?;
        transaction.execute(
            "DELETE FROM price WHERE league = ?1 AND kind = ?2",
            [league, kind],
        )?;
        {
            let mut add = transaction.prepare(
                "INSERT INTO price (league, kind, name, base, variant, corrupted, code, icon_url,
                                    divine)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT DO UPDATE SET divine = MIN(divine, excluded.divine)",
            )?;
            for entry in entries {
                add.execute(params![
                    league,
                    kind,
                    entry.name,
                    entry.base,
                    entry.variant,
                    entry.corrupted,
                    entry.code,
                    entry.icon_url,
                    entry.divine,
                ])?;
            }
        }
        transaction.execute(
            "INSERT INTO price_fetch (league, kind, etag, fetched_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (league, kind)
             DO UPDATE SET etag = excluded.etag, fetched_at = excluded.fetched_at",
            params![league, kind, etag, now],
        )?;
        Ok(transaction.commit()?)
    }

    /// The source says the prices have not changed: they are good for another while.
    pub fn touch_prices(&self, league: &str, kind: &str, now: i64) -> Answer<()> {
        self.db.execute(
            "UPDATE price_fetch SET fetched_at = ?3 WHERE league = ?1 AND kind = ?2",
            params![league, kind, now],
        )?;
        Ok(())
    }

    /// The prices of these groups, as old as the oldest of them.
    pub fn prices(&self, league: &str, kinds: &[&str]) -> Answer<PriceTable> {
        let mut table = PriceTable::default();
        let mut oldest: Option<i64> = None;
        for kind in kinds {
            let Some(state) = self.price_state(league, kind)? else {
                continue;
            };
            oldest = Some(oldest.map_or(state.fetched_at, |known| known.min(state.fetched_at)));
            table.entries.extend(self.all(
                "SELECT name, base, variant, corrupted, code, icon_url, divine FROM price
                 WHERE league = ?1 AND kind = ?2",
                [league, kind],
                |row| {
                    Ok(PriceEntry {
                        name: row.get(0)?,
                        base: row.get(1)?,
                        variant: row.get(2)?,
                        corrupted: row.get(3)?,
                        code: row.get(4)?,
                        icon_url: row.get(5)?,
                        divine: row.get(6)?,
                    })
                },
            )?);
        }
        table.fetched_at = oldest.unwrap_or_default();
        Ok(table)
    }

    /// The names behind the codes of asking prices, such as `divine` for Divine Orb.
    pub fn currency_names(&self, league: &str) -> Answer<HashMap<String, String>> {
        let names = self.all(
            "SELECT code, name FROM price WHERE league = ?1 AND code <> ''",
            [league],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(names.into_iter().collect())
    }

    /// The address of the picture of an orb, None before the first prices.
    pub fn orb_icon(&self, league: &str, unit: Unit) -> Answer<Option<String>> {
        self.one(
            "SELECT icon_url FROM price WHERE league = ?1 AND code = ?2 AND icon_url <> ''",
            [league, unit.code()],
            |row| row.get(0),
        )
    }

    /// Addresses of the icons one refresh still misses: first the two orbs, which are all over
    /// the page, then those of its lines in their order.
    pub fn wanted_icons(&self, refresh: i64) -> Answer<Vec<String>> {
        self.all(
            "SELECT url FROM (
               SELECT icon_url AS url, CASE code WHEN 'divine' THEN -2 ELSE -1 END AS line
               FROM price JOIN profile USING (league) JOIN refresh ON profile_id = profile.id
               WHERE refresh.id = ?1 AND code IN ('divine', 'chaos') AND icon_url <> ''
               UNION ALL
               SELECT url, line FROM refresh_line JOIN icon ON icon.id = icon_id
               WHERE refresh_id = ?1
             )
             WHERE url NOT IN (SELECT url FROM icon WHERE image IS NOT NULL)
             GROUP BY url ORDER BY MIN(line)",
            [refresh],
            |row| row.get(0),
        )
    }

    pub fn save_icon(&self, url: &str, image: &[u8]) -> Answer<()> {
        self.db.execute(
            "INSERT INTO icon (url, image) VALUES (?1, ?2)
             ON CONFLICT (url) DO UPDATE SET image = excluded.image",
            params![url, image],
        )?;
        Ok(())
    }

    pub fn icon(&self, url: &str) -> Answer<Option<Vec<u8>>> {
        let found = self.one("SELECT image FROM icon WHERE url = ?1", [url], |row| {
            row.get(0)
        })?;
        Ok(found.flatten())
    }
}

fn read_profile(row: &Row) -> rusqlite::Result<Profile> {
    Ok(Profile {
        id: row.get(0)?,
        account: row.get(1)?,
        league: row.get(2)?,
    })
}

fn rarity_name(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Normal => "normal",
        Rarity::Magic => "magic",
        Rarity::Rare => "rare",
        Rarity::Unique => "unique",
        Rarity::Other => "other",
    }
}

fn rarity_from(name: &str) -> Rarity {
    match name {
        "normal" => Rarity::Normal,
        "magic" => Rarity::Magic,
        "rare" => Rarity::Rare,
        "unique" => Rarity::Unique,
        _ => Rarity::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::fake::*;
    use std::path::{Path, PathBuf};

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("xeng-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder.join("PoECombo").join("xengpoe.db")
    }

    /// With both of its folders.
    fn remove(file: &Path) {
        std::fs::remove_dir_all(file.ancestors().nth(2).unwrap()).unwrap();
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
        remove(&file);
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
    fn both_orbs_have_a_picture_even_when_the_stash_holds_neither() {
        let mut store = Store::in_memory();
        let profile = store.profile("A#1", "Standard").unwrap().id;
        let icon = |store: &Store, unit| store.orb_icon("Standard", unit).unwrap();
        assert_eq!(icon(&store, Unit::Divine), None);
        store
            .save_prices("Standard", "Currency", None, &prices().entries, 8_000)
            .unwrap();
        let rune = snapshot(1_000, vec![line("C", "Rune", 1, None)]);
        let refresh = store.save_snapshot(profile, "trade", &rune).unwrap();
        let address = |name| format!("https://assets.poe.ninja/{name}.webp");
        let [divine, chaos, rune] = ["Divine Orb", "Chaos Orb", "Rune"].map(address);
        assert_eq!(icon(&store, Unit::Divine).as_ref(), Some(&divine));
        assert_eq!(icon(&store, Unit::Chaos).as_ref(), Some(&chaos));
        assert_eq!(
            store.wanted_icons(refresh).unwrap(),
            [divine.clone(), chaos.clone(), rune.clone()]
        );
        store.save_icon(&chaos, b"RIFF").unwrap();
        assert_eq!(store.wanted_icons(refresh).unwrap(), [divine, rune]);
        assert_eq!(store.icon(&chaos).unwrap().as_deref(), Some(&b"RIFF"[..]));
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
        remove(&file);
        // SQLite would quietly keep everything in a temporary file.
        assert!(matches!(
            Store::open(Path::new("")),
            Err(SourceError::Storage(_))
        ));
    }

    #[test]
    fn a_file_of_a_newer_app_is_refused_in_words_the_player_understands() {
        let file = temporary("newer");
        let db = Store::open(&file).unwrap().db;
        db.pragma_update(None, "user_version", 2).unwrap();
        drop(db);
        let Err(SourceError::Storage(reason)) = Store::open(&file) else {
            panic!("the newer file was opened")
        };
        assert_eq!(reason, "file này của bản ứng dụng mới hơn");
        remove(&file);
    }
}
