//! Keeps every call to the trade site within three quarters of the limits it reports, so the
//! player can still search in the browser, and clear of the one limit it never reports.

use super::http::Response;
use std::collections::VecDeque;

/// Between two calls while the site has not told its limits yet.
const SPACING: i64 = 2_000;
/// Too many searches also make the site block every call from the player's network for ten minutes,
/// and it never says how many that is. Others counted 9, 14 and 15 in five minutes, 8 have passed.
const UNTOLD: i64 = 300_000;
const SEARCHES: i64 = 8;
/// No block makes the app go any slower than this in five minutes. Nine reads have always passed.
const FEWEST_SEARCHES: i64 = 3;
const FEWEST_READS: i64 = 9;

/// The site counts searches and reads apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    Search,
    Fetch,
}

/// One limit, such as 15 calls in 60 seconds. Times in milliseconds.
#[derive(Clone, Copy, Debug)]
struct Window {
    /// The calls this app keeps to.
    most: i64,
    period: i64,
    /// Calls that were not ours: the player's browser or another tool.
    others: i64,
    locked: i64,
}

#[derive(Debug)]
struct Lane {
    /// As last reported by the site.
    windows: Vec<Window>,
    seen_at: i64,
    sent: VecDeque<i64>,
    /// The most calls in five minutes, whatever the site reports.
    most: i64,
    /// What `most` never goes below.
    fewest: i64,
}

#[derive(Debug)]
pub struct RateLimiter {
    search: Lane,
    fetch: Lane,
}

impl Default for RateLimiter {
    fn default() -> Self {
        let lane = |most, fewest| Lane {
            windows: Vec::new(),
            seen_at: 0,
            sent: VecDeque::new(),
            most,
            fewest,
        };
        Self {
            search: lane(SEARCHES, FEWEST_SEARCHES),
            fetch: lane(i64::MAX, FEWEST_READS),
        }
    }
}

impl RateLimiter {
    /// How long to hold the next call. 0 means it may go now.
    pub fn wait_ms(&self, bucket: Bucket, now: i64) -> i64 {
        match bucket {
            Bucket::Search => self.search.wait_ms(now),
            Bucket::Fetch => self.fetch.wait_ms(now),
        }
    }

    pub fn sent(&mut self, bucket: Bucket, now: i64) {
        self.lane(bucket).sent(now);
    }

    /// Learns the limits, and how much of them is used, from the headers of an answer.
    pub fn observe(&mut self, bucket: Bucket, response: &Response, now: i64) {
        self.lane(bucket).observe(response, now);
    }

    /// The site blocked every call without naming a limit, so half of what it took is the most
    /// from now on, until the app is closed. After a few calls only, the cause lies elsewhere.
    pub fn blocked(&mut self, now: i64) {
        for lane in [&mut self.search, &mut self.fetch] {
            let took = lane.sent.iter().filter(|at| **at > now - UNTOLD).count() as i64;
            if took > lane.fewest {
                lane.most = (lane.most.min(took) / 2).max(lane.fewest);
            }
        }
    }

    fn lane(&mut self, bucket: Bucket) -> &mut Lane {
        match bucket {
            Bucket::Search => &mut self.search,
            Bucket::Fetch => &mut self.fetch,
        }
    }
}

impl Lane {
    fn wait_ms(&self, now: i64) -> i64 {
        let last = self.sent.back().filter(|_| self.windows.is_empty());
        let spacing = last.map_or(0, |last| (last + SPACING - now).clamp(0, SPACING));
        let five_minutes = self.windows.iter().find(|window| window.period == UNTOLD);
        let untold = Window {
            most: self.most,
            period: UNTOLD,
            others: five_minutes.map_or(0, |window| window.others),
            locked: 0,
        };
        let windows = self.windows.iter().chain([&untold]);
        let waits = windows.map(|window| self.wait_for(window, now));
        waits.fold(spacing, i64::max)
    }

    /// No wait is longer than the window itself, even after the computer's clock was set back.
    fn wait_for(&self, window: &Window, now: i64) -> i64 {
        let locked = (self.seen_at + window.locked - now).clamp(0, window.locked);
        let start = now - window.period;
        let mut ours = self.sent.iter().filter(|at| **at > start).peekable();
        let oldest = ours.peek().map_or(self.seen_at, |at| **at);
        let others = if self.seen_at > start {
            window.others
        } else {
            0
        };
        if (ours.count() as i64) + others < window.most {
            return locked;
        }
        locked.max((oldest + window.period - now).clamp(0, window.period))
    }

    fn sent(&mut self, now: i64) {
        if let Some(longest) = self.windows.iter().map(|window| window.period).max() {
            self.sent.retain(|at| *at > now - longest.max(UNTOLD));
        }
        self.sent.push_back(now);
    }

    fn observe(&mut self, response: &Response, now: i64) {
        let Some(rules) = response.header("x-rate-limit-rules") else {
            return;
        };
        let mut windows = Vec::new();
        for rule in rules.split(',') {
            let limits = format!("x-rate-limit-{}", rule.trim());
            let state = triples(response.header(&format!("{limits}-state")));
            for [most, seconds, _] in triples(response.header(&limits)) {
                let (used, locked) = state
                    .iter()
                    .find(|known| known[1] == seconds)
                    .map_or((0, 0), |known| (known[0], known[2]));
                let period = seconds * 1000;
                let ours = self.sent.iter().filter(|at| **at > now - period).count() as i64;
                windows.push(Window {
                    most: (most * 3 / 4).max(1),
                    period,
                    others: (used - ours).max(0),
                    locked: locked * 1000,
                });
            }
        }
        if !windows.is_empty() {
            self.windows = windows;
            self.seen_at = now;
        }
    }
}

