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
        seen.contains(&Event::Progress(Progress::Waiting { until: 120_400 }))
            && seen.contains(&Event::Saved)
    );
    assert_eq!(
        engine.store.setting(BLOCKED_UNTIL).unwrap().as_deref(),
        Some("120400")
    );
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
            Event::Progress(Progress::Waiting { until: 60_000 }),
            Event::Progress(Progress::Searching),
            Event::Failed(SourceError::Refused(403)),
        ]
    );
    assert_eq!(http.clock.now(), 60_400);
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
    let waiting = |event: &Event| matches!(event, Event::Progress(Progress::Waiting { .. }));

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
}
