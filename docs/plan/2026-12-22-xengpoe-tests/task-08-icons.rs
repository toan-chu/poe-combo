use super::*;
use crate::xeng::{
    fake::*,
    value::{Line, Snapshot},
};

#[test]
fn webp_and_png_pictures_decode_and_shrink() {
    for format in [image::ImageFormat::WebP, image::ImageFormat::Png] {
        let mut file = std::io::Cursor::new(vec![]);
        image::DynamicImage::new_rgba8(128, 64)
            .write_to(&mut file, format)
            .unwrap();
        assert_eq!(decode(file.get_ref()).unwrap().resolution(), [64, 32]);
    }
    assert!(decode(b"RIFFnothing").is_none());
}

#[test]
fn only_the_two_picture_hosts_are_called_until_each_icon_is_saved() {
    let mut store = Store::in_memory();
    let profile = store.profile("A#1", "Standard").unwrap().id;
    let line = |url: &str| Line {
        stash: "C".into(),
        name: "Orb".into(),
        base: String::new(),
        rarity: Rarity::Other,
        quantity: 1,
        unit: None,
        approximate: false,
        ask: None,
        icon_url: url.into(),
    };
    let good = [
        "https://assets.poe.ninja/a.webp",
        "https://web.poecdn.com/gen/image/b.png",
    ];
    let bad = [
        "http://web.poecdn.com/c.png",
        "https://web.poecdn.com.evil.example/d.png",
        "https://evil.example/assets.poe.ninja/e",
        "",
    ];
    let list = good.iter().chain(&bad).map(|url| line(url)).collect();
    let refresh = store
        .save_snapshot(
            profile,
            "trade",
            &Snapshot {
                list,
                ..Default::default()
            },
        )
        .unwrap();
    let mut http = FakeHttp::default();
    for (down, saved) in [(true, None), (false, Some(webp())), (false, Some(webp()))] {
        http.site.lock().unwrap().ninja_down = down;
        fetch_missing(
            &store,
            &mut http,
            refresh,
            &Job {
                clock: &FakeClock::default(),
                report: &|_| {},
            },
            &|| {},
        )
        .unwrap();
        assert_eq!(store.icon(good[1]).unwrap(), saved);
    }
    // The first round failed and is tried again. By the third round both are saved.
    assert_eq!(http.site.lock().unwrap().calls, [good, good].concat());
}
