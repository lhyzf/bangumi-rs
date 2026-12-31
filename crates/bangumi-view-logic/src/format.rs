//! Shared formatting for ratings, dates and numbers. Localized descriptions and weekday
//! names come from [`crate::domain`].

use crate::domain;
use bangumi_core::models::{CollectionStatusType, EpStatusType, SubjectType};

/// Round half away from zero and return a description for grades 1 through 10.
pub fn rate_desc(rate: i64) -> String {
    domain::label(domain::rating_key(rate))
}

/// Local time for Unix seconds, using `format.dateTime` (`yyyy-MM-dd HH:mm`).
pub fn format_js_datetime(ts: i64) -> String {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(ts, 0) {
        chrono::LocalResult::Single(dt) => date_time(
            &dt.format("%Y-%m-%d").to_string(),
            &dt.format("%H:%M").to_string(),
        ),
        _ => date_time(&format_js_date(ts), "00:00"),
    }
}

/// The date-time line from its parts through the `format.dateTime` template
/// ("{date} {time}"), falling back to the fixed join where no catalog is
/// registered.
fn date_time(date: &str, time: &str) -> String {
    let rendered =
        bangumi_core::i18n::format("format.dateTime", &[("date", &date), ("time", &time)]);
    if rendered == "format.dateTime" {
        format!("{date} {time}")
    } else {
        rendered
    }
}

/// Format a js timestamp as `yyyy-MM-dd` (local date).
pub fn format_js_date(ts: i64) -> String {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(ts, 0) {
        chrono::LocalResult::Single(dt) => dt.format("%Y-%m-%d").to_string(),
        _ => {
            let (y, m, d) = civil_from_days(ts.div_euclid(86_400));
            format!("{y:04}-{m:02}-{d:02}")
        }
    }
}

/// Unix timestamp for the start of the local day containing `now`.
pub fn local_day_start(now: i64) -> i64 {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(now, 0) {
        chrono::LocalResult::Single(dt) => {
            let date = dt.date_naive();
            Local
                .from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
                .single()
                .map(|d| d.timestamp())
                .unwrap_or(now - now % 86_400)
        }
        _ => now - now % 86_400,
    }
}

/// Convert local midnight on the airing date to a UTC instant for schedule inference.
pub fn local_midnight_utc(date: &str) -> Option<i64> {
    use chrono::{Local, NaiveDate, TimeZone};
    let d = NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    Local
        .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
        .single()
        .map(|dt| dt.timestamp())
}

/// Format an inferred UTC instant in the local time zone. Invalid input leaves the caller's
/// date-only fallback intact.
pub fn air_time_from_utc(iso: &str) -> Option<String> {
    let naive = chrono::NaiveDateTime::parse_from_str(iso.trim(), "%Y-%m-%dT%H:%M:%SZ").ok()?;
    Some(format_js_datetime(naive.and_utc().timestamp()))
}

/// Today's date (UTC) as `yyyy-MM-dd`, from a js timestamp.
pub fn format_date_of(ts: i64) -> String {
    format_js_date(ts)
}

