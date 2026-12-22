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
