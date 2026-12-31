//! History restores the subject of each visit. Permanent pages keep one
//! scroll position per page for the session, even after a history branch.
//! Temporary pages release their positions with their history entries.

use crate::page::Page;
use crate::scroll_slots::ScrollSlot;

/// Most pages kept in one direction of [`NavHistory`]; the oldest fall off
/// first when a step would push past it.
pub const NAV_HISTORY_LIMIT: usize = 50;

/// One page instance in the path: the page, the scroll slot its content was
/// scrolled at, and the subject it was opened on (0 for pages without one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavEntry {
    pub page: Page,
    pub slot: ScrollSlot,
    pub subject: i64,
}

/// Where the back/forward gestures can retrace, plus the temporary tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavHistory {
    /// Instances behind the current one, most recent step last.
    back: Vec<NavEntry>,
    /// Instances stepped back over, nearest step last.
    forward: Vec<NavEntry>,
    /// The instance on display.
    current: NavEntry,
    /// Permanent pages keep their identity even when shown in the More tab.
    page_slots: Vec<(Page, ScrollSlot)>,
    /// The next [`ScrollSlot`] to hand out (never reused).
    next_slot: ScrollSlot,
    /// The temporary tab on show (章节/详情/登录, or 用户/设置/关于 in top
    /// navigation mode), if any.
    temp_tab: Option<Page>,
    /// The navigation sits at the top: 用户/设置/关于 are temporary tabs of
    /// the More menu then. The side rail's bottom group keeps them ordinary
    /// pages in side mode.
    top_nav: bool,
    /// Whether a real page has been shown yet. The app boots on a placeholder
    /// page before the startup options dispatch their navigation, so the very
    /// first step has no origin the user ever saw — it must not become a back
    /// target.
    landed: bool,
}

