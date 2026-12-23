//! Refreshes the stash on a thread of its own, so neither the page nor the combo waits for a site.

use super::http::Http;
use super::icons::fetch_missing;
use super::prices::{NinjaPrices, PriceTable, current_prices};
use super::store::Store;
use super::trade::TradeSource;
use super::value::{Snapshot, appraise};
use super::*;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Opens a new way to the network, so that no thread waits for the calls of another.
pub type Connect = Arc<dyn Fn() -> Box<dyn Http> + Send + Sync>;
/// Called after every event, so the page draws itself again.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Leagues(Answer<Vec<String>>),
    Progress(Progress),
    /// The numbers are in the store.
    Saved,
    /// There has never been a price, so these numbers are shown but not saved.
    Unpriced(Snapshot),
    /// The site found nothing at all.
    Empty,
    Failed(SourceError),
    IconSaved,
}

/// The setting that tells when the trade site may be called again, even after a restart.
pub const BLOCKED_UNTIL: &str = "trade_blocked_until";
/// The setting that tells when the site asked for that pause.
const BLOCKED_AT: &str = "trade_blocked_at";
/// The setting with what the source of the stashes has to remember.
const NOTES: &str = "trade_notes";
/// Written next to every refresh, for when stashes come from another place too.
const SOURCE: &str = "trade";

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// One whole refresh, run on the thread that calls it.
pub struct Engine {
    store: Store,
    stash: Box<dyn StashSource + Send>,
    prices: Box<dyn PriceSource + Send>,
    pictures: Box<dyn Http>,
}

impl Engine {
    pub fn new(store: Store, connect: &Connect) -> Self {
        let mut stash = TradeSource::new(connect());
        if let Ok(Some(notes)) = store.setting(NOTES) {
            stash.recall(&notes, now_ms());
        }
        Self {
            store,
            stash: Box::new(stash),
            prices: Box::new(NinjaPrices::new(connect())),
            pictures: connect(),
        }
    }

    pub fn run(&mut self, profile: &Profile, clock: &dyn Clock, emit: &dyn Fn(Event)) {
        let report = |progress| emit(Event::Progress(progress));
        let job = Job {
            clock,
            report: &report,
        };
        if let Err(error) = self.refresh(profile, &job, emit) {
            emit(Event::Failed(error));
        }
    }

    fn refresh(&mut self, profile: &Profile, job: &Job, emit: &dyn Fn(Event)) -> Answer<()> {
        let read = self.read_stash(profile, job)?;
        if read.found == 0 {
            emit(Event::Empty);
            return Ok(());
        }
        let with_uniques = read.items.iter().any(|item| item.rarity == Rarity::Unique);
        let prices = current_prices(
            &mut self.store,
            self.prices.as_mut(),
            &profile.league,
            with_uniques,
            job,
        );
        let prices = match prices {
            Ok(prices) => prices,
            Err(error @ (SourceError::Stopped | SourceError::Storage(_))) => return Err(error),
            Err(_) => {
                let shown = appraise(&read, &PriceTable::default(), job.clock.now());
                emit(Event::Unpriced(shown));
                return Ok(());
            }
        };
        let snapshot = appraise(&read, &prices, job.clock.now());
        let refresh = self.store.save_snapshot(profile.id, SOURCE, &snapshot)?;
        emit(Event::Saved);
        let icons = fetch_missing(&self.store, self.pictures.as_mut(), refresh, job, &|| {
            emit(Event::IconSaved);
        });
        match icons {
            // The numbers are safe. The other icons come with the next refresh.
            Err(SourceError::Stopped) => Ok(()),
            done => done,
        }
    }

    /// Sits out a pause from before the app was restarted, and remembers every new one.
    fn read_stash(&mut self, profile: &Profile, job: &Job) -> Answer<StashRead> {
        let now = job.clock.now();
        if let Some(until) = self.blocked_until(now)? {
            (job.report)(Progress::Blocked { until });
            job.clock.sleep(until - now)?;
        }
        let Self { store, stash, .. } = self;
        let report = |progress| {
            if let Progress::Blocked { until } = progress {
                // The source sits it out in any case. Only a restart would not know about it.
                let _ = block(store, job.clock.now(), until);
            }
            (job.report)(progress);
        };
        let job = Job {
            clock: job.clock,
            report: &report,
        };
        let read = stash.read(profile, &job);
        store.set_setting(NOTES, &stash.notes())?;
        read
    }

