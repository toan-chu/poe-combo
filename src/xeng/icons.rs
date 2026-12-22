//! Item pictures: fetched while the app runs and kept in the player's SQLite file.
//!
//! They belong to Grinding Gear Games, so none are part of the EXE or the repository.

use super::http::{Http, Request};
use super::store::Store;
use super::*;
use eframe::egui;
use image::{ImageReader, Limits};
use std::io::Cursor;

/// The only two places pictures are fetched from.
const HOSTS: [&str; 2] = ["assets.poe.ninja", "web.poecdn.com"];
/// Twice the size on the page, sharp enough for a 200% display.
const LARGEST: u32 = 64;
/// Real icons stay far below this many pixels each way.
const LARGEST_FILE: u32 = 1024;

/// Reads a WebP or PNG picture and shrinks it to what the page needs.
pub fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_FILE);
    limits.max_image_height = Some(LARGEST_FILE);
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width().max(picture.height()) > LARGEST {
        picture = picture.thumbnail(LARGEST, LARGEST);
    }
    let picture = picture.to_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &picture))
}

/// Fetches the icons one refresh still misses, one by one, and calls `saved` after each. An icon
/// that fails is tried again after the next refresh.
pub fn fetch_missing(
    store: &Store,
    http: &mut dyn Http,
    refresh: i64,
    job: &Job,
    saved: &dyn Fn(),
) -> Answer<()> {
    for url in store.wanted_icons(refresh)? {
        if !is_known_host(&url) {
            continue;
        }
        job.clock.sleep(0)?;
        let answer = http.send(&Request {
            url: url.clone(),
            ..Request::default()
        });
        if let Ok(answer) = answer
            && answer.status == 200
            && decode(&answer.body).is_some()
        {
            store.save_icon(&url, &answer.body)?;
            saved();
        }
    }
    Ok(())
}

fn is_known_host(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|host| HOSTS.contains(&host))
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn a_huge_picture_is_refused_before_it_is_unpacked() {
        let mut file = std::io::Cursor::new(vec![]);
        image::DynamicImage::new_luma8(4000, 1)
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        assert!(decode(file.get_ref()).is_none());
    }
}