/// Howard Hinnant's civil_from_days.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Round half away from zero and trim trailing zeros, as in `Math.Round`.
/// Only [`score_text`] treats zero as a missing score.
pub fn double_to_string(v: f64, n: usize) -> String {
    let factor = 10f64.powi(n as i32);
    let rounded = (v * factor).round() / factor; // .5 away from zero for positives
    let mut text = format!("{rounded:.n$}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

/// Use an em dash when no catalog is registered, including in CLI tests.
pub fn missing() -> String {
    template("format.missing", "—")
}

/// Join range bounds with an en dash (Argus `format.range.times`).
pub fn range(from: &str, to: &str) -> String {
    let rendered =
        bangumi_core::i18n::format("format.range.times", &[("from", &from), ("to", &to)]);
    if rendered == "format.range.times" {
        format!("{from}\u{2013}{to}")
    } else {
        rendered
    }
}

/// Group thousands with commas regardless of the system locale.
pub fn count(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + 4);
    if value < 0 {
        out.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The catalog text for `key`, or `fallback` where the catalogs are not
/// registered (the key name is what a failed lookup returns).
fn template(key: &str, fallback: &str) -> String {
    let text = bangumi_core::i18n::text(key);
    if text == key {
        fallback.to_string()
    } else {
        text
    }
}

/// First non-empty of the two names (中文名 / 原名).
pub fn string_one_or_two(a: &str, b: &str) -> String {
    if !a.is_empty() {
        a.to_string()
    } else {
        b.to_string()
    }
}

/// Use whole bytes and kilobytes, then tenths up to terabytes, with fixed
/// separators (Argus `argus-core/src/units.rs::size_with`).
pub fn file_size(bytes: u64) -> String {
    const KILO: usize = 1;
    const TERA: usize = 4;
    const SYMBOLS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

    fn multiple(power: usize) -> f64 {
        1024f64.powi(power as i32)
    }

    /// Whether `value` written to `digits` decimals reads at least `limit`
    /// (Argus `reads_at_least`: 1023.96 to a tenth reads 1024.0).
    fn reads_at_least(value: f64, digits: usize, limit: f64) -> bool {
        if value >= limit {
            return true;
        }
        if value
            .partial_cmp(&(limit - 0.5))
            .is_none_or(|order| order.is_lt())
        {
            return false;
        }
        format!("{value:.digits$}")
            .parse::<f64>()
            .is_ok_and(|shown| shown >= limit)
    }

    /// Whether `bytes` written in the multiple `power` to `digits` decimals
    /// would read a whole next multiple ("1024 KB"), and so should be written
    /// in that one.
    fn reaches_next(bytes: f64, power: usize, digits: usize) -> bool {
        reads_at_least(bytes / multiple(power), digits, multiple(KILO))
    }

    let bytes = bytes as f64;
    if bytes == 0. {
        return "0".to_string();
    }
    let digits = |power: usize| if power <= KILO { 0 } else { 1 };
    let mut power = 0;
    while power < TERA
        && (bytes >= multiple(power + 1) || reaches_next(bytes, power, digits(power)))
    {
        power += 1;
    }
    format!(
        "{:.prec$} {}",
        bytes / multiple(power),
        SYMBOLS[power],
        prec = digits(power)
    )
}

/// The week day of an ISO date (`YYYY-MM-DD`), 1 = Monday … 7 = Sunday.
pub fn weekday_of_iso(date: &str) -> i64 {
    // The card supplies both date and time. Only the date determines the weekday.
    let date = date.get(..10).unwrap_or(date);
    let mut parts = date.split('-');
    let y: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1970);
    let m: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let d: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let days = days_from_civil(y, m, d);
    ((days + 3).rem_euclid(7)) + 1
}

/// " HH:mm" suffix when the air time carries a clock time (the bangumi-data
/// "YYYY-MM-DD HH:mm" form).
pub fn time_part(air_time: &str) -> String {
    let t = air_time.trim();
    if let Some(pos) = t.find(' ') {
        let time = &t[pos + 1..];
        if time.len() >= 5 {
            return format!(" {}", &time[..5]);
        }
    }
    String::new()
}

/// Weekday name derived from an air-time display string (`domain.weekday.*`).
pub fn air_weekday_name(air_time: &str) -> String {
    domain::label(domain::weekday_key(weekday_of_iso(air_time)))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Visual state token of an episode tile: the user's own status wins, then
/// the broadcast state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpTileState {
    Watched,
    Queue,
    Drop,
    Today,
    Air,
    Default,
}

pub fn ep_tile_state(ep_status: EpStatusType, air_status: &str) -> EpTileState {
    match ep_status {
        EpStatusType::Watched => EpTileState::Watched,
        EpStatusType::Queue => EpTileState::Queue,
        EpStatusType::Drop => EpTileState::Drop,
        EpStatusType::Remove => match air_status {
            "Today" => EpTileState::Today,
            "Air" => EpTileState::Air,
            _ => EpTileState::Default,
        },
    }
}

/// Caption of the collection status menu, adapted to the category
/// (想看/看过/在看, 想读/读过/在读, 想听/听过/在听, 想玩/玩过/在玩).
pub fn status_menu_labels(kind: SubjectType) -> [String; 5] {
    CollectionStatusType::ALL.map(|s| domain::label(domain::collection_status_key(s, kind)))
}

/// Use the same `xN` ballot count in every locale.
pub fn rating_total(total: i64) -> String {
    format!("x{total}")
}

/// Show a dash for an unrated subject. Otherwise keep at most one decimal place.
pub fn score_text(score: f64) -> String {
    if score == 0.0 {
        "-".to_string()
    } else {
        double_to_string(score, 1)
    }
}

/// Version line of the settings page (`pages.about.versionLine`).
pub fn version_line(version: &str) -> String {
    bangumi_core::tr!("pages.about.versionLine", version = version)
}

/// `GetRateDesc` for a double rating (rounded half away from zero).
pub fn rate_desc_f64(rate: f64) -> String {
    let rounded = if rate >= 0.0 {
        (rate + 0.5).floor() as i64
    } else {
        (rate - 0.5).ceil() as i64
    };
    rate_desc(rounded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates() {
        // Each valid grade has a distinct description. Half grades round away from zero.
        let mut seen = std::collections::BTreeSet::new();
        for grade in 1..=10 {
            let text = rate_desc(grade);
            assert!(!text.is_empty(), "grade {grade} has no description");
            seen.insert(text);
        }
        assert_eq!(seen.len(), 10);
        assert_eq!(rate_desc(0), "");
        assert_eq!(rate_desc_f64(7.4), rate_desc(7));
    }

    #[test]
    fn zero_scores_display_as_a_dash() {
        // Whole grades omit the fractional suffix. Zero means unrated.
        assert_eq!(score_text(0.0), "-");
        assert_eq!(score_text(-0.0), "-");
        assert_eq!(score_text(8.6), "8.6");
        assert_eq!(score_text(7.0), "7");
        assert_eq!(score_text(7.25), "7.3");
        assert_eq!(score_text(7.24), "7.2");
    }

    #[test]
    fn dates() {
        // Compute the expectation in the test machine's time zone.
        use chrono::{Local, TimeZone};
        assert_eq!(
            format_js_datetime(0),
            Local
                .timestamp_opt(0, 0)
                .unwrap()
                .format("%Y-%m-%d %H:%M")
                .to_string()
        );
        assert_eq!(
            format_js_date(1704067200),
            Local
                .timestamp_opt(1704067200, 0)
                .unwrap()
                .format("%Y-%m-%d")
                .to_string()
        );
        assert_eq!(weekday_of_iso("2024-01-01"), 1);
        // The card's air-time line is `YYYY-MM-DD HH:mm` once the dataset
        // inference lands; the clock must not hide the weekday.
        assert_eq!(
            weekday_of_iso("2024-01-25 20:00"),
            weekday_of_iso("2024-01-25")
        );
    }

    #[test]
    fn inferred_air_time_is_localized_from_the_dataset_instant() {
        // The displayed hour depends on the local UTC offset.
        use chrono::{Local, TimeZone};
        let ts = 1_704_369_600;
        assert_eq!(
            air_time_from_utc("2024-01-04T12:00:00Z").unwrap(),
            Local
                .timestamp_opt(ts, 0)
                .unwrap()
                .format("%Y-%m-%d %H:%M")
                .to_string()
        );
        assert_eq!(air_time_from_utc("not-a-date"), None);
        assert_eq!(air_time_from_utc(""), None);
    }

    #[test]
    fn air_time_parts() {
        assert_eq!(time_part("2024-01-01 18:30"), " 18:30");
        // A clock part shorter than "HH:mm" is ignored entirely.
        assert_eq!(time_part("2024-01-01"), "");
        assert_eq!(time_part("2024-01-01 8:0"), "");
        assert_eq!(time_part("2024-01-01 18:30:45"), " 18:30");
    }

    #[test]
    fn weekday_names() {
        // The names are catalog copy (`domain.weekday.*`); the contract is
        // one distinct name per weekday, and an unparseable date taking the
        // epoch's own weekday (Thursday), like `weekday_of_iso`.
        let mut seen = std::collections::BTreeSet::new();
        for (index, day) in [
            "2024-01-01",
            "2024-01-02",
            "2024-01-03",
            "2024-01-04",
            "2024-01-05",
            "2024-01-06",
            "2024-01-07",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(weekday_of_iso(day), index as i64 + 1);
            seen.insert(air_weekday_name(day));
        }
        assert_eq!(seen.len(), 7);
        assert_eq!(
            air_weekday_name("not-a-date"),
            air_weekday_name("1970-01-01")
        );
    }

    #[test]
    fn file_sizes_follow_the_argus_size_contract() {
        // The `argus-core/src/units.rs:117-140` table: whole bytes and
        // kilobytes, then tenths, with a space before the unit.
        assert_eq!(file_size(0), "0");
        assert_eq!(file_size(512), "512 B");
        assert_eq!(file_size(12 * 1024), "12 KB");
        assert_eq!(file_size(12 * 1024 * 1024), "12.0 MB");
        assert_eq!(file_size(640 * 1024), "640 KB");
        assert_eq!(file_size(16 * 1024 * 1024 * 1024), "16.0 GB");
        assert_eq!(file_size(2 * 1024 * 1024 * 1024 * 1024), "2.0 TB");
    }

    #[test]
    fn counts_group_in_thousands_with_fixed_separators() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_000), "1,000");
        assert_eq!(count(10_000), "10,000");
        assert_eq!(count(1_234_567), "1,234,567");
        assert_eq!(count(-1_234), "-1,234");
    }

    #[test]
    fn missing_zero_and_ranges_stay_apart() {
        // Missing values use an em dash. Ranges use an en dash.
        assert_eq!(missing(), "\u{2014}");
        assert_eq!(double_to_string(0.0, 1), "0");
        assert_eq!(double_to_string(-0.4, 1), "-0.4");
        assert_eq!(range("0", "90"), "0\u{2013}90");
    }

    #[test]
    fn episode_tiles() {
        // User status overrides the broadcast state. Unmarked episodes fall back to the air
        // date, with a neutral palette for unknown values.
        assert_eq!(
            ep_tile_state(EpStatusType::Watched, "NA"),
            EpTileState::Watched
        );
        assert_eq!(
            ep_tile_state(EpStatusType::Queue, "Air"),
            EpTileState::Queue
        );
        assert_eq!(
            ep_tile_state(EpStatusType::Drop, "Today"),
            EpTileState::Drop
        );
        assert_eq!(
            ep_tile_state(EpStatusType::Remove, "Today"),
            EpTileState::Today
        );
        assert_eq!(ep_tile_state(EpStatusType::Remove, "Air"), EpTileState::Air);
        assert_eq!(
            ep_tile_state(EpStatusType::Remove, "NA"),
            EpTileState::Default
        );
        assert_eq!(
            ep_tile_state(EpStatusType::Remove, "Soon"),
            EpTileState::Default
        );
    }
}
