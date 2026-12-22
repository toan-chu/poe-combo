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