    /// The end of a pause the trade site asked for, now or before the app was restarted.
    fn blocked_until(&self, now: i64) -> Answer<Option<i64>> {
        let (at, until) = (self.time(BLOCKED_AT)?, self.time(BLOCKED_UNTIL)?);
        let Some(until) = until.filter(|until| *until > now) else {
            return Ok(None);
        };
        match at {
            // The computer's clock was set back since: the same pause, counted from now.
            Some(at) if at > now => {
                let until = now + (until - at);
                block(&self.store, now, until)?;
                Ok(Some(until))
            }
            _ => Ok(Some(until)),
        }
    }

    fn time(&self, key: &str) -> Answer<Option<i64>> {
        let time = self.store.setting(key)?;
        Ok(time.and_then(|time| time.parse().ok()))
    }
}

fn block(store: &Store, at: i64, until: i64) -> Answer<()> {
    store.set_setting(BLOCKED_AT, &at.to_string())?;
    store.set_setting(BLOCKED_UNTIL, &until.to_string())
}

/// The last refresh that was told to stop. Every one before it has to stop too.
#[derive(Default)]
struct StopSign {
    run: Mutex<u64>,
    raised: Condvar,
}

/// Real time for one refresh.
struct RunClock {
    run: u64,
    stop: Arc<StopSign>,
}

impl Clock for RunClock {
    fn now(&self) -> i64 {
        now_ms()
    }

    fn sleep(&self, milliseconds: i64) -> Answer<()> {
        let start = Instant::now();
        let mut stopped = self.stop.run.lock().expect("stop sign");
        while *stopped < self.run {
            let left = milliseconds - start.elapsed().as_millis() as i64;
            if left <= 0 {
                return Ok(());
            }
            // Short naps, since a long one would not notice that the computer was asleep.
            let nap = Duration::from_millis(left.min(1_000) as u64);
            (stopped, _) = self
                .stop
                .raised
                .wait_timeout(stopped, nap)
                .expect("stop sign");
        }
        Err(SourceError::Stopped)
    }
}

/// The background thread, for as long as the page needs it. Dropping it stops the refresh
/// without waiting for a call that is still on its way.
pub struct Worker {
    jobs: Sender<(u64, Profile)>,
    /// Every event with the number of its refresh, 0 for the leagues.
    events: Receiver<(u64, Event)>,
    sender: Sender<(u64, Event)>,
    connect: Connect,
    wake: Wake,
    stop: Arc<StopSign>,
    latest: u64,
}

impl Worker {
    pub fn start(database: &Path, connect: Connect, wake: Wake) -> Answer<Self> {
        let mut engine = Engine::new(Store::open(database)?, &connect);
        let (jobs, queue) = channel::<(u64, Profile)>();
        let (sender, events) = channel();
        let worker = Self {
            jobs,
            events,
            sender,
            connect,
            wake,
            stop: Arc::default(),
            latest: 0,
        };
        let (sender, wake, stop) = (
            worker.sender.clone(),
            worker.wake.clone(),
            worker.stop.clone(),
        );
        thread::Builder::new()
            .name("xeng-worker".into())
            .spawn(move || {
                for (run, profile) in queue {
                    let clock = RunClock {
                        run,
                        stop: stop.clone(),
                    };
                    engine.run(&profile, &clock, &|event| {
                        // Nobody listens any more once the page is gone.
                        let _ = sender.send((run, event));
                        wake();
                    });
                }
            })
            .map_err(|error| SourceError::Storage(error.to_string()))?;
        Ok(worker)
    }

    /// Stops the refresh before it, if there is one, and starts a new one.
    pub fn refresh(&mut self, profile: &Profile) {
        self.stop();
        self.latest += 1;
        let _ = self.jobs.send((self.latest, profile.clone()));
    }

    /// Stops the running refresh and the one that waits for its turn.
    pub fn stop(&self) {
        *self.stop.run.lock().expect("stop sign") = self.latest;
        self.stop.raised.notify_all();
    }

    /// Asks poe.ninja for the leagues on a thread of its own, even while a refresh waits.
    pub fn leagues(&self) {
        let (connect, sender, wake) =
            (self.connect.clone(), self.sender.clone(), self.wake.clone());
        thread::spawn(move || {
            let leagues = NinjaPrices::new(connect()).leagues();
            let _ = sender.send((0, Event::Leagues(leagues)));
            wake();
        });
    }

