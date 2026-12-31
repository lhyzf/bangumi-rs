//! The progress page model: one row per "watching" subject with the derived
//! fields the card shows, plus the two orderings of the list.

use bangumi_core::models::*;
use serde::{Deserialize, Serialize};

/// An episode carrying the user's own watch status and a parsed air date.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EpisodeForSort {
    pub id: i64,
    pub url: String,
    pub kind: EpisodeType,
    pub sort: f64,
    pub name: String,
    pub name_cn: String,
    pub duration: String,
    pub airdate: String,
    pub comment: i64,
    pub desc: String,
    /// `Air`, `Today` or `NA`.
    pub status: String,
    pub ep_status: EpStatusType,
    /// Parsed `airdate` (`YYYY-MM-DD`), kept as a comparable string.
    pub air_date: Option<String>,
}

impl EpisodeForSort {
    pub fn from_episode(ep: &Episode) -> Self {
        // `DateTime.TryParse` semantics: only a real date counts; the raw
        // `0000-00-00` sentinel parses to None.
        let air_date =
            (!ep.airdate.is_empty() && valid_date(&ep.airdate)).then(|| ep.airdate.clone());
        Self {
            id: ep.id,
            url: ep.url.clone(),
            kind: ep.episode_type(),
            sort: ep.sort,
            name: ep.name.clone(),
            name_cn: ep.name_cn.clone(),
            duration: ep.duration.clone(),
            airdate: ep.airdate.clone(),
            comment: ep.comment,
            desc: ep.desc.clone(),
            status: ep.status.clone(),
            ep_status: EpStatusType::Remove,
            air_date,
        }
    }

    pub fn is_main(&self) -> bool {
        self.kind == EpisodeType::Main
    }

    /// Count episodes airing today as aired.
    pub fn is_aired(&self) -> bool {
        self.status.contains("Air") || self.status.contains("Today")
    }

    /// Only an explicit NA status rules out an episode as the date anchor.
    pub fn not_na(&self) -> bool {
        !self.status.contains("NA")
    }

    pub fn display_name(&self) -> String {
        if !self.name_cn.is_empty() {
            self.name_cn.clone()
        } else {
            self.name.clone()
        }
    }
}

/// Use the last aired main episode's date to anchor schedule inference. Assembly runs
/// before the card's sorted episode list exists.
pub fn air_time_anchor(eps: &[Episode]) -> Option<&str> {
    eps.iter()
        .rev()
        .find(|e| e.is_main() && !e.status.contains("NA"))
        .map(|e| e.airdate.as_str())
}

/// Whether the card's next-episode accent (brand pink) applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EpColor {
    /// There is a next episode that has already aired.
    Pink,
    Gray,
}

/// Highlight the next unmarked main episode only if it has aired. Empty lists and completed
/// shows keep the neutral color.
pub fn ep_pink(eps: Option<&[EpisodeForSort]>) -> bool {
    match eps.and_then(|eps| {
        eps.iter()
            .find(|e| e.is_main() && e.ep_status == EpStatusType::Remove)
    }) {
        Some(ep) => ep.status != "NA",
        None => false,
    }
}

/// Both book counters use `??` when the total is unknown.
pub fn count_string(count: Option<i64>) -> String {
    count.map(|c| c.to_string()).unwrap_or_else(|| "??".into())
}

