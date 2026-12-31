//! Broadcast schedules use `R/{start}/{interval}`, for example
//! `R/2020-01-01T13:00:00Z/P7D`. [`Broadcast::parse`] rejects malformed rules without
//! invalidating the rest of the dataset. Calendar arithmetic uses UTC so results are
//! independent of the host time zone.

use serde::{Deserialize, Serialize};

/// The recurrence step unit: `P1D`-style days or `P1M`-style months.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntervalUnit {
    Day,
    Month,
}

impl IntervalUnit {
    fn to_char(self) -> char {
        match self {
            Self::Day => 'D',
            Self::Month => 'M',
        }
    }

    fn from_char(c: char) -> Option<Self> {
        match c {
            'D' => Some(Self::Day),
            'M' => Some(Self::Month),
            _ => None,
        }
    }
}

/// A parsed recurrence keeps the supplied start text for round trips. A zero-day interval
/// denotes a one-off airing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broadcast {
    pub begin: String,
    pub interval: i64,
    pub unit: IntervalUnit,
}

impl Broadcast {
    /// Lenient `Broadcast.TryParse`: exactly three `/`-separated parts, a
    /// `P{n}{D|M}` body and a parseable start timestamp. Anything else is
    /// `None` (the JSON converter maps it to `null`).
    pub fn parse(rule: &str) -> Option<Self> {
        let parts: Vec<&str> = rule.split('/').collect();
        if parts.len() != 3 {
            return None;
        }
        // The interval body: `P`, digits, unit — at least three characters.
        let body = parts[2];
        if body.len() < 3 {
            return None;
        }
        let interval: i64 = body[1..body.len() - 1].parse().ok()?;
        let unit = IntervalUnit::from_char(body[body.len() - 1..].chars().next()?)?;
        let begin = parts[1].trim();
        parse_iso(begin)?;
        Some(Self {
            begin: begin.to_string(),
            interval,
            unit,
        })
    }

    /// The rule text (`Broadcast.ToString`).
    pub fn to_rule(&self) -> String {
        format!("R/{}/P{}{}", self.begin, self.interval, self.unit.to_char())
    }

    /// Find the occurrence nearest `target`. A zero interval returns the start time.
    /// Day intervals round half away from zero. Month rules apply year and month
    /// offsets in sequence, clamping the day at each month end.
    pub fn round(&self, target: &str) -> Option<String> {
        let (sy, sm, sd, sh, smi, ss) = parse_iso(&self.begin)?;
        let start = iso_to_seconds(&self.begin)?;
        match self.unit {
            IntervalUnit::Day => {
                if self.interval == 0 {
                    return Some(seconds_to_iso(start));
                }
                let elapsed = elapsed_days(&self.begin, target)?;
                let step = round_half_away(elapsed as f64 / self.interval as f64) as i64;
                Some(seconds_to_iso(start + step * self.interval * 86_400))
            }
            IntervalUnit::Month => {
                let (ty, tm, _, _, _, _) = parse_iso(target)?;
                let (y1, m1, d1) = add_years_clamped(sy, sm, sd, ty - sy);
                let (y2, m2, d2) = add_months_clamped(y1, m1, d1, tm - sm);
                Some(format_iso(y2, m2, d2, sh, smi, ss))
            }
        }
    }

    /// The `intervalCount`-th later occurrence (`Broadcast.Next`).
    pub fn next(&self, interval_count: i64) -> Option<String> {
        let start = iso_to_seconds(&self.begin)?;
        match self.unit {
            IntervalUnit::Day => Some(seconds_to_iso(
                start + interval_count * self.interval * 86_400,
            )),
            IntervalUnit::Month => {
                let (y, m, d, h, mi, s) = parse_iso(&self.begin)?;
                let (y2, m2, d2) = add_months_clamped(y, m, d, interval_count * self.interval);
                Some(format_iso(y2, m2, d2, h, mi, s))
            }
        }
    }
}

impl serde::Serialize for Broadcast {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_rule())
    }
}

/// Whole days from the start date to the target, truncated toward zero.
fn elapsed_days(begin: &str, target: &str) -> Option<i64> {
    let (y, m, d, _, _, _) = parse_iso(begin)?;
    let start_day = days_from_civil(y, m, d) * 86_400;
    let target_s = iso_to_seconds(target)?;
    Some((target_s - start_day) / 86_400)
}

/// Weekly approximation of an update time from a site's `begin`
/// (`GetAirTimeByBangumiId`'s `else if` branch: every 7 days).
pub(crate) fn weekly_approx(begin: &str, target: &str) -> Option<String> {
    let start = iso_to_seconds(begin)?;
    let elapsed = elapsed_days(begin, target)?;
    let step = round_half_away(elapsed as f64 / 7.0) as i64;
    Some(seconds_to_iso(start + step * 7 * 86_400))
}

// ---------------------------------------------------------------------------
// Calendar math (UTC, proleptic Gregorian)
// ---------------------------------------------------------------------------

/// Accepts `1960-01-15T16:00:00Z` and the looser shapes the dataset drifts
/// through: a date without a time part, partial times, or no trailing `Z`.
pub(crate) fn parse_iso(s: &str) -> Option<(i64, i64, i64, i64, i64, i64)> {
    let s = s.trim().trim_end_matches('Z');
    let (date, time) = match s.split_once('T') {
        Some((d, t)) => (d, t),
        None => (s, ""),
    };
    let mut d = date.split('-');
    let y: i64 = d.next()?.parse().ok()?;
    let mo: i64 = d.next()?.parse().ok()?;
    let da: i64 = d.next()?.parse().ok()?;
    let mut t = time.split(':');
    let h: i64 = t.next().unwrap_or("0").parse().unwrap_or(0);
    let mi: i64 = t.next().unwrap_or("0").parse().unwrap_or(0);
    let se: i64 = t.next().unwrap_or("0").parse().unwrap_or(0);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&da) || h > 23 || mi > 59 || se > 59 {
        return None;
    }
    Some((y, mo, da, h, mi, se))
}