    /// What happened since the last call, without the refreshes that were replaced.
    pub fn events(&self) -> Vec<Event> {
        self.events
            .try_iter()
            .filter(|(run, _)| *run == 0 || *run == self.latest)
            .map(|(_, event)| event)
            .collect()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xeng::{fake::*, value::total};
    use std::{
        cell::RefCell,
        sync::Arc,
        time::{Duration, Instant},
    };

    fn engine(items: Vec<FakeItem>) -> (FakeHttp, Engine, Profile) {
        let (http, store) = (FakeHttp::with(items), Store::in_memory());
        let profile = store
            .profile("Ten#1234", "Conquerors of Wraeclast")
            .unwrap();
        let engine = Engine::new(store, &http.connect());
        (http, engine, profile)
    }

    fn run(engine: &mut Engine, profile: &Profile, clock: &dyn Clock) -> Vec<Event> {
        let seen = RefCell::new(vec![]);
        engine.run(profile, clock, &|event| seen.borrow_mut().push(event));
        seen.into_inner()
    }

    #[test]
    fn a_refresh_saves_first_and_then_fetches_icons_once() {
        let (http, mut engine, profile) = engine(vec![
            orb(1, "Divine Orb", 1),
            orb(2, "Chaos Orb", 50),
            sale(3, "Rare", 5.0, "divine"),
        ]);
        let seen = run(&mut engine, &profile, &http.clock);
        let at = |wanted: &Event| seen.iter().position(|event| event == wanted).unwrap();
        assert!(at(&Event::Saved) < at(&Event::IconSaved));
        let mut site = http.site.lock().unwrap(); // same item ids, new stack and new asking price
        (site.items[0].stack, site.items[2].price) = (3, Some((7.0, "divine")));
        drop(site);
        run(&mut engine, &profile, &http.clock);
        let icons = http
            .site
            .lock()
            .unwrap()
            .calls
            .iter()
            .filter(|call| call.ends_with(".webp"))
            .count();
        assert_eq!(
            (icons, engine.store.history(profile.id).unwrap().len()),
            (1, 2)
        );
        let latest = engine.store.snapshot(profile.id, 0).unwrap().unwrap();
        assert_eq!(
            (
                latest.list[0].quantity,
                total(&latest.list),
                latest.sale[0].unit
            ),
            (3, 5.0, Some(7.0))
        );
    }

    #[test]
    fn too_many_requests_waits_and_finishes_by_itself() {
        let (http, mut engine, profile) = engine(vec![orb(1, "Divine Orb", 1)]);
        http.answer_with(vec![reply(429, &[("Retry-After", "120")], "")]);
        let seen = run(&mut engine, &profile, &http.clock);
        assert!(
            seen.contains(&Event::Progress(Progress::Blocked { until: 120_400 }))
                && seen.contains(&Event::Saved)
        );
        assert_eq!(
            engine.store.setting(BLOCKED_UNTIL).unwrap().as_deref(),
            Some("120400")
        );
    }

    #[test]
    fn a_block_in_the_middle_does_not_start_the_reading_over() {
        let items = (0..80).map(|n| orb(n, &format!("Orb {n}"), 1)).collect();
        let (http, mut engine, profile) = engine(items);
        http.site.lock().unwrap().block_at = vec![6];
        let seen = run(&mut engine, &profile, &http.clock);
        assert!(seen.contains(&Event::Saved), "{seen:?}");
        let refused = http.site.lock().unwrap().refused;
        assert_eq!((refused, http.fetches()), (1, 8 + refused));
    }

    #[test]
    fn a_third_refusal_in_a_row_ends_the_refresh() {
        let (http, mut engine, profile) = engine(vec![orb(1, "Divine Orb", 1)]);
        http.answer_with(vec![reply(429, &[("Retry-After", "120")], ""); 3]);
        let seen = run(&mut engine, &profile, &http.clock);
        assert_eq!(
            seen.last(),
            Some(&Event::Failed(SourceError::Limited { until: 361_200 }))
        );
        assert_eq!(http.searches(), 3);
    }

    #[test]
    fn a_block_from_an_earlier_run_is_waited_out_before_any_call() {
        let (http, mut engine, profile) = engine(vec![]);
        engine.store.set_setting(BLOCKED_UNTIL, "60000").unwrap();
        http.answer_with(vec![reply(403, &[], "")]);
        let seen = run(&mut engine, &profile, &http.clock);
        assert_eq!(
            seen,
            [
                Event::Progress(Progress::Blocked { until: 60_000 }),
                Event::Progress(Progress::Searching { until: None }),
                Event::Failed(SourceError::Refused(403)),
            ]
        );
        assert_eq!(http.clock.now(), 60_400);
    }

    #[test]
    fn opening_the_app_over_and_over_does_not_get_the_player_blocked() {
        let items = (0..80).map(|n| orb(n, &format!("Orb {n}"), 1)).collect();
        let (http, mut engine, profile) = engine(items);
        http.site.lock().unwrap().untold = true;
        for _ in 0..12 {
            let seen = run(&mut engine, &profile, &http.clock);
            assert!(seen.contains(&Event::Saved), "{seen:?}");
            engine = Engine::new(engine.store, &http.connect());
        }
        assert_eq!(http.site.lock().unwrap().refused, 0);
    }

    #[test]
    fn nothing_public_and_no_prices_both_leave_the_history_alone() {
        let (http, mut engine, profile) = engine(vec![]);
        assert_eq!(
            run(&mut engine, &profile, &http.clock).last(),
            Some(&Event::Empty)
        );
        let mut site = http.site.lock().unwrap();
        (site.items, site.ninja_down) = (vec![orb(1, "Divine Orb", 3)], true);
        drop(site);
        let seen = run(&mut engine, &profile, &http.clock);
        let Some(Event::Unpriced(shown)) = seen.last() else {
            panic!("{seen:?}")
        };
        assert_eq!((shown.list[0].quantity, shown.list[0].unit), (3, None));
        assert!(engine.store.history(profile.id).unwrap().is_empty());
    }

    fn wait_for(worker: &Worker, wanted: impl Fn(&Event) -> bool) -> Vec<Event> {
        let (start, mut seen) = (Instant::now(), vec![]);
        while !seen.iter().any(&wanted) {
            assert!(start.elapsed() < Duration::from_secs(5), "{seen:?}");
            seen.extend(worker.events());
            std::thread::sleep(Duration::from_millis(5));
        }
        seen
    }

    #[test]
    fn stopping_ends_a_long_wait_and_a_queued_refresh_while_leagues_still_answer() {
        let file = std::env::temp_dir().join(format!("xeng-worker-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(&file).unwrap();
        let profile = store.profile("Ten#1234", "Standard").unwrap();
        store
            .set_setting(BLOCKED_UNTIL, &(now_ms() + 600_000).to_string())
            .unwrap();
        let http = FakeHttp::with(vec![orb(1, "Divine Orb", 3)]);
        let mut worker = Worker::start(&file, http.connect(), Arc::new(|| {})).unwrap();
        let waiting = |event: &Event| matches!(event, Event::Progress(Progress::Blocked { .. }));

        worker.refresh(&profile);
        wait_for(&worker, waiting);
        worker.leagues();
        let seen = wait_for(&worker, |event| matches!(event, Event::Leagues(_)));
        assert_eq!(
            seen.last(),
            Some(&Event::Leagues(Ok(vec![
                "Conquerors of Wraeclast".into(),
                "Standard".into()
            ])))
        );

        let start = Instant::now();
        worker.refresh(&profile);
        worker.stop();
        wait_for(&worker, |event| {
            *event == Event::Failed(SourceError::Stopped)
        });
        assert_eq!(http.searches(), 0);

        worker.refresh(&profile);
        wait_for(&worker, waiting);
        drop(worker);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "leaving the app must not wait for the trade site"
        );
        assert!(store.history(profile.id).unwrap().is_empty());
        drop(store);
        // The thread closes the file on its own time.
        while std::fs::remove_file(&file).is_err() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!file.exists());
    }

    #[test]
    fn a_clock_set_back_does_not_stretch_a_block() {
        let (http, mut engine, profile) = engine(vec![orb(1, "Divine Orb", 1)]);
        http.clock.sleep(50_000_000).unwrap();
        http.answer_with(vec![reply(429, &[("Retry-After", "120")], ""); 3]);
        run(&mut engine, &profile, &http.clock);
        http.clock.sleep(-40_000_000).unwrap();
        let until = http.clock.now() + 120_000;
        let seen = run(&mut engine, &profile, &http.clock);
        assert_eq!(seen[0], Event::Progress(Progress::Blocked { until }));
        assert!(seen.contains(&Event::Saved));
    }

    /// Stops the refresh as soon as it is saved.
    struct Impatient<'a>(&'a FakeClock, &'a RefCell<Vec<Event>>);

    impl Clock for Impatient<'_> {
        fn now(&self) -> i64 {
            self.0.now()
        }

        fn sleep(&self, milliseconds: i64) -> Answer<()> {
            if self.1.borrow().contains(&Event::Saved) {
                return Err(SourceError::Stopped);
            }
            self.0.sleep(milliseconds)
        }
    }

    #[test]
    fn stopping_the_icons_does_not_turn_a_saved_refresh_into_a_failed_one() {
        let (http, mut engine, profile) = engine(vec![orb(1, "Divine Orb", 1)]);
        let seen = RefCell::new(vec![]);
        engine.run(&profile, &Impatient(&http.clock, &seen), &|event| {
            seen.borrow_mut().push(event);
        });
        assert_eq!(seen.borrow().last(), Some(&Event::Saved));
    }
}
