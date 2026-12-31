//! Search page state machine: six category tabs, incremental loading and the
//! suggestion debounce.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The flyout shows names only. Keep the first occurrence in server order,
/// even when a translated title matches another work's original title.
pub fn suggestion_names(items: &[bangumi_core::models::SubjectForSearch]) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .iter()
        .map(|item| {
            let cn = item.base.name_cn.trim();
            if cn.is_empty() {
                item.base.name.trim()
            } else {
                cn
            }
        })
        .filter(|name| !name.is_empty() && seen.insert(*name))
        .map(str::to_owned)
        .collect()
}

/// Search categories in tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SearchCategory {
    #[default]
    All,
    Anime,
    Book,
    Music,
    Game,
    Real,
}

impl SearchCategory {
    pub const ALL: [SearchCategory; 6] = [
        Self::All,
        Self::Anime,
        Self::Book,
        Self::Music,
        Self::Game,
        Self::Real,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::All)
    }

    /// The catalog key of the tab label (the five categories map onto
    /// `domain.subjectType.*`, the "all" tab onto its own key).
    pub fn title_key(self) -> &'static str {
        use crate::domain::SUBJECT_TYPE_ALL;
        match self {
            Self::All => SUBJECT_TYPE_ALL,
            Self::Anime => "domain.subjectType.anime",
            Self::Book => "domain.subjectType.book",
            Self::Music => "domain.subjectType.music",
            Self::Game => "domain.subjectType.game",
            Self::Real => "domain.subjectType.real",
        }
    }

    pub fn title(self) -> String {
        crate::domain::label(self.title_key())
    }

    /// The `type` query parameter (`""` for all).
    pub fn api_type(self) -> Option<bangumi_core::models::SubjectType> {
        use bangumi_core::models::SubjectType::*;
        match self {
            Self::All => None,
            Self::Anime => Some(Anime),
            Self::Book => Some(Book),
            Self::Music => Some(Music),
            Self::Game => Some(Game),
            Self::Real => Some(Real),
        }
    }

    /// Which collection verbs this category uses in the status menu.
    pub fn subject_type(self) -> bangumi_core::models::SubjectType {
        use bangumi_core::models::SubjectType;
        self.api_type().unwrap_or(SubjectType::Anime)
    }
}

/// Overlay the page's batch status response. Guests and subjects absent from the response
/// keep their unmarked state.
pub fn fill_status<F>(items: &mut [bangumi_core::models::SubjectForSearch], mut status_of: F)
where
    F: FnMut(i64) -> Option<bangumi_core::models::CollectionStatusType>,
{
    for item in items {
        if item.status.is_none()
            && let Some(status) = status_of(item.base.id)
        {
            item.status = Some(status);
        }
    }
}

/// One page of incremental results.
#[derive(Debug, Clone, Default)]
pub struct SearchPageState {
    /// The keyword this tab was last searched with.
    pub last_query: String,
    pub items: Vec<bangumi_core::models::SubjectForSearch>,
    pub total: i64,
    pub loading: bool,
    pub finished: bool,
    /// Advance the offset by [`PAGE_SIZE`] after each request so short pages cannot repeat
    /// their own tail.
    pub fetched: i64,
    /// The last load failed. Auto-loading stays parked until the scroller
    /// moves again (a fresh "reached the bottom" gesture), so a persistent
    /// failure cannot spin request after request; a manual re-search resets
    /// the flag through [`SearchState::reset_page`].
    pub failed: bool,
}

/// Request size and offset stride for one search page.
pub const PAGE_SIZE: i64 = 20;

impl SearchPageState {
    /// Status line under the grid (the loading hint is the shared
    /// `common.loading`).
    pub fn status_text(&self) -> String {
        if self.loading {
            bangumi_core::tr!("common.loading")
        } else if self.finished && self.items.is_empty() {
            bangumi_core::tr!("pages.search.empty")
        } else if self.finished {
            bangumi_core::tr!("pages.search.finished")
        } else if self.failed {
            bangumi_core::tr!("pages.search.failed")
        } else {
            String::new()
        }
    }