/// Days from the civil epoch for a y/m/d triple (Howard Hinnant's algorithm).
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn iso_to_seconds(s: &str) -> Option<i64> {
    let (y, mo, d, h, mi, se) = parse_iso(s)?;
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se)
}

pub(crate) fn seconds_to_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

pub(crate) fn format_iso(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> String {
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// Round half away from zero, like `MidpointRounding.AwayFromZero`.
fn round_half_away(v: f64) -> f64 {
    if v >= 0.0 {
        (v + 0.5).floor()
    } else {
        (v - 0.5).ceil()
    }
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// Clamp to the last day of the target month when advancing a leap day.
fn add_years_clamped(y: i64, m: i64, d: i64, years: i64) -> (i64, i64, i64) {
    let y2 = y + years;
    let d2 = d.min(days_in_month(y2, m));
    (y2, m, d2)
}

/// Shift the month in either direction and clamp the day to its last valid value.
fn add_months_clamped(y: i64, m: i64, d: i64, months: i64) -> (i64, i64, i64) {
    let total = y * 12 + (m - 1) + months;
    let y2 = total.div_euclid(12);
    let m2 = total.rem_euclid(12) + 1;
    let d2 = d.min(days_in_month(y2, m2));
    (y2, m2, d2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_rules_and_round_trips() {
        let b = Broadcast::parse("R/2020-01-01T13:00:00Z/P7D").unwrap();
        assert_eq!(b.begin, "2020-01-01T13:00:00Z");
        assert_eq!(b.interval, 7);
        assert_eq!(b.unit, IntervalUnit::Day);
        assert_eq!(b.to_rule(), "R/2020-01-01T13:00:00Z/P7D");

        let m = Broadcast::parse("R/2020-01-01T13:00:00Z/P1M").unwrap();
        assert_eq!(m.unit, IntervalUnit::Month);
        assert_eq!(m.to_rule(), "R/2020-01-01T13:00:00Z/P1M");
    }

    #[test]
    fn rejects_malformed_rules() {
        for rule in [
            "",
            "R/2020-01-01T13:00:00Z",
            "R/2020-01-01T13:00:00Z/P7D/extra",
            "R//P7D",
            "R/not-a-date/P7D",
            "R/2020-01-01T13:00:00Z/PD",
            "R/2020-01-01T13:00:00Z/P7W",
            "R/2020-01-01T13:00:00Z/P7DD",
            "R/2020-01-01T13:00:00Z/7D",
        ] {
            assert!(Broadcast::parse(rule).is_none(), "rule {rule:?}");
        }
    }

    #[test]
    fn rounds_weekly_and_zero_interval() {
        let weekly = Broadcast::parse("R/2020-01-01T13:00:00Z/P7D").unwrap();
        assert_eq!(
            weekly.round("2020-01-08T00:00:00Z").unwrap(),
            "2020-01-08T13:00:00Z"
        );
        // Rounds half away from zero: 3 days / P2D = 1.5 -> 2 steps.
        let biweekly = Broadcast::parse("R/2020-01-01T13:00:00Z/P2D").unwrap();
        assert_eq!(
            biweekly.round("2020-01-04T00:00:00Z").unwrap(),
            "2020-01-05T13:00:00Z"
        );

        let once = Broadcast::parse("R/2020-01-01T13:00:00Z/P0D").unwrap();
        assert_eq!(
            once.round("2020-05-01T00:00:00Z").unwrap(),
            "2020-01-01T13:00:00Z"
        );
    }

    #[test]
    fn monthly_schedule_clamps_to_month_end_and_ignores_interval() {
        let b = Broadcast::parse("R/2020-01-31T13:00:00Z/P2M").unwrap();
        assert_eq!(
            b.round("2020-02-15T00:00:00Z").unwrap(),
            "2020-02-29T13:00:00Z"
        );
        assert_eq!(
            b.round("2020-03-20T00:00:00Z").unwrap(),
            "2020-03-31T13:00:00Z"
        );
    }

    #[test]
    fn day_round_truncates_before_the_start_date() {
        // A target 5.5 days before the start contributes -5 whole days.
        let b = Broadcast::parse("R/2020-01-08T13:00:00Z/P1D").unwrap();
        assert_eq!(
            b.round("2020-01-02T12:00:00Z").unwrap(),
            "2020-01-03T13:00:00Z"
        );
    }

    #[test]
    fn next_walks_the_recurrence() {
        let weekly = Broadcast::parse("R/2020-01-01T13:00:00Z/P7D").unwrap();
        assert_eq!(weekly.next(2).unwrap(), "2020-01-15T13:00:00Z");
        let monthly = Broadcast::parse("R/2020-01-31T13:00:00Z/P1M").unwrap();
        assert_eq!(monthly.next(1).unwrap(), "2020-02-29T13:00:00Z");
    }

    #[test]
    fn accepts_loose_start_timestamps() {
        assert!(Broadcast::parse("R/2020-01-01/P7D").is_some());
        assert!(Broadcast::parse("R/2020-01-01T13:00Z/P7D").is_some());
    }
}