/// `5:10:60,15:60:300` as numbers.
fn triples(text: Option<&str>) -> Vec<[i64; 3]> {
    text.unwrap_or("")
        .split(',')
        .filter_map(|part| {
            let numbers: Vec<i64> = part
                .trim()
                .split(':')
                .filter_map(|number| number.parse().ok())
                .collect();
            numbers.try_into().ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEARCH: &str = "5:10:60,15:60:300,30:300:1800,600:21600:3600";

    fn answer(state: &str) -> Response {
        let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let headers = vec![
            header("X-Rate-Limit-Rules", "Ip"),
            header("X-Rate-Limit-Ip", SEARCH),
            header("X-Rate-Limit-Ip-State", state),
        ];
        Response {
            status: 200,
            headers,
            body: vec![],
        }
    }

    #[test]
    fn never_uses_more_than_three_quarters_of_a_window() {
        let (mut limiter, mut now, mut sent) = (RateLimiter::default(), 0, vec![]);
        for _ in 0..30 {
            now += limiter.wait_ms(Bucket::Search, now);
            limiter.sent(Bucket::Search, now);
            sent.push(now);
            let used = |seconds: i64| sent.iter().filter(|at| **at > now - seconds * 1000).count();
            assert!(used(10) <= 3 && used(60) <= 11 && used(300) <= 22);
            let state = format!(
                "{}:10:0,{}:60:0,{}:300:0,{}:21600:0",
                used(10),
                used(60),
                used(300),
                used(21600)
            );
            limiter.observe(Bucket::Search, &answer(&state), now);
            now += 500;
        }
        assert_eq!(sent[..4], [0, 500, 1_000, 10_000]);
    }

    #[test]
    fn leaves_room_for_the_players_own_calls() {
        let mut limiter = RateLimiter::default();
        limiter.sent(Bucket::Fetch, 0);
        limiter.observe(
            Bucket::Fetch,
            &answer("1:10:0,10:60:0,10:300:0,10:21600:0"),
            0,
        );
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 500), 0);
        limiter.sent(Bucket::Fetch, 500);
        limiter.observe(
            Bucket::Fetch,
            &answer("2:10:0,11:60:0,11:300:0,11:21600:0"),
            500,
        );
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 1_000), 59_000);
    }

    #[test]
    fn waits_out_a_lock_and_spaces_calls_until_the_first_headers() {
        let mut limiter = RateLimiter::default();
        limiter.observe(Bucket::Search, &answer("30:300:1700"), 0);
        assert_eq!(limiter.wait_ms(Bucket::Search, 0), 1_700_000);
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 0), 0);
        limiter.sent(Bucket::Fetch, 0);
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 500), 1_500);
    }

    #[test]
    fn stays_clear_of_the_limit_the_site_never_tells() {
        let (mut limiter, mut now, mut sent) = (RateLimiter::default(), 0, vec![]);
        for _ in 0..30 {
            now += limiter.wait_ms(Bucket::Search, now);
            limiter.sent(Bucket::Search, now);
            sent.push(now);
            assert!(sent.iter().filter(|at| **at > now - 300_000).count() <= 8);
            limiter.observe(
                Bucket::Search,
                &answer("0:10:0,0:60:0,0:300:0,0:21600:0"),
                now,
            );
            now += 500;
        }
        assert!(sent[7] < 60_000 && sent[8] == 300_000, "{sent:?}");
        // What the player searched in the browser counts too.
        let mut limiter = RateLimiter::default();
        limiter.sent(Bucket::Search, 0);
        limiter.observe(
            Bucket::Search,
            &answer("1:10:0,1:60:0,8:300:0,8:21600:0"),
            0,
        );
        assert_eq!(limiter.wait_ms(Bucket::Search, 1_000), 299_000);
    }

    /// How many calls go through, one every 20 seconds, before one has to wait.
    fn at_once(limiter: &mut RateLimiter, bucket: Bucket, from: i64) -> usize {
        let goes = |call: &i64| {
            let now = from + call * 20_000;
            let goes = limiter.wait_ms(bucket, now) == 0;
            limiter.sent(bucket, now);
            goes
        };
        (0..15).take_while(goes).count()
    }

    #[test]
    fn goes_half_as_fast_after_every_block() {
        let mut limiter = RateLimiter::default();
        for (block, pace) in [8, 4, 3, 3].into_iter().enumerate() {
            let from = block as i64 * 1_000_000;
            assert_eq!(at_once(&mut limiter, Bucket::Search, from), pace);
            limiter.blocked(from + 200_000);
        }
        // Reads have no such limit until the site blocks them, and nine have always passed.
        for (block, pace) in [15, 9, 9].into_iter().enumerate() {
            let from = 10_000_000 + block as i64 * 1_000_000;
            assert_eq!(at_once(&mut limiter, Bucket::Fetch, from), pace);
            limiter.blocked(from + 290_000);
        }
    }

    #[test]
    fn a_block_after_a_few_calls_has_another_cause() {
        let mut limiter = RateLimiter::default();
        for call in 0..3 {
            limiter.sent(Bucket::Search, call);
            limiter.sent(Bucket::Fetch, call);
        }
        limiter.blocked(10_000);
        assert_eq!(at_once(&mut limiter, Bucket::Search, 1_000_000), 8);
        assert_eq!(at_once(&mut limiter, Bucket::Fetch, 1_000_000), 15);
    }

    #[test]
    fn a_clock_set_back_never_waits_longer_than_the_window() {
        let mut limiter = RateLimiter::default();
        for call in 0..3 {
            limiter.sent(Bucket::Search, 9_000_000 + call);
        }
        limiter.observe(Bucket::Search, &answer("3:10:0"), 9_000_003);
        assert!((1..=10_000).contains(&limiter.wait_ms(Bucket::Search, 0)));
    }
}
