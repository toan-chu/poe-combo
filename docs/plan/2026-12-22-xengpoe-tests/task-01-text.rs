use super::*;
#[test]
fn numbers_follow_the_game() {
    for (value, text) in [
        (0.0, "0"),
        (48.0, "48"),
        (55.878, "55.88"),
        (412.6, "412.6"),
        (1.0 / 24.6, "0.0407"),
        (1.0 / 300.0, "0.00333"),
        (10.0 / 24.6, "0.407"),
        (0.9999, "1"),
        (0.00003083, "0.0000308"),
        (10_310.79, "10,310.79"),
        (1_234_567.0, "1,234,567"),
        (-1.5, "-1.5"),
    ] {
        assert_eq!(number(value), text);
    }
}

#[test]
fn a_change_carries_its_sign_and_each_refresh_keeps_its_own_rate() {
    assert_eq!(change(412.6, 398.1), "+14.5 (+3.6%)");
    assert_eq!(change(398.1, 412.6), "-14.5 (-3.5%)");
    assert_eq!(change(5.0, 0.0), "+5");
    let (now, before) = (
        Unit::Chaos.convert(412.6, 24.6),
        Unit::Chaos.convert(398.1, 25.9),
    );
    assert_eq!(change(now, before), "-160.83 (-1.6%)");
}

#[test]
fn a_wait_is_shown_in_minutes_and_whole_seconds() {
    assert_eq!(
        [countdown(150_100), countdown(9_000), countdown(-5)],
        ["2:31", "0:09", "0:00"]
    );
}