/// Book completion uses chapters alone. Clamp the fraction before drawing.
pub fn book_ratio(chap: i64, chap_count: Option<i64>) -> f32 {
    let (value, max) = (chap.max(0), chap_count.unwrap_or(0).max(0));
    if max > 0 {
        (value as f32 / max as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Share episode order and user marks between the GUI and companion writes.
pub fn collect_episode_for_sort(
    subject: &SubjectLarge,
    progress: &Progress,
) -> Vec<EpisodeForSort> {
    let mut eps = sorted_episodes(subject.eps.as_deref().unwrap_or_default());
    overlay_progress(&mut eps, Some(progress));
    eps
}

fn sorted_episodes(episodes: &[Episode]) -> Vec<EpisodeForSort> {
    let mut eps: Vec<_> = episodes.iter().map(EpisodeForSort::from_episode).collect();
    eps.sort_by(|a, b| {
        a.kind.cmp(&b.kind).then_with(|| {
            a.sort
                .partial_cmp(&b.sort)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    eps
}

fn overlay_progress(eps: &mut [EpisodeForSort], progress: Option<&Progress>) {
    for ep in eps {
        ep.ep_status = progress
            .and_then(|p| p.eps.iter().find(|e| e.id == ep.id))
            .map(|e| e.status.id)
            .unwrap_or(EpStatusType::Remove);
    }
}

/// One card of the progress page.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchProgress {
    pub name: String,
    pub name_cn: String,
    pub subject_id: i64,
    pub last_touch: i64,
    pub url: String,
    pub image: String,
    pub kind: SubjectType,
    /// Display string of the air time (see `WatchProgress::process_air_time`).
    pub air_time: String,
    pub chap_count: Option<i64>,
    pub vol_count: Option<i64>,
    pub chap_status: i64,
    pub vol_status: i64,
    pub eps: Option<Vec<EpisodeForSort>>,
    pub is_updating: bool,
}

impl WatchProgress {
    pub fn from_watching(w: &Watching) -> Self {
        Self {
            name: w.subject.base.name.clone(),
            name_cn: w.subject.base.name_cn.clone(),
            image: w.subject.base.images.common.clone(),
            subject_id: w.subject_id,
            url: w.subject.base.url.clone(),
            last_touch: w.lasttouch,
            air_time: w.subject.base.air_date.clone(),
            kind: w.subject.base.subject_type(),
            chap_count: w.subject.eps_count,
            vol_count: w.subject.vols_count,
            chap_status: w.ep_status,
            vol_status: w.vol_status,
            eps: None,
            is_updating: false,
        }
    }

    pub fn display_name(&self) -> String {
        if !self.name_cn.is_empty() {
            self.name_cn.clone()
        } else {
            self.name.clone()
        }
    }

    pub fn chap_count_string(&self) -> String {
        count_string(self.chap_count)
    }

    pub fn vol_count_string(&self) -> String {
        count_string(self.vol_count)
    }

    /// Number of main episodes, or -1 when the episode list is unknown.
    pub fn eps_count(&self) -> i64 {
        self.eps
            .as_ref()
            .map(|e| e.iter().filter(|e| e.is_main()).count() as i64)
            .unwrap_or(-1)
    }

    /// Main episodes that have aired.
    pub fn air_eps_count(&self) -> i64 {
        self.eps
            .as_ref()
            .map(|e| e.iter().filter(|e| e.is_main() && e.is_aired()).count() as i64)
            .unwrap_or(-1)
    }

    /// Main episodes the user has marked.
    pub fn watched_eps_count(&self) -> i64 {
        self.eps
            .as_ref()
            .map(|e| {
                e.iter()
                    .filter(|e| e.is_main() && e.ep_status != EpStatusType::Remove)
                    .count() as i64
            })
            .unwrap_or(-1)
    }

    /// "看到12话 / 更新到13话" and its variants (`pages.progress.summary.*`:
    /// one key per state, joined by the pair template).
    pub fn watched_and_air_desc(&self) -> String {
        let air = if self.eps_count() == -1 {
            bangumi_core::tr!("pages.progress.summary.noEps")
        } else if self.air_eps_count() == 0 {
            bangumi_core::tr!("pages.progress.summary.notAired")
        } else if self.air_eps_count() < self.eps_count() {
            bangumi_core::tr!(
                "pages.progress.summary.airedN",
                count = self.air_eps_count()
            )
        } else {
            bangumi_core::tr!("pages.progress.summary.allN", count = self.air_eps_count())
        };
        let watch = if self.watched_eps_count() == -1 {
            return air;
        } else if self.watched_eps_count() == 0 {
            bangumi_core::tr!("pages.progress.summary.notWatched")
        } else {
            bangumi_core::tr!(
                "pages.progress.summary.watchedN",
                count = self.watched_eps_count()
            )
        };
        bangumi_core::tr!("pages.progress.summary.pair", watch = watch, air = air)
    }

    /// The next unmarked main episode.
    pub fn next_ep(&self) -> Option<&EpisodeForSort> {
        self.eps
            .as_ref()?
            .iter()
            .find(|e| e.is_main() && e.ep_status == EpStatusType::Remove)
    }

    /// "EP.13 标题" (the product's `ep.Nn` format, kept untranslated) — or
    /// the update label for books (the card edits chapter counts).
    pub fn next_ep_desc(&self) -> String {
        if self.kind == SubjectType::Book {
            return bangumi_core::tr!("pages.progress.update");
        }
        match self.next_ep() {
            Some(ep) => {
                let name = ep.display_name();
                format!("EP.{} {}", trim_sort(ep.sort), name)
            }
            None => String::new(),
        }
    }

    pub fn ep_color(&self) -> EpColor {
        if ep_pink(self.eps.as_deref()) {
            EpColor::Pink
        } else {
            EpColor::Gray
        }
    }

    /// Progress uses watched main episodes for video and read chapters for books.
    pub fn progress_ratio(&self) -> f32 {
        if self.kind == SubjectType::Book {
            return book_ratio(self.chap_status, self.chap_count);
        }
        let (value, max) = (self.watched_eps_count().max(0), self.eps_count().max(0));
        if max > 0 {
            (value as f32 / max as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The tooltip shows the same numerator and denominator as the bar, with `??` for
    /// unknown totals.
    pub fn progress_bar_tip(&self) -> String {
        if self.kind == SubjectType::Book {
            let total = self.chap_count_string();
            let watched = self.chap_status.max(0).to_string();
            bangumi_core::tr!(
                "pages.progress.barTipBook",
                watched = watched,
                total = total
            )
        } else {
            let total = self.eps_count();
            let watched = self.watched_eps_count();
            let unknown = "??".to_string();
            let total = if total < 0 {
                unknown.clone()
            } else {
                total.to_string()
            };
            let watched = if watched < 0 {
                unknown
            } else {
                watched.to_string()
            };
            bangumi_core::tr!("pages.progress.barTip", watched = watched, total = total)
        }
    }

    /// Fill the episode list from a cached/fetched subject and re-derive the
    /// air-time display string.
    pub fn process_episodes(
        &mut self,
        subject: Option<&SubjectLarge>,
        air_time_precise: Option<String>,
    ) {
        let Some(subject) = subject else { return };
        // `subject.eps == null` keeps `eps` unknown: the card shows 无章节.
        let Some(subject_eps) = subject.eps.as_ref() else {
            return;
        };
        self.eps = Some(sorted_episodes(subject_eps));
        self.process_air_time(air_time_precise);
    }

    /// Overlay the user's per-episode watch status.
    pub fn process_progress(&mut self, progress: Option<&Progress>) {
        let Some(eps) = self.eps.as_mut() else { return };
        overlay_progress(eps, progress);
    }

    /// The card shows the air time of the latest aired main episode (date
    /// only, or date + time when a precise schedule is known), falling back to
    /// the first unaired episode when nothing has aired yet.
    fn process_air_time(&mut self, precise: Option<String>) {
        let Some(eps) = &self.eps else { return };
        if let Some(last) = eps.iter().rev().find(|e| e.is_main() && e.not_na()) {
            if let Some(precise) = precise {
                self.air_time = precise;
            } else {
                self.air_time = last.airdate.clone();
            }
        } else if let Some(first) = eps.iter().find(|e| e.is_main() && !e.not_na()) {
            self.air_time = first.airdate.clone();
        }
    }
}

/// Whether `YYYY-MM-DD` is a real date (`DateTime.TryParse`).
fn valid_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let (Ok(y), Ok(m), Ok(d)) = (y.parse::<i64>(), m.parse::<i64>(), d.parse::<i64>()) else {
        return false;
    };
    if y <= 0 || !(1..=12).contains(&m) {
        return false;
    }
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    };
    (1..=max).contains(&d)
}

/// Keep fractional episode numbers and omit redundant decimal zeros.
pub fn trim_sort(sort: f64) -> String {
    if sort.fract() == 0.0 {
        format!("{}", sort as i64)
    } else {
        format!("{sort}")
    }
}

/// Sort the progress list.
///
/// `order_by_air_time`: books last, then cards with an available next episode,
/// then started series, then by the last aired episode's date and air time.
/// Otherwise: most recently touched first.
pub fn sort_watch_progress(items: &mut [WatchProgress], order_by_air_time: bool) {
    if order_by_air_time {
        items.sort_by(|a, b| {
            (a.kind == SubjectType::Book)
                .cmp(&(b.kind == SubjectType::Book))
                .then(a.ep_color().cmp(&b.ep_color()))
                .then((a.watched_eps_count() == 0).cmp(&(b.watched_eps_count() == 0)))
                .then_with(|| {
                    let da = a.eps.as_ref().and_then(|eps| {
                        eps.iter()
                            .rev()
                            .find(|e| e.is_main() && e.not_na())
                            .and_then(|e| e.air_date.clone())
                    });
                    let db = b.eps.as_ref().and_then(|eps| {
                        eps.iter()
                            .rev()
                            .find(|e| e.is_main() && e.not_na())
                            .and_then(|e| e.air_date.clone())
                    });
                    da.cmp(&db)
                })
                .then(a.air_time.cmp(&b.air_time))
        });
    } else {
        items.sort_by_key(|item| std::cmp::Reverse(item.last_touch));
    }
}

/// Subject filters in selector order. Music and games are visible only under [`Self::All`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProgressFilter {
    /// Every watching subject, whatever its kind (the default).
    #[default]
    All,
    Book,
    Anime,
    Real,
}

impl ProgressFilter {
    /// Every option in the selector's order.
    pub const ALL: [Self; 4] = [Self::All, Self::Book, Self::Anime, Self::Real];

    /// The subject type this filter narrows to; `None` widens to everything.
    pub fn category(self) -> Option<SubjectType> {
        match self {
            Self::All => None,
            Self::Book => Some(SubjectType::Book),
            Self::Anime => Some(SubjectType::Anime),
            Self::Real => Some(SubjectType::Real),
        }
    }

    /// Whether a card of `kind` is visible under this filter.
    pub fn accepts(self, kind: SubjectType) -> bool {
        self.category().is_none_or(|category| category == kind)
    }
}

/// The progress cards under `filter`, keeping the list's current order.
///
/// A pure selection over the already-loaded list: no request, no state.
/// An empty result is a valid answer (the page draws its existing empty
/// hint); cards of kinds the filter does not name stay under `All` only.
pub fn filter_watch_progress(
    items: &[WatchProgress],
    filter: ProgressFilter,
) -> Vec<WatchProgress> {
    items
        .iter()
        .filter(|item| filter.accepts(item.kind))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(id: i64, kind: SubjectType, watched: i64) -> WatchProgress {
        let mut w = WatchProgress::from_watching(&Watching {
            subject_id: id,
            lasttouch: id,
            subject: SubjectForWatching {
                base: SubjectBase {
                    kind: kind as i64,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        });
        let eps: Vec<EpisodeForSort> = (1..=3)
            .map(|i| EpisodeForSort {
                id: id * 10 + i,
                sort: i as f64,
                kind: EpisodeType::Main,
                status: "Air".into(),
                ep_status: if i <= watched {
                    EpStatusType::Watched
                } else {
                    EpStatusType::Remove
                },
                air_date: Some(format!("2024-01-0{i}")),
                ..Default::default()
            })
            .collect();
        w.eps = Some(eps);
        w
    }

    #[test]
    fn describes_progress() {
        // Structure only, never the copy: the pair template joins the watch
        // and the air half with its separator, each half keyed by its own
        // state, and the count-carrying states render their counts.
        crate::catalog::register();
        let started = wp(1, SubjectType::Anime, 1);
        let fresh = wp(1, SubjectType::Anime, 0);
        let split = |w: &WatchProgress| -> (String, String) {
            let desc = w.watched_and_air_desc();
            let (watch, air) = desc
                .split_once(" / ")
                .expect("the pair template joins the two halves");
            (watch.to_string(), air.to_string())
        };
        let (watch, air) = split(&started);
        let (fresh_watch, fresh_air) = split(&fresh);
        assert_ne!(watch, fresh_watch, "the watch state changed");
        assert_eq!(air, fresh_air, "the air state did not");
        assert!(watch.contains('1'), "the watched count renders");
        assert!(air.contains('3'), "the aired count renders");
    }

    #[test]
    fn next_episode_and_color() {
        let w = wp(1, SubjectType::Anime, 1);
        assert_eq!(w.next_ep().unwrap().sort, 2.0);
        assert_eq!(w.ep_color(), EpColor::Pink);
        // The `ep.Nn` product format is not translated: only the sort and
        // the (empty) title make up the line.
        assert!(w.next_ep_desc().starts_with("EP.2"));
    }

    /// The `EpColor` pink rule of `ep_pink`, in its own right (the book
    /// chapter page derives it from the episode set alone).
    #[test]
    fn ep_pink_follows_the_next_unmarked_main_episode() {
        let mut w = wp(1, SubjectType::Anime, 1);
        assert!(ep_pink(w.eps.as_deref()), "the next unmarked episode aired");
        // Everything marked: nothing waits, gray.
        for ep in w.eps.as_mut().unwrap() {
            ep.ep_status = EpStatusType::Watched;
        }
        assert!(!ep_pink(w.eps.as_deref()));
        // The next unmarked main episode has not aired yet: gray even
        // though a later episode's status string may look aired.
        let mut unaired = wp(1, SubjectType::Anime, 1);
        unaired.eps.as_mut().unwrap()[1].status = "NA".into();
        assert!(!ep_pink(unaired.eps.as_deref()));
        // An unknown episode list stays gray.
        assert!(!ep_pink(None));
    }

    #[test]
    fn count_string_keeps_the_unknown_placeholder() {
        assert_eq!(count_string(Some(139)), "139");
        assert_eq!(count_string(Some(0)), "0");
        assert_eq!(count_string(None), "??");
    }

    #[test]
    fn book_ratio_clamps_like_the_progress_bar() {
        assert!((book_ratio(12, Some(30)) - 0.4).abs() < 1e-6);
        assert_eq!(book_ratio(12, None), 0.0);
        assert_eq!(book_ratio(12, Some(0)), 0.0);
        assert_eq!(book_ratio(40, Some(30)), 1.0);
    }

    #[test]
    fn progress_ratio_uses_main_episodes_or_chapters() {
        let w = wp(1, SubjectType::Anime, 1);
        assert!((w.progress_ratio() - 1. / 3.).abs() < 1e-6);
        // Volume edits do not change the chapter progress bar.
        let mut b = wp(2, SubjectType::Book, 0);
        b.chap_status = 12;
        b.chap_count = Some(30);
        b.vol_status = 7;
        b.vol_count = Some(3);
        assert!((b.progress_ratio() - 0.4).abs() < 1e-6);
        // An unknown total draws an empty bar; a value past the total
        // clamps at full, like ProgressBar.
        b.chap_count = None;
        assert_eq!(b.progress_ratio(), 0.0);
        b.chap_count = Some(10);
        assert_eq!(b.progress_ratio(), 1.0);
    }

    #[test]
    fn progress_bar_tip_reads_watched_over_total() {
        // The readout follows the same counters as the bar.
        crate::catalog::register();
        let w = wp(1, SubjectType::Anime, 1);
        let tip = w.progress_bar_tip();
        let (watched, total) = tip.split_once(" / ").expect("the readout is a pair");
        assert_eq!(watched, "1");
        assert_eq!(total, "3");
        // A book readout names the chapter unit and uses chapters only.
        let mut b = wp(2, SubjectType::Book, 0);
        b.chap_status = 12;
        b.chap_count = Some(24);
        b.vol_status = 7;
        b.vol_count = Some(9);
        let tip = b.progress_bar_tip();
        let (watched, total) = tip.split_once("12 / 24").expect("the chapter pair");
        assert!(!watched.is_empty(), "the readout names its chapter unit");
        assert!(total.is_empty());
        // Unknown counts keep the counters' placeholder.
        b.chap_count = None;
        assert!(b.progress_bar_tip().contains("??"));
        let mut unknown = wp(3, SubjectType::Anime, 1);
        unknown.eps = None;
        assert!(unknown.progress_bar_tip().contains("?? / ??"));
    }

    #[test]
    fn sorts_books_last_and_pink_first() {
        let mut items = vec![
            wp(1, SubjectType::Book, 1),
            wp(2, SubjectType::Anime, 0),
            wp(3, SubjectType::Anime, 1),
        ];
        sort_watch_progress(&mut items, true);
        assert_eq!(items[0].subject_id, 3);
        assert_eq!(items[1].subject_id, 2);
        assert_eq!(items[2].subject_id, 1);
    }

    #[test]
    fn sorts_by_last_touch_when_off() {
        let mut items = vec![wp(1, SubjectType::Book, 1), wp(5, SubjectType::Anime, 0)];
        sort_watch_progress(&mut items, false);
        assert_eq!(items[0].subject_id, 5);
    }

    #[test]
    fn air_time_anchor_is_the_last_non_na_main_episode() {
        let eps = vec![
            Episode {
                id: 1,
                sort: 1.0,
                airdate: "2024-01-04".into(),
                status: "Air".into(),
                ..Default::default()
            },
            Episode {
                id: 2,
                sort: 2.0,
                airdate: "2024-01-11".into(),
                status: "Air".into(),
                ..Default::default()
            },
            Episode {
                id: 3,
                sort: 3.0,
                airdate: "2024-01-18".into(),
                status: "NA".into(),
                ..Default::default()
            },
            // A special after the last main episode never becomes the anchor.
            Episode {
                id: 4,
                sort: 1.0,
                kind: 1,
                airdate: "2024-01-20".into(),
                status: "Air".into(),
                ..Default::default()
            },
        ];
        assert_eq!(air_time_anchor(&eps), Some("2024-01-11"));
        assert_eq!(
            air_time_anchor(&eps[2..]),
            None,
            "a `NA` main episode is not aired"
        );
        assert_eq!(air_time_anchor(&[]), None);
    }

    #[test]
    fn process_air_time_prefers_the_precise_schedule() {
        let mut w = wp(1, SubjectType::Anime, 1);
        for ep in w.eps.as_mut().unwrap() {
            ep.airdate = ep.air_date.clone().unwrap_or_default();
        }
        w.process_air_time(Some("2024-01-25 20:00".into()));
        assert_eq!(w.air_time, "2024-01-25 20:00");
        // Without the inference the latest aired episode's date stays.
        w.process_air_time(None);
        assert_eq!(w.air_time, "2024-01-03");
    }

    fn ids(items: &[WatchProgress]) -> Vec<i64> {
        items.iter().map(|w| w.subject_id).collect()
    }

    fn mixed_kinds() -> Vec<WatchProgress> {
        vec![
            wp(1, SubjectType::Book, 0),
            wp(2, SubjectType::Anime, 1),
            wp(3, SubjectType::Music, 0),
            wp(4, SubjectType::Game, 0),
            wp(5, SubjectType::Real, 1),
        ]
    }

    #[test]
    fn progress_filter_maps_each_choice_to_its_domain_kind() {
        // Books are subject type 1, anime 2, real 6 — 3 is music and must
        // never stand in for 三次元.
        assert_eq!(
            ProgressFilter::ALL.map(ProgressFilter::category),
            [
                None,
                Some(SubjectType::Book),
                Some(SubjectType::Anime),
                Some(SubjectType::Real),
            ]
        );
    }

    #[test]
    fn progress_filter_all_shows_every_kind_in_list_order() {
        assert_eq!(
            ids(&filter_watch_progress(&mixed_kinds(), ProgressFilter::All)),
            vec![1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn progress_filter_each_category_shows_only_its_kind() {
        let items = mixed_kinds();
        assert_eq!(
            ids(&filter_watch_progress(&items, ProgressFilter::Book)),
            vec![1]
        );
        assert_eq!(
            ids(&filter_watch_progress(&items, ProgressFilter::Anime)),
            vec![2]
        );
        assert_eq!(
            ids(&filter_watch_progress(&items, ProgressFilter::Real)),
            vec![5]
        );
    }

    #[test]
    fn progress_filter_other_kinds_show_only_under_all() {
        let others = vec![wp(1, SubjectType::Music, 0), wp(2, SubjectType::Game, 0)];
        for filter in [
            ProgressFilter::Book,
            ProgressFilter::Anime,
            ProgressFilter::Real,
        ] {
            assert!(filter_watch_progress(&others, filter).is_empty());
        }
        assert_eq!(
            ids(&filter_watch_progress(&others, ProgressFilter::All)),
            vec![1, 2]
        );
    }

    #[test]
    fn progress_filter_empty_result_is_empty() {
        let anime = vec![wp(1, SubjectType::Anime, 1)];
        assert!(filter_watch_progress(&anime, ProgressFilter::Real).is_empty());
        assert!(filter_watch_progress(&[], ProgressFilter::All).is_empty());
    }
}
