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
fn leaves_room_for_the_players_own_searches() {
    let mut limiter = RateLimiter::default();
    limiter.sent(Bucket::Search, 0);
    limiter.observe(
        Bucket::Search,
        &answer("1:10:0,10:60:0,10:300:0,10:21600:0"),
        0,
    );
    assert_eq!(limiter.wait_ms(Bucket::Search, 500), 0);
    limiter.sent(Bucket::Search, 500);
    limiter.observe(
        Bucket::Search,
        &answer("2:10:0,11:60:0,11:300:0,11:21600:0"),
        500,
    );
    assert_eq!(limiter.wait_ms(Bucket::Search, 1_000), 59_000);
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