    /// Whether a landing result belongs to this tab's in-flight load: the
    /// query this tab was searched with, and the `start` offset the load was
    /// issued for (so a superseded or duplicated page can never re-append —
    /// the stale-result rule of `JobResult::Search`, tightened to the load's
    /// own identity). A result for any other identity is dropped and the
    /// load that owns the tab keeps the busy flag.
    pub fn accepts(&self, text: &str, offset: i64) -> bool {
        self.loading && self.last_query == text && self.fetched == offset
    }

    /// Deduplicate results by subject ID when page boundaries shift. Stop at the reported
    /// total or an empty page.
    pub fn merge_results(
        &mut self,
        items: Vec<bangumi_core::models::SubjectForSearch>,
        total: i64,
    ) {
        self.loading = false;
        self.failed = false;
        self.total = total;
        if items.is_empty() {
            self.finished = true;
            return;
        }
        for item in items {
            if !self.items.iter().any(|seen| seen.base.id == item.base.id) {
                self.items.push(item);
            }
        }
        self.fetched += PAGE_SIZE;
        if self.fetched >= total {
            self.finished = true;
        }
    }

    /// A failed load: the page stays retryable (`finished` is untouched) and
    /// auto-loading parks until the scroller moves again ([`Self::wants_more`]).
    pub fn fail(&mut self) {
        self.loading = false;
        self.failed = true;
    }

    /// Whether the view should ask for the next page now. `near` is
    /// [`near_bottom`]; `rearm` says the scroller has moved since the last
    /// request (a fresh bottom gesture), which is what un-parks a failed
    /// page — without it a persistent failure would spin forever. A tab
    /// that was never searched has no query to extend.
    pub fn wants_more(&self, near: bool, rearm: bool) -> bool {
        near && !self.last_query.trim().is_empty()
            && !self.loading
            && !self.finished
            && !(self.failed && !rearm)
    }
}

/// Whether the results view asks for its next page: the content does not
/// fill the viewport (there is nothing to scroll — keep loading until it
/// fills or runs out), or the scroll position (`scrolled_y` px down from the
/// top) is within `prefetch` px of the end.
pub fn near_bottom(content_h: f32, viewport_h: f32, scrolled_y: f32, prefetch: f32) -> bool {
    content_h <= viewport_h || scrolled_y + viewport_h >= content_h - prefetch
}

/// State of the whole search page.
#[derive(Debug, Clone, Default)]
pub struct SearchState {
    pub text: String,
    pub category: SearchCategory,
    pub pages: [SearchPageState; 6],
    pub suggestions: Vec<String>,
    /// Invalidates both pending timers and late replies, including A → B → A.
    suggestion_revision: u64,
    /// Edits reopen suggestions. Choosing an item or submitting closes the list
    /// immediately, even while a request is outstanding.
    pub suggestions_open: bool,
}

impl SearchState {
    pub fn page(&self) -> &SearchPageState {
        &self.pages[self.category.index()]
    }

    pub fn page_mut(&mut self) -> &mut SearchPageState {
        let i = self.category.index();
        &mut self.pages[i]
    }

    /// Route each result to its requesting tab even if the user changed tabs.
    pub fn page_at(&self, category: SearchCategory) -> &SearchPageState {
        &self.pages[category.index()]
    }

    /// [`Self::page_at`], mutable.
    pub fn page_at_mut(&mut self, category: SearchCategory) -> &mut SearchPageState {
        &mut self.pages[category.index()]
    }

    /// Called on tab switch: run a search only when the keyword changed.
    pub fn needs_search(&self) -> bool {
        self.page().last_query != self.text
    }

    /// Numeric input is an ID, even while too long to fit in an i64.
    pub fn open_suggestions(&mut self) {
        self.suggestion_revision = self.suggestion_revision.wrapping_add(1);
        self.suggestions.clear();
        self.suggestions_open = self.text.trim().chars().any(|c| !c.is_numeric());
    }

