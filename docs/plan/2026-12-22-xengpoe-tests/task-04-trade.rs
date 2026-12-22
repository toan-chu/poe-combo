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