impl Default for NavHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl NavHistory {
    /// A fresh history on the boot placeholder (the page `App::new` starts
    /// on): its entry exists but is never a back target.
    pub fn new() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
            current: NavEntry {
                page: Page::Calendar,
                slot: 0,
                subject: 0,
            },
            page_slots: Vec::new(),
            next_slot: 1,
            temp_tab: None,
            top_nav: false,
            landed: false,
        }
    }

    /// Tell the history which navigation mode is drawn: top mode treats
    /// 用户/设置/关于 as temporary tabs (the More menu opens them there),
    /// while the side rail's bottom group keeps them ordinary pages.
    /// Switching reconciles the current tab: entering top mode on one of
    /// those pages opens its tab; leaving top mode drops that tab.
    pub fn set_top_nav(&mut self, top: bool) {
        if self.top_nav == top {
            return;
        }
        self.top_nav = top;
        let page = self.current.page;
        if top {
            if Page::BOTTOM.contains(&page) {
                self.temp_tab = Some(page);
            }
        } else if self.temp_tab.is_some_and(|tab| Page::BOTTOM.contains(&tab)) {
            self.temp_tab = None;
        }
    }

    /// Whether `page` is a temporary page in the current mode: the intrinsic
    /// ones always, and 用户/设置/关于 while the top strip is the navigation.
    fn is_temporary(&self, page: Page) -> bool {
        page.is_temp() || (self.top_nav && Page::BOTTOM.contains(&page))
    }

    /// Record a visit, including the first landing on the placeholder's page.
    /// Reloading the current visit leaves both directions of history intact.
    pub fn enter(&mut self, to: Page, subject: i64) {
        if self.landed {
            if to == self.current.page && subject == self.current.subject {
                return;
            }
            self.forward.clear();
            Self::push_capped(&mut self.back, self.current);
        }
        self.landed = true;
        self.current = NavEntry {
            page: to,
            slot: self.slot_for(to),
            subject,
        };
        if self.is_temporary(to) {
            self.temp_tab = Some(to);
        }
    }

    /// Step back; returns the instance to show. The instance stepped out of
    /// becomes forward history, keeping its own slot.
    pub fn pop(&mut self) -> Option<NavEntry> {
        let prev = self.back.pop()?;
        Self::push_capped(&mut self.forward, self.current);
        self.step_tab(self.current.page, prev.page);
        self.current = prev;
        Some(prev)
    }

    /// Step forward (the mouse forward button); returns the instance to show
    /// and records the current one as back history. The rest of the forward
    /// history stays for further steps.
    pub fn advance(&mut self) -> Option<NavEntry> {
        let next = self.forward.pop()?;
        Self::push_capped(&mut self.back, self.current);
        self.step_tab(self.current.page, next.page);
        self.current = next;
        Some(next)
    }

    /// A withdrawn detail must not remain reachable through Forward or a
    /// history entry. Keep the matching episode slot for the retry prompt.
    pub fn discard_detail(&mut self, subject: i64) {
        let keep = |entry: &NavEntry| entry.page != Page::Detail || entry.subject != subject;
        self.back.retain(keep);
        self.forward.retain(keep);
        if !keep(&self.current) {
            self.current = match self.back.last().copied() {
                Some(previous) if previous.page == Page::Episode && previous.subject == subject => {
                    self.back.pop();
                    previous
                }
                _ => NavEntry {
                    page: Page::Episode,
                    slot: self.allocate(),
                    subject,
                },
            };
            self.temp_tab = Some(Page::Episode);
        } else if self.temp_tab == Some(Page::Detail)
            && self.current.page != Page::Detail
            && !self.back.iter().any(|entry| entry.page == Page::Detail)
        {
            self.temp_tab = None;
        }
    }

    /// The instance on display.
    pub fn current(&self) -> NavEntry {
        self.current
    }

    /// The instance on display, once a real page has been shown
    /// (`Self::landed`); `None` while only the boot placeholder has
    /// stood. A session entry (the login guide) records this as the page
    /// behind it — there is no source to restore before the first landing.
    pub fn current_shown(&self) -> Option<NavEntry> {
        self.landed.then_some(self.current)
    }

    /// The scroll slot of the instance on display: the page column rides this
    /// handle (`frontend/mod.rs::page_scroll`).
    pub fn current_slot(&self) -> ScrollSlot {
        self.current.slot
    }

    /// Each session slot once, plus the temporary visits still reachable.
    pub fn live_slots(&self) -> Vec<ScrollSlot> {
        if !self.landed {
            return vec![self.current.slot];
        }
        let visits = self.back.iter().chain([&self.current]).chain(&self.forward);
        self.page_slots
            .iter()
            .map(|&(_, slot)| slot)
            .chain(
                visits
                    .filter(|entry| entry.page.is_temp())
                    .map(|entry| entry.slot),
            )
            .collect()
    }

    /// The temporary tab on show (章节/详情/登录, or 用户/设置/关于 in top
    /// navigation mode), if any.
    pub fn temp_tab(&self) -> Option<Page> {
        self.temp_tab
    }

    /// Whether Back has somewhere to go.
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Whether the mouse forward button has somewhere to go.
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Forget the path and the temporary tab, for a session change (login /
    /// logout) where the pages behind belong to another session. The page the
    /// user is left on is a fresh landing page — a **new** instance with a new
    /// scroll slot: its next step is recorded normally.
    pub fn clear(&mut self, keep: Page) {
        self.clear_on(keep, 0);
    }

    /// [`Self::clear`] with the subject the fresh landing page shows (0 for
    /// pages that carry none): the login guide's 游客访问 exit re-opens a
    /// subject page (章节/详情) on the subject it was entered from.
    pub fn clear_on(&mut self, keep: Page, subject: i64) {
        self.back.clear();
        self.forward.clear();
        self.page_slots.clear();
        self.temp_tab = None;
        self.landed = true;
        self.current = NavEntry {
            page: keep,
            slot: self.slot_for(keep),
            subject,
        };
    }

    fn slot_for(&mut self, page: Page) -> ScrollSlot {
        if page.is_temp() {
            return self.allocate();
        }
        if let Some(&(_, slot)) = self.page_slots.iter().find(|(saved, _)| *saved == page) {
            return slot;
        }
        let slot = self.allocate();
        self.page_slots.push((page, slot));
        slot
    }

    /// Hand out the next slot. Slots are unique for all time: a slot id
    /// released with its entry is never reissued, so a dropped scroll handle
    /// can never be mistaken for a live one (`crate::scroll_slots`).
    fn allocate(&mut self) -> ScrollSlot {
        let slot = self.next_slot;
        self.next_slot += 1;
        slot
    }

    /// The tab rule for a back/forward step: landing on a temporary page
    /// shows its tab again, and leaving the temporary page closes the tab it
    /// leaves behind; between ordinary pages a lingering tab stays.
    fn step_tab(&mut self, from: Page, to: Page) {
        if self.is_temporary(to) {
            self.temp_tab = Some(to);
        } else if self.is_temporary(from) {
            self.temp_tab = None;
        }
    }

    /// Keep the most recent [`NAV_HISTORY_LIMIT`] visits in each direction.
    fn push_capped(side: &mut Vec<NavEntry>, entry: NavEntry) {
        side.push(entry);
        if side.len() > NAV_HISTORY_LIMIT {
            side.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discarded_detail_does_not_drop_unrelated_steps() {
        let mut nav = NavHistory::new();
        nav.enter(Page::Episode, 2);
        nav.enter(Page::Detail, 2);
        nav.enter(Page::Episode, 1);
        nav.enter(Page::Detail, 1);
        nav.pop();
        nav.discard_detail(1);
        assert!(!nav.can_forward());
        nav.pop();
        nav.discard_detail(1);
        assert_eq!(nav.current().subject, 2);
        assert_eq!(nav.current().page, Page::Detail);
        assert_eq!(nav.temp_tab(), Some(Page::Detail));
    }

    /// A history as the app has it right after startup: the placeholder page
    /// stepped over onto the real landing page.
    fn after_landing(landing: Page) -> NavHistory {
        let mut nav = NavHistory::new();
        nav.enter(landing, 0);
        nav
    }

    fn assert_registry_is_sound(nav: &NavHistory) {
        let live = nav.live_slots();
        let mut seen = live.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), live.len(), "duplicate live scroll handle");
        for entry in nav.back.iter().chain([&nav.current]).chain(&nav.forward) {
            assert!(live.contains(&entry.slot));
        }
    }

    // -- pushing -----------------------------------------------------------

    #[test]
    fn entering_records_the_instance_came_from() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Search, 0);
        assert!(nav.can_back());
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
    }

    #[test]
    fn re_entering_the_current_page_records_nothing() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Search, 0);
        nav.enter(Page::Search, 0);
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
        assert_eq!(nav.pop(), None);
    }

    #[test]
    fn the_first_step_has_no_origin_to_reach() {
        // The app boots on a placeholder page before startup options pick
        // the real landing page: that placeholder must never become a target.
        let mut nav = NavHistory::new();
        nav.enter(Page::Episode, 7);
        assert!(!nav.can_back());
        assert_eq!(nav.pop(), None);
        // But the temp tab still opens for the landing page.
        assert_eq!(nav.temp_tab(), Some(Page::Episode));
        // And the second step records the landing page.
        nav.enter(Page::Progress, 0);
        assert_eq!(
            nav.pop().map(|entry| (entry.page, entry.subject)),
            Some((Page::Episode, 7))
        );
    }

    #[test]
    fn landing_on_the_placeholders_own_page_still_counts_as_landed() {
        // Guest boot: the startup step lands on the placeholder page itself
        // (the calendar). The user's first real step — a schedule card
        // opening the subject page — must still record where it came from,
        // so Back retraces to the calendar instead of standing still.
        let mut nav = NavHistory::new();
        nav.enter(Page::Calendar, 0); // the boot dispatch
        nav.enter(Page::Episode, 3); // the schedule card
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Calendar));
    }

    #[test]
    fn a_new_subject_on_the_same_page_is_a_new_instance() {
        // 章节 for one subject, then another (卡片 → 章节 → 卡片 → 章节): the
        // second subject page is a step of its own — its own scroll slot and
        // its own back target.
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Episode, 5);
        nav.enter(Page::Episode, 9);
        assert_eq!(
            nav.pop().map(|entry| (entry.page, entry.subject)),
            Some((Page::Episode, 5))
        );
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
    }

    // -- popping -----------------------------------------------------------

    #[test]
    fn back_walks_the_path_taken_one_page_at_a_time() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Detail, 5);
        nav.enter(Page::Episode, 5);
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Detail));
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
        assert_eq!(nav.pop(), None);
    }

    #[test]
    fn forward_walks_the_steps_back_over_again() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Detail, 5);
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
        assert!(nav.can_forward());
        assert_eq!(nav.advance().map(|entry| entry.page), Some(Page::Detail));
        assert_eq!(nav.advance(), None);
        // The step forward is recorded as back history again.
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
    }

    // -- branching --------------------------------------------------------

    #[test]
    fn entering_a_new_page_drops_the_forward_history() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Collection, 0);
        nav.enter(Page::Calendar, 0);
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Collection));
        assert!(nav.can_forward());
        // A new path branches off: the abandoned step goes.
        nav.enter(Page::Search, 0);
        assert!(!nav.can_forward());
        assert_eq!(nav.advance(), None);
        // The branch itself is retraced back to the fork, then on.
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Collection));
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
    }

    #[test]
    fn re_entering_the_current_page_keeps_the_forward_history() {
        // Clicking the page one is already on is not a navigation.
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Collection, 0);
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
        nav.enter(Page::Progress, 0);
        assert!(nav.can_forward());
        assert_eq!(
            nav.advance().map(|entry| entry.page),
            Some(Page::Collection)
        );
    }

    // -- the cap ----------------------------------------------------------

    #[test]
    fn the_stack_is_capped_and_the_oldest_pages_fall_off() {
        let mut nav = after_landing(Page::Progress);
        for i in 0..(NAV_HISTORY_LIMIT as i64 + 10) {
            let to = if i % 2 == 0 {
                Page::Search
            } else {
                Page::Collection
            };
            nav.enter(to, 0);
        }
        // Walking back exhausts exactly NAV_HISTORY_LIMIT pages, the newest
        // first, and then stops: the overflow pages are gone.
        let mut steps = 0;
        while let Some(_prev) = nav.pop() {
            steps += 1;
            assert!(steps <= NAV_HISTORY_LIMIT, "the cap leaked");
        }
        assert_eq!(steps, NAV_HISTORY_LIMIT);
    }

    #[test]
    fn forward_history_is_capped_too() {
        let mut nav = after_landing(Page::Progress);
        for i in 0..(NAV_HISTORY_LIMIT as i64 + 5) {
            let to = if i % 2 == 0 {
                Page::Search
            } else {
                Page::Collection
            };
            nav.enter(to, 0);
        }
        // Walking back builds forward history page for page; neither side
        // may outgrow the cap.
        let mut popped = 0;
        while let Some(_prev) = nav.pop() {
            popped += 1;
            assert!(popped <= NAV_HISTORY_LIMIT, "the cap leaked");
        }
        let mut walked = 0;
        while let Some(_next) = nav.advance() {
            walked += 1;
            assert!(walked <= NAV_HISTORY_LIMIT, "the forward cap leaked");
        }
        assert_eq!(walked, popped);
    }

    // -- scroll slots ----------------------------------------

    #[test]
    fn permanent_pages_share_only_their_own_position_across_navigation_modes() {
        let mut nav = NavHistory::new();
        let mut positions = Vec::new();
        for page in Page::NAV.into_iter().chain(Page::BOTTOM) {
            nav.enter(page, 0);
            assert!(
                !positions
                    .iter()
                    .any(|&(_, slot)| slot == nav.current_slot())
            );
            positions.push((page, nav.current_slot()));
        }
        nav.set_top_nav(true);
        for &(page, slot) in &positions {
            nav.enter(page, 0);
            assert_eq!(nav.current_slot(), slot);
        }
        assert_eq!(nav.live_slots().len(), positions.len());
        while let Some(entry) = nav.pop() {
            assert!(positions.contains(&(entry.page, entry.slot)));
        }
        while let Some(entry) = nav.advance() {
            assert!(positions.contains(&(entry.page, entry.slot)));
        }
        assert_registry_is_sound(&nav);
    }

    #[test]
    fn page_positions_survive_branching_and_history_expiry_until_session_reset() {
        let mut nav = after_landing(Page::Calendar);
        let calendar = nav.current_slot();
        nav.enter(Page::Search, 0);
        let search = nav.current_slot();
        nav.pop();
        for subject in 1..=NAV_HISTORY_LIMIT as i64 + 1 {
            nav.enter(Page::Episode, subject);
            let live = nav.live_slots();
            assert!(live.contains(&calendar) && live.contains(&search));
        }
        nav.enter(Page::Search, 0);
        assert_eq!(nav.current_slot(), search);
        nav.enter(Page::Calendar, 0);
        assert_eq!(nav.current_slot(), calendar);
        nav.clear(Page::Calendar);
        assert_ne!(nav.current_slot(), calendar);
        assert_eq!(nav.live_slots(), [nav.current_slot()]);
        nav.enter(Page::Search, 0);
        assert_ne!(nav.current_slot(), search);
    }

    #[test]
    fn two_detail_instances_keep_their_own_slots() {
        // Stack with two 详情 instances — different subjects and the same
        // subject twice: four entries, four slots, no two alike ("栈中两个
        // 详情页（同条目与不同条目）滚动互不串").
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Detail, 5);
        let first = nav.current_slot();
        nav.enter(Page::Search, 0);
        nav.enter(Page::Detail, 7);
        let second = nav.current_slot();
        nav.enter(Page::Progress, 0);
        nav.enter(Page::Detail, 5);
        let third = nav.current_slot();
        assert_ne!(first, second);
        assert_ne!(first, third);
        assert_ne!(second, third);
        assert_registry_is_sound(&nav);
        // Every instance alive at once is in the registry together.
        let live = nav.live_slots();
        assert!(live.contains(&first) && live.contains(&second) && live.contains(&third));
    }

    #[test]
    fn back_restores_each_instances_own_slot() {
        // "返回恢复各自位置": each instance was scrolled where it was left,
        // and the step back lands on that exact slot.
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Detail, 5);
        let detail_five = nav.current_slot();
        nav.enter(Page::Search, 0);
        let search = nav.current_slot();
        nav.enter(Page::Detail, 5);
        let detail_five_again = nav.current_slot();
        assert_ne!(detail_five, detail_five_again);

        let back = nav.pop().expect("a step back");
        assert_eq!((back.page, back.slot), (Page::Search, search));
        assert_eq!(nav.current_slot(), search, "the search instance moved slot");
        let back = nav.pop().expect("a step back");
        assert_eq!((back.page, back.slot), (Page::Detail, detail_five));
        assert_eq!(nav.current_slot(), detail_five);
        // Forward too: the newer instance comes back on its own slot.
        let forward = nav.advance().expect("a step forward");
        assert_eq!((forward.page, forward.slot), (Page::Search, search));
        let forward = nav.advance().expect("a step forward");
        assert_eq!(
            (forward.page, forward.slot),
            (Page::Detail, detail_five_again)
        );
        assert_registry_is_sound(&nav);
    }

    #[test]
    fn a_data_reload_does_not_clear_the_slot() {
        // 章节 loading its episodes is no navigation: the instance keeps its
        // slot across a re-enter of the very same page and subject.
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Episode, 5);
        let slot = nav.current_slot();
        nav.enter(Page::Episode, 5); // re-shown while data arrives
        assert_eq!(nav.current_slot(), slot);
        assert_registry_is_sound(&nav);
    }

    #[test]
    fn released_temporary_slots_leave_the_registry() {
        let mut nav = NavHistory::new();
        nav.enter(Page::Episode, 1);
        let mut issued = nav.live_slots();
        // Past the cap: the overflow entries fall off with their slots, and
        // the registry never outgrows the path.
        for i in 0..(NAV_HISTORY_LIMIT as i64 + 5) {
            nav.enter(Page::Episode, i + 2);
            issued.push(nav.current_slot());
            assert_registry_is_sound(&nav);
            assert!(
                nav.live_slots().len() <= NAV_HISTORY_LIMIT + 1,
                "the registry grew past the cap"
            );
        }
        let mut unique = issued.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), issued.len(), "a released slot was reissued");

        // Walking the whole path back moves the instances to the forward
        // side (still live); a branch then abandons them all at once.
        while nav.pop().is_some() {}
        assert!(
            nav.live_slots().len() > NAV_HISTORY_LIMIT / 2,
            "the path should still be deep before the branch"
        );
        nav.enter(Page::Detail, 42);
        assert_eq!(
            nav.live_slots().len(),
            2,
            "the abandoned branch kept its slots"
        );

        // A session change keeps only the fresh landing page.
        nav.clear(Page::Login);
        assert_eq!(nav.live_slots().len(), 1);
        assert_eq!(nav.current_slot(), nav.live_slots()[0]);
    }

    #[test]
    fn only_a_shown_page_is_an_origin_to_restore() {
        // 首启引导 has no source behind it: the boot placeholder has never
        // been a page the user saw, so a session entry records `None` until
        // the first real landing — and every real page after that one.
        let nav = NavHistory::new();
        assert_eq!(nav.current_shown(), None, "the placeholder is no source");
        let mut nav = nav;
        nav.enter(Page::Calendar, 0);
        assert_eq!(nav.current_shown(), Some(nav.current()));
        nav.enter(Page::Detail, 5);
        assert_eq!(
            nav.current_shown(),
            Some(NavEntry {
                page: Page::Detail,
                subject: 5,
                ..nav.current()
            })
        );
    }

    #[test]
    fn a_session_change_can_land_on_a_subject_page() {
        // `clear_on` is `clear` with the subject the fresh landing shows:
        // the 游客访问 exit re-opens 章节/详情 on the subject the guide was
        // entered from, as a fresh instance like every session landing.
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::Episode, 7);
        let old_slot = nav.current_slot();
        nav.clear_on(Page::Episode, 7);
        let landed = nav.current();
        assert_eq!((landed.page, landed.subject), (Page::Episode, 7));
        assert_ne!(landed.slot, old_slot, "the landing is a fresh instance");
        assert!(
            !nav.can_back(),
            "the path behind belongs to the session left"
        );
        assert_registry_is_sound(&nav);
    }

    #[test]
    fn top_mode_makes_the_more_pages_temporary_tabs() {
        let mut nav = after_landing(Page::Progress);
        nav.set_top_nav(true);
        nav.enter(Page::User, 0);
        assert_eq!(nav.temp_tab(), Some(Page::User));
        // The one temporary tab is replaced by the next More entry.
        nav.enter(Page::Settings, 0);
        assert_eq!(nav.temp_tab(), Some(Page::Settings));
        // Stepping back onto the previous temporary page resumes its tab;
        // stepping out of it closes the tab behind.
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::User));
        assert_eq!(nav.temp_tab(), Some(Page::User));
        assert_eq!(nav.pop().map(|entry| entry.page), Some(Page::Progress));
        assert_eq!(nav.temp_tab(), None);
    }

    #[test]
    fn side_mode_keeps_the_more_pages_as_ordinary_pages() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::User, 0);
        assert_eq!(nav.temp_tab(), None);
    }

    #[test]
    fn switching_navigation_mode_reconciles_the_temporary_tab() {
        let mut nav = after_landing(Page::Progress);
        nav.enter(Page::User, 0);
        assert_eq!(nav.temp_tab(), None);
        // Side → top on a bottom page: the page becomes the temporary tab.
        nav.set_top_nav(true);
        assert_eq!(nav.temp_tab(), Some(Page::User));
        // Top → side: the bottom page's tab closes (the rail selects it).
        nav.set_top_nav(false);
        assert_eq!(nav.temp_tab(), None);
        // Intrinsic temporary pages are unaffected by the mode switch.
        nav.enter(Page::Episode, 1);
        nav.set_top_nav(true);
        assert_eq!(nav.temp_tab(), Some(Page::Episode));
    }
}