    pub fn suggestion_revision(&self) -> Option<u64> {
        self.suggestions_open.then_some(self.suggestion_revision)
    }

    /// A committed choice — a suggestion click or a submitted query —
    /// collapses the drop-down immediately (original `SuggestionChosen` /
    /// `QuerySubmitted`), not when the results land.
    pub fn close_suggestions(&mut self) {
        self.suggestions_open = false;
    }

    /// Reset one tab before a fresh search.
    pub fn reset_page(&mut self) {
        let text = self.text.clone();
        let page = self.page_mut();
        page.last_query = text;
        page.items.clear();
        page.total = 0;
        page.loading = true;
        page.finished = false;
        page.fetched = 0;
        page.failed = false;
    }

    /// Next request offset.
    pub fn next_offset(&self) -> i64 {
        self.page().fetched
    }

    /// Merge one loaded page of results into the tab on screen
    /// ([`SearchPageState::merge_results`]).
    pub fn merge_results(
        &mut self,
        items: Vec<bangumi_core::models::SubjectForSearch>,
        total: i64,
    ) {
        self.page_mut().merge_results(items, total);
    }

    /// True when the input is a bare subject id.
    pub fn parse_subject_id(text: &str) -> Option<i64> {
        let t = text.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            t.parse().ok()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One result row carrying `id` (the dedup key).
    fn item(id: i64) -> bangumi_core::models::SubjectForSearch {
        bangumi_core::models::SubjectForSearch {
            base: bangumi_core::models::SubjectBase {
                id,
                ..Default::default()
            },
            status: None,
        }
    }

    /// A page of `n` rows starting at `from`.
    fn page(from: i64, n: i64) -> Vec<bangumi_core::models::SubjectForSearch> {
        (from..from + n).map(item).collect()
    }

    #[test]
    fn detects_numeric_input() {
        assert_eq!(SearchState::parse_subject_id(" 123 "), Some(123));
        assert_eq!(SearchState::parse_subject_id("abc"), None);
        assert_eq!(SearchState::parse_subject_id(""), None);
    }

    #[test]
    fn incremental_pages_finish_at_total() {
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        s.merge_results(page(0, 20), 25);
        assert!(!s.page().finished);
        s.merge_results(page(20, 5), 25);
        assert!(s.page().finished);
        assert_eq!(s.page().items.len(), 25);
    }

    #[test]
    fn count_is_the_loaded_item_count() {
        // Count only the distinct subjects visible in the loaded pages.
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        s.merge_results(page(0, 20), 45);
        assert_eq!(s.page().items.len(), 20);
        // The next page overlaps the previous one's tail (18..24): only the
        // five unseen rows join, the count never double-counts.
        s.merge_results(page(18, 7), 45);
        assert_eq!(s.page().items.len(), 25);
        assert_eq!(s.next_offset(), 2 * PAGE_SIZE);
    }

    #[test]
    fn a_short_page_still_advances_the_offset_by_the_stride() {
        // A short response still advances the full request stride.
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        assert_eq!(s.next_offset(), 0);
        s.merge_results(page(0, 12), 30);
        assert_eq!(s.next_offset(), PAGE_SIZE);
        assert!(!s.page().finished);
    }

    #[test]
    fn empty_page_ends_the_run() {
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        s.merge_results(Vec::new(), 30);
        assert!(s.page().finished);
        assert!(s.page().items.is_empty());
    }

    #[test]
    fn a_failed_load_stays_retryable_and_parks_auto_loading() {
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        s.merge_results(page(0, 20), 60);
        s.page_mut().loading = true;
        s.page_mut().fail();
        // Retryable: the run did not end...
        assert!(!s.page().finished);
        assert!(s.page().failed);
        // ...but auto-loading stays parked until the scroller moves again.
        assert!(!s.page().wants_more(true, false));
        assert!(s.page().wants_more(true, true));
        // A landed page clears the park.
        s.page_mut().loading = true;
        s.merge_results(page(20, 20), 60);
        assert!(!s.page().failed);
        assert!(s.page().wants_more(true, false));
    }

    #[test]
    fn auto_load_gates_on_busy_and_finish() {
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        // A load in flight never stacks a second one.
        assert!(!s.page().wants_more(true, true));
        s.merge_results(page(0, 20), 20);
        // Finished at the total: nothing more to ask for.
        assert!(s.page().finished);
        assert!(!s.page().wants_more(true, true));
    }

    #[test]
    fn near_bottom_tracks_the_viewport_and_the_end() {
        // Unfilled viewport: nothing to scroll — keep loading at any offset.
        assert!(near_bottom(300., 500., 0., 120.));
        // Past the prefetch band: ask for more.
        assert!(near_bottom(1000., 500., 380., 120.));
        // Well above the end: wait.
        assert!(!near_bottom(1000., 500., 100., 120.));
    }

    #[test]
    fn a_result_lands_only_for_its_own_load() {
        let mut s = SearchState {
            text: "a".into(),
            ..Default::default()
        };
        s.reset_page();
        let page = s.page_at(SearchCategory::All);
        // Right query and the offset the load was issued for.
        assert!(page.accepts("a", 0));
        // A superseded query, or a page whose offset no longer matches (a
        // duplicate delivery), is dropped instead of re-appended.
        assert!(!page.accepts("b", 0));
        assert!(!page.accepts("a", 20));
    }

    #[test]
    fn suggestions_follow_text_edits_and_close_on_commit() {
        let mut s = SearchState::default();
        assert!(!s.suggestions_open);
        // Editing the text expands the drop-down even while results are on
        // the page (the result count must not suppress it).
        s.text = "test".into();
        s.open_suggestions();
        assert!(s.suggestions_open);
        let first = s.suggestion_revision();
        // A committed choice collapses it right away, before any result
        // lands...
        s.close_suggestions();
        assert!(!s.suggestions_open);
        assert_eq!(s.suggestion_revision(), None);
        // ...and the next text edit re-opens it.
        s.open_suggestions();
        assert!(s.suggestions_open);
        assert_ne!(s.suggestion_revision(), first);
    }

    #[test]
    fn numeric_edits_invalidate_suggestions_without_starting_a_lookup() {
        let mut s = SearchState::default();
        for text in [
            "",
            "  ",
            " 0007 ",
            "１２３",
            "123456789012345678901234567890",
        ] {
            s.suggestions.push("stale".into());
            s.text = text.into();
            s.open_suggestions();
            assert_eq!(s.suggestion_revision(), None);
            assert!(s.suggestions.is_empty());
        }
        s.text = "test 123".into();
        s.open_suggestions();
        assert!(s.suggestion_revision().is_some());
    }

    #[test]
    fn suggestions_deduplicate_display_names_across_types_in_server_order() {
        let mut items = page(1, 5);
        items[0].base.kind = 2;
        items[0].base.name_cn = "B".into();
        items[1].base.name_cn = "A".into();
        items[2].base.kind = 1;
        items[2].base.name_cn = " B ".into();
        items[3].base.name_cn = " ".into();
        items[3].base.name = "A".into();
        items[4].base.name.clear();
        assert_eq!(suggestion_names(&items), ["B", "A"]);
    }

    #[test]
    fn fills_the_collection_mark_from_the_status_lookup() {
        let mut items = page(1, 3);
        fill_status(&mut items, |id| {
            (id == 2).then_some(bangumi_core::models::CollectionStatusType::Collect)
        });
        assert!(items[0].status.is_none());
        assert_eq!(
            items[1].status,
            Some(bangumi_core::models::CollectionStatusType::Collect)
        );
        assert!(items[2].status.is_none());
    }

    #[test]
    fn a_missing_lookup_entry_keeps_a_mark_already_on_the_result() {
        let mut items = page(1, 1);
        items[0].status = Some(bangumi_core::models::CollectionStatusType::Wish);
        fill_status(&mut items, |_| None);
        assert_eq!(
            items[0].status,
            Some(bangumi_core::models::CollectionStatusType::Wish)
        );
    }
}
