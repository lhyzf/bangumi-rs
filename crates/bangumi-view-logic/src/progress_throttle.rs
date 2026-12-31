//! Refresh all episode lists and progress on a new local day. Within the same
//! local day fetch details only for newly added entries. This gate never
//! suppresses a refresh of the watching list itself.

use crate::format::local_day_start;

/// Compare local day starts. Zero denotes a session without a successful refresh.
pub fn is_updated_today(update_date: i64, now: i64) -> bool {
    update_date == local_day_start(now)
}

/// Fetch all subjects on a new local day. Within a day, refresh changed entries and those
/// without a cached subject or progress record.
pub fn needs_refresh(
    updated_today: bool,
    watching_changed: bool,
    has_cached_subject: bool,
    has_cached_progress: bool,
) -> bool {
    !updated_today || watching_changed || !has_cached_subject || !has_cached_progress
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_follows_the_local_calendar_day() {
        let now = 1_800_000_000i64;
        let today = local_day_start(now);
        assert!(is_updated_today(today, now));
        assert!(
            !is_updated_today(today - 86_400, now),
            "yesterday's record has expired"
        );
        assert!(
            !is_updated_today(0, now),
            "no record (cleared cache) is never today"
        );
        assert!(
            is_updated_today(today, today),
            "the local day start belongs to that day"
        );
        // After the clock passes into the next local day the record expires.
        let next_day = local_day_start(now + 2 * 86_400);
        assert!(!is_updated_today(today, next_day));
        assert!(is_updated_today(next_day, next_day));
    }

    #[test]
    fn the_same_day_only_refreshes_new_changed_or_uncached_watchings() {
        assert!(
            needs_refresh(false, false, true, true),
            "a new day refreshes everything"
        );
        assert!(
            !needs_refresh(true, false, true, true),
            "same day: unchanged + cached is skipped"
        );
        assert!(needs_refresh(true, true, true, true), "watching changed");
        assert!(
            needs_refresh(true, false, false, true),
            "subject cache missing"
        );
        assert!(
            needs_refresh(true, false, true, false),
            "progress cache missing"
        );
        assert!(needs_refresh(true, false, false, false));
    }
}
