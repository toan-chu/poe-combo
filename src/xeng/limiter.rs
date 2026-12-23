//! Keeps every call to the trade site within three quarters of the limits it reports, so the
//! player can still search in the browser, and clear of the limits it never reports.

use super::http::Response;
use std::collections::VecDeque;

/// Between two calls while the site has not told its limits yet.
const SPACING: i64 = 2_000;
/// Too many calls of either kind also make the site block the player's whole network for ten
/// minutes, and it never says how many that is. In December 2026 it took some 33 within two
/// minutes, and another time 95 within 36 minutes, with never more than 30 in ten of those. These
/// are three quarters of that, as calls and milliseconds.
const LATELY: (i64, i64) = (22, 600_000);
const LONG: (i64, i64) = (70, 5_400_000);
/// No block makes the app go any slower than this in ten minutes.
const FEWEST_CALLS: i64 = 8;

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

#[derive(Debug, Default)]
struct Lane {
    /// As last reported by the site.
    windows: Vec<Window>,
    seen_at: i64,
    sent: VecDeque<i64>,
}

#[derive(Debug)]
pub struct RateLimiter {
    search: Lane,
    fetch: Lane,
    /// The most calls of both kinds in ten minutes, whatever the site reports.
    most: i64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self {
            search: Lane::default(),
            fetch: Lane::default(),
            most: LATELY.0,
        }
    }
}

impl RateLimiter {
    /// How long to hold the next call. 0 means it may go now.
    pub fn wait_ms(&mut self, bucket: Bucket, now: i64) -> i64 {
        self.set_back(now);
        let lane = match bucket {
            Bucket::Search => &self.search,
            Bucket::Fetch => &self.fetch,
        };
        let untold = |most, period| {
            let calls = [&self.search, &self.fetch].map(|lane| lane.untold(period, now));
            wait_for(calls.concat(), most, period, now)
        };
        let wait = untold(self.most, LATELY.1).max(untold(LONG.0, LONG.1));
        wait.max(lane.wait_ms(now))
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
        let sent = self.search.sent.iter().chain(&self.fetch.sent);
        let took = sent.filter(|at| **at > now - LATELY.1).count() as i64;
        if took > FEWEST_CALLS {
            self.most = (self.most.min(took) / 2).max(FEWEST_CALLS);
        }
    }

    /// When every call was made that may still count, searches first.
    pub fn calls(&self) -> [Vec<i64>; 2] {
        [&self.search, &self.fetch].map(|lane| lane.sent.iter().copied().collect())
    }

    /// Takes over the calls from before the app was restarted.
    pub fn recall(&mut self, calls: [Vec<i64>; 2], now: i64) {
        for (lane, calls) in [&mut self.search, &mut self.fetch].into_iter().zip(calls) {
            // A time still to come was written by a clock that was wrong.
            lane.sent = calls.into_iter().filter(|at| *at <= now).collect();
        }
    }

