//! How XèngPOE writes numbers and times.

use chrono::{Local, NaiveTime, TimeZone};

/// The orb every amount on the page is shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Divine,
    Chaos,
}

impl Unit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Divine => "Divine Orb",
            Self::Chaos => "Chaos Orb",
        }
    }

    /// What the trade site and poe.ninja call it.
    pub fn code(self) -> &'static str {
        match self {
            Self::Divine => "divine",
            Self::Chaos => "chaos",
        }
    }

    pub fn of_code(code: &str) -> Option<Self> {
        [Self::Divine, Self::Chaos]
            .into_iter()
            .find(|unit| unit.code() == code)
    }

    /// Holds the place of the orb in a text until the text is drawn. No font has either sign.
    pub fn sign(self) -> char {
        match self {
            Self::Divine => '\u{E000}',
            Self::Chaos => '\u{E001}',
        }
    }

    pub fn of_sign(sign: char) -> Option<Self> {
        [Self::Divine, Self::Chaos]
            .into_iter()
            .find(|unit| unit.sign() == sign)
    }

    pub fn convert(self, divine: f64, chaos_per_divine: f64) -> f64 {
        match self {
            Self::Divine => divine,
            Self::Chaos => divine * chaos_per_divine,
        }
    }
}

/// Up to two decimals from 1 up, three significant digits below 1, and never an exponent.
pub fn number(value: f64) -> String {
    let size = value.abs();
    let decimals = if size >= 1.0 || size == 0.0 {
        2
    } else {
        (2 - size.log10().floor() as i32) as usize
    };
    let digits = format!("{size:.decimals$}");
    let digits = digits.trim_end_matches('0').trim_end_matches('.');
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let mut text = String::new();
    if value < 0.0 {
        text.push('-');
    }
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    if !fraction.is_empty() {
        text.push('.');
        text.push_str(fraction);
    }
    text
}

/// `now` minus `before`, without the rounding noise of adding the same items in another order.
pub fn difference(now: f64, before: f64) -> f64 {
    let difference = now - before;
    if difference.abs() <= 1e-9 * now.abs().max(before.abs()) {
        0.0
    } else {
        difference
    }
}

/// The difference with its sign, and in percent unless there was nothing before.
pub fn change(now: f64, before: f64) -> String {
    let difference = difference(now, before);
    let sign = if difference < 0.0 { '-' } else { '+' };
    let mut text = format!("{sign}{}", number(difference.abs()));
    if before != 0.0 {
        let percent = (difference / before * 1000.0).abs().round() / 10.0;
        text.push_str(&format!(" ({sign}{}%)", number(percent)));
    }
    text
}

/// Day and time on this computer, such as `22/12` and `15:42`.
pub fn day_and_hour(unix_ms: i64) -> (String, String) {
    let time = Local.timestamp_millis_opt(unix_ms).single();
    let part = |format| {
        time.map(|time| time.format(format).to_string())
            .unwrap_or_default()
    };
    (part("%d/%m"), part("%H:%M"))
}

/// Both together, such as `22/12 15:42`.
pub fn local_time(unix_ms: i64) -> String {
    let (day, hour) = day_and_hour(unix_ms);
    format!("{day} {hour}")
}

/// When the day of this moment began on this computer.
pub fn midnight(unix_ms: i64) -> i64 {
    Local
        .timestamp_millis_opt(unix_ms)
        .single()
        .and_then(|time| time.with_time(NaiveTime::MIN).earliest())
        .map_or(unix_ms, |start| start.timestamp_millis())
}

/// Minutes and seconds left, rounded up so it never reads 0:00 while still waiting.
pub fn countdown(ms: i64) -> String {
    let seconds = (ms.max(0) + 999) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn rounding_noise_is_no_change_and_both_signs_agree() {
        // The same items added up in another order.
        assert_eq!(change(0.1 + 0.2, 0.3), "+0 (+0%)");
        assert_eq!(change(100.0, 100.01), "-0.01 (-0%)");
    }

    #[test]
    fn a_day_and_a_time_read_together_or_alone() {
        let (day, hour) = day_and_hour(1_766_400_000_000);
        assert_eq!((day.len(), hour.len()), (5, 5), "{day} {hour}");
        assert_eq!(local_time(1_766_400_000_000), format!("{day} {hour}"));
    }

    #[test]
    fn midnight_is_the_start_of_the_same_day_here() {
        let noon = 1_766_400_000_000;
        let (day, _) = day_and_hour(noon);
        assert_eq!(day_and_hour(midnight(noon)), (day, "00:00".into()));
        assert!((0..=25 * 3_600_000).contains(&(noon - midnight(noon))));
    }
}
