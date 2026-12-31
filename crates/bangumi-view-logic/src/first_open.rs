//! Track successful first loads for progress, collection and calendar pages.
//! [`PulledSets::opens_with_pull`] keeps failed loads eligible for retry. Manual refresh
//! bypasses this check and logout resets the session. Subject pages manage their own cache
//! policy.

use std::collections::HashSet;

use bangumi_core::models::SubjectType;

/// One page data set a load pulls (the list pages; the subject pages keep
/// their own cache-first rules in `reduce::subject_page`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pull {
    /// The watching list of the progress page (`Job::RefreshProgress`).
    Progress,
    /// Track categories independently so a late response cannot mark
    /// a different category as loaded.
    Collection(SubjectType),
    /// The weekly schedule of the calendar page (`Job::LoadCalendar`).
    Calendar,
}

/// The data sets this process has pulled: process-local, one entry per set
/// whose load has landed.
#[derive(Debug, Default)]
pub struct PulledSets(HashSet<Pull>);

impl PulledSets {
    /// Record a landed load.
    pub fn mark(&mut self, key: Pull) {
        self.0.insert(key);
    }

    /// Forget everything (the cache was cleared, or the account changed —
    /// logout lands here too): the next open of every page is a first open
    /// again, so a later sign-in pulls fresh instead of showing the previous
    /// account's sets (登出清理).
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Forget one set: a setting or dataset change can make that page's
    /// pulled data stale, so its next fresh arrival pulls again while the
    /// other pages keep their ledger.
    pub fn forget(&mut self, key: Pull) {
        self.0.remove(&key);
    }

    /// Whether the set's load has landed this process.
    pub fn pulled(&self, key: Pull) -> bool {
        self.0.contains(&key)
    }

    /// The page-open decision: a fresh arrival pulls a set whose load has
    /// never landed; a restored (Back/Forward) arrival is a cache-only
    /// restore and never pulls, landed or not.
    pub fn opens_with_pull(&self, key: Pull, restored: bool) -> bool {
        !restored && !self.pulled(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_pulls_on_its_first_open_only() {
        let mut pulled = PulledSets::default();
        assert!(pulled.opens_with_pull(Pull::Calendar, false));
        pulled.mark(Pull::Calendar);
        // Every later open — the third, the tenth — shows the pulled data.
        assert!(!pulled.opens_with_pull(Pull::Calendar, false));
        assert!(!pulled.opens_with_pull(Pull::Calendar, false));
    }

    #[test]
    fn a_restored_arrival_never_pulls() {
        let mut pulled = PulledSets::default();
        // Back onto a page whose first load never landed: still cache only.
        assert!(!pulled.opens_with_pull(Pull::Progress, true));
        pulled.mark(Pull::Progress);
        assert!(!pulled.opens_with_pull(Pull::Progress, true));
    }

    #[test]
    fn the_sets_are_independent() {
        let mut pulled = PulledSets::default();
        pulled.mark(Pull::Progress);
        assert!(pulled.opens_with_pull(Pull::Collection(SubjectType::Anime), false));
        assert!(pulled.opens_with_pull(Pull::Calendar, false));
        pulled.mark(Pull::Calendar);
        assert!(!pulled.opens_with_pull(Pull::Calendar, false));
    }

    /// Each category's collection list is its own set: 动画 landing does
    /// not cover 书籍, so a category whose load never landed
    /// is retried on its next fresh open.
    #[test]
    fn every_collection_type_pulls_on_its_own() {
        let mut pulled = PulledSets::default();
        pulled.mark(Pull::Collection(SubjectType::Anime));
        assert!(!pulled.opens_with_pull(Pull::Collection(SubjectType::Anime), false));
        assert!(pulled.opens_with_pull(Pull::Collection(SubjectType::Book), false));
    }

    #[test]
    fn clearing_makes_every_page_a_first_open_again() {
        let mut pulled = PulledSets::default();
        pulled.mark(Pull::Progress);
        pulled.mark(Pull::Calendar);
        pulled.clear();
        assert!(pulled.opens_with_pull(Pull::Progress, false));
        assert!(pulled.opens_with_pull(Pull::Calendar, false));
    }

    #[test]
    fn forgetting_one_set_keeps_the_others() {
        let mut pulled = PulledSets::default();
        pulled.mark(Pull::Progress);
        pulled.mark(Pull::Calendar);
        pulled.forget(Pull::Progress);
        assert!(!pulled.pulled(Pull::Progress));
        assert!(pulled.pulled(Pull::Calendar));
        assert!(pulled.opens_with_pull(Pull::Progress, false));
    }

    /// 登出清理 (the logout landing calls `clear` too): signing out forgets
    /// the whole ledger — the next sign-in's first opens pull fresh instead
    /// of showing the previous account's sets.
    #[test]
    fn signing_out_makes_every_set_a_first_open_again() {
        let mut pulled = PulledSets::default();
        pulled.mark(Pull::Progress);
        pulled.mark(Pull::Collection(SubjectType::Anime));
        pulled.mark(Pull::Calendar);
        pulled.clear();
        for key in [
            Pull::Progress,
            Pull::Collection(SubjectType::Anime),
            Pull::Calendar,
        ] {
            assert!(pulled.opens_with_pull(key, false), "{key:?}");
            assert!(!pulled.pulled(key), "{key:?}");
        }
    }

    #[test]
    fn a_load_that_never_landed_stays_unpulled() {
        // Record success only after the result arrives, so a failed request can be retried.
        let pulled = PulledSets::default();
        assert!(!pulled.pulled(Pull::Collection(SubjectType::Book)));
        assert!(pulled.opens_with_pull(Pull::Collection(SubjectType::Book), false));
    }
}