    /// If the computer's clock was set back, the latest call was made just now.
    fn set_back(&mut self, now: i64) {
        let lanes = [&mut self.search, &mut self.fetch];
        let latest = lanes.iter().filter_map(|lane| lane.sent.back()).max();
        let ahead = latest.map_or(0, |latest| latest - now);
        if ahead > 0 {
            for lane in lanes {
                lane.sent.iter_mut().for_each(|at| *at -= ahead);
                lane.seen_at -= ahead;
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
        let waits = self.windows.iter().map(|window| {
            let locked = (self.seen_at + window.locked - now).clamp(0, window.locked);
            let calls = self.calls(window.period, window.others, now);
            locked.max(wait_for(calls, window.most, window.period, now))
        });
        waits.fold(spacing, i64::max)
    }

    /// The calls that count towards a limit the site never tells. It does tell how many others
    /// there were in five minutes.
    fn untold(&self, period: i64, now: i64) -> Vec<i64> {
        let told = self.windows.iter().filter(|known| known.period == 300_000);
        let others = told.map(|known| known.others).max().unwrap_or(0);
        self.calls(period, others, now)
    }

    /// When the calls within the last `period` were made. Those that were not ours may be as
    /// recent as the answer that told of them.
    fn calls(&self, period: i64, others: i64, now: i64) -> Vec<i64> {
        let others = (0..others).map(|_| self.seen_at);
        let calls = self.sent.iter().copied().chain(others);
        calls.filter(|at| *at > now - period).collect()
    }

    fn sent(&mut self, now: i64) {
        if let Some(longest) = self.windows.iter().map(|window| window.period).max() {
            self.sent.retain(|at| *at > now - longest.max(LONG.1));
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

/// How long until fewer than `most` of these calls lie within the last `period`. Never longer than
/// the period itself, even after the computer's clock was set back.
fn wait_for(mut calls: Vec<i64>, most: i64, period: i64, now: i64) -> i64 {
    calls.sort_unstable();
    match calls.len().checked_sub(most as usize) {
        Some(extra) => (calls[extra] + period - now).clamp(0, period),
        None => 0,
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
        limiter.observe(Bucket::Search, &answer("5:10:60"), 0);
        assert_eq!(limiter.wait_ms(Bucket::Search, 0), 60_000);
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 0), 0);
        limiter.sent(Bucket::Fetch, 0);
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 500), 1_500);
    }

    /// Every call that goes out within `span` milliseconds, searches and reads in turn.
    fn calls(limiter: &mut RateLimiter, from: i64, span: i64) -> Vec<i64> {
        let (mut now, mut sent) = (from, vec![]);
        loop {
            let bucket = [Bucket::Search, Bucket::Fetch][usize::from(sent.len() % 5 > 0)];
            now += limiter.wait_ms(bucket, now);
            if now >= from + span {
                return sent;
            }
            limiter.sent(bucket, now);
            sent.push(now);
            now += 400;
        }
    }

    #[test]
    fn stays_clear_of_the_limits_the_site_never_tells() {
        let mut limiter = RateLimiter::default();
        for bucket in [Bucket::Search, Bucket::Fetch] {
            limiter.observe(bucket, &answer("0:10:0,0:60:0,0:300:0,0:21600:0"), 0);
        }
        let sent = calls(&mut limiter, 0, 20_000_000);
        let busiest = |period: i64| {
            let within = |at: &i64| {
                let next = sent
                    .iter()
                    .filter(|call| (*at..*at + period).contains(call));
                next.count()
            };
            sent.iter().map(within).max().unwrap()
        };
        assert_eq!((busiest(600_000), busiest(5_400_000)), (22, 70));
        assert!(sent[21] < 80_000 && sent[22] == 600_000, "{sent:?}");
    }

    #[test]
    fn what_the_player_does_in_the_browser_counts_too() {
        let mut limiter = RateLimiter::default();
        limiter.sent(Bucket::Search, 0);
        limiter.observe(
            Bucket::Search,
            &answer("1:10:0,1:60:0,8:300:0,8:21600:0"),
            0,
        );
        limiter.sent(Bucket::Fetch, 1_000);
        limiter.observe(
            Bucket::Fetch,
            &answer("1:10:0,1:60:0,14:300:0,14:21600:0"),
            1_000,
        );
        // 2 of ours and 20 of the browser. Nobody knows when those were made.
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 2_000), 598_000);
    }

    #[test]
    fn goes_half_as_fast_after_every_block() {
        let mut limiter = RateLimiter::default();
        for (block, pace) in [22, 11, 8, 8].into_iter().enumerate() {
            let from = block as i64 * 10_000_000;
            assert_eq!(calls(&mut limiter, from, 200_000).len(), pace);
            limiter.blocked(from + 200_000);
        }
    }

    #[test]
    fn a_block_after_a_few_calls_has_another_cause() {
        let mut limiter = RateLimiter::default();
        calls(&mut limiter, 0, 10_000);
        limiter.blocked(10_000);
        assert_eq!(calls(&mut limiter, 10_000_000, 200_000).len(), 22);
    }

    #[test]
    fn tells_the_whole_wait_at_once() {
        let mut limiter = RateLimiter::default();
        let sent = calls(&mut limiter, 0, 200_000);
        limiter.blocked(200_000);
        // Eleven fit from now on, so the first twelve of these 22 have to be ten minutes old.
        let wait = limiter.wait_ms(Bucket::Fetch, 200_000);
        assert_eq!(200_000 + wait, sent[11] + 600_000);
        assert_eq!(limiter.wait_ms(Bucket::Fetch, 200_000 + wait), 0);
    }

    #[test]
    fn calls_made_before_a_restart_still_count() {
        let mut before = RateLimiter::default();
        let sent = calls(&mut before, 0, 200_000);
        let mut after = RateLimiter::default();
        after.recall(before.calls(), 300_000);
        assert_eq!(
            300_000 + after.wait_ms(Bucket::Fetch, 300_000),
            sent[0] + 600_000
        );
        // The clock was wrong before the restart, or is wrong now. Either way it says nothing.
        let mut after = RateLimiter::default();
        after.recall(before.calls(), -1);
        assert_eq!(after.wait_ms(Bucket::Fetch, 0), 0);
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

    #[test]
    fn after_a_clock_is_set_back_the_same_calls_count_from_then_on() {
        let mut limiter = RateLimiter::default();
        calls(&mut limiter, 100_000_000, 200_000);
        let now = 20_000_000;
        let wait = limiter.wait_ms(Bucket::Fetch, now);
        assert!((1..=600_000).contains(&wait));
        assert_eq!(limiter.wait_ms(Bucket::Fetch, now + wait), 0);
    }
}
