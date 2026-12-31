//! Rotate the week to start with today.

use crate::domain;
use bangumi_core::models::{Calendar, CollectionStatusType, SubjectForCalendar, SubjectType};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CalendarOrder {
    #[default]
    Weekday,
    Collection,
    ScoreDesc,
    WatchingDesc,
    RankAsc,
}

pub struct CalendarSection {
    pub heading: Option<String>,
    pub items: Vec<SubjectForCalendar>,
}

impl CalendarOrder {
    pub const GROUPS: [Self; 2] = [Self::Weekday, Self::Collection];
    pub const SORTS: [Self; 3] = [Self::ScoreDesc, Self::WatchingDesc, Self::RankAsc];

    pub fn title(self) -> String {
        domain::label(match self {
            Self::Weekday => "pages.calendar.order.weekday",
            Self::Collection => "pages.calendar.order.collection",
            Self::ScoreDesc => "pages.calendar.order.score",
            Self::RankAsc => "pages.calendar.order.rank",
            Self::WatchingDesc => "pages.calendar.order.watching",
        })
    }

    /// Read marks directly from the week so an edit moves every airing immediately.
    pub fn sections(
        self,
        groups: &[Calendar],
        sorted: &[(usize, usize)],
        marks_loaded: bool,
    ) -> Vec<CalendarSection> {
        if self == Self::Weekday {
            return groups
                .iter()
                .filter(|g| !g.items.is_empty())
                .map(|g| CalendarSection {
                    heading: Some(weekday_name(g.weekday.id)),
                    items: g.items.clone(),
                })
                .collect();
        }
        if self == Self::Collection {
            use CollectionStatusType::*;
            let mut buckets: [Vec<SubjectForCalendar>; 6] = Default::default();
            for item in groups.iter().flat_map(|g| &g.items) {
                let index = match item.status {
                    Some(Do) => 0,
                    Some(Collect) => 1,
                    Some(Wish) => 2,
                    Some(OnHold) => 3,
                    Some(Dropped) => 4,
                    None => 5,
                };
                buckets[index].push(item.clone());
            }
            return buckets
                .into_iter()
                .filter_map(|items| {
                    let heading = match items.first()?.status {
                        Some(status) => {
                            domain::label(domain::collection_status_key(status, SubjectType::Anime))
                        }
                        None if marks_loaded => bangumi_core::tr!("pages.calendar.uncollected"),
                        None => bangumi_core::tr!("pages.calendar.unknownStatus"),
                    };
                    Some(CalendarSection {
                        heading: Some(heading),
                        items,
                    })
                })
                .collect();
        }
        let mut items: Vec<_> = sorted
            .iter()
            .filter_map(|&(g, i)| groups.get(g)?.items.get(i).cloned())
            .collect();
        if self == Self::RankAsc && items.last().is_some_and(|item| item.rank <= 0) {
            let unranked = items.split_off(items.partition_point(|item| item.rank > 0));
            let mut sections = Vec::new();
            if !items.is_empty() {
                sections.push(CalendarSection {
                    heading: Some(bangumi_core::tr!("pages.calendar.ranked")),
                    items,
                });
            }
            sections.push(CalendarSection {
                heading: Some(bangumi_core::tr!("pages.calendar.unranked")),
                items: unranked,
            });
            return sections;
        }
        vec![CalendarSection {
            heading: None,
            items,
        }]
    }

    /// Preserve the week and its marks. Only rebuild this index on a new week or order.
    pub fn indices(self, groups: &[Calendar]) -> Vec<(usize, usize)> {
        if Self::GROUPS.contains(&self) {
            return vec![];
        }
        let mut rows: Vec<_> = groups
            .iter()
            .enumerate()
            .flat_map(|(g, group)| (0..group.items.len()).map(move |i| (g, i)))
            .collect();
        rows.sort_by(|&(g, i), &(h, j)| self.compare(&groups[g].items[i], &groups[h].items[j]));
        rows
    }

    fn compare(self, a: &SubjectForCalendar, b: &SubjectForCalendar) -> Ordering {
        let score = b.rating.score.total_cmp(&a.rating.score);
        let votes = b.rating.total.cmp(&a.rating.total);
        let watching = b.collection.doing.cmp(&a.collection.doing);
        let rank = match (a.rank > 0, b.rank > 0) {
            (true, true) => a.rank.cmp(&b.rank),
            (false, false) => Ordering::Equal,
            (a, b) => b.cmp(&a),
        };
        match self {
            Self::Weekday | Self::Collection => return Ordering::Equal,
            Self::ScoreDesc => score.then(rank).then(votes).then(watching),
            Self::RankAsc => rank.then(score).then(votes).then(watching),
            Self::WatchingDesc => watching.then(rank).then(score).then(votes),
        }
        .then_with(|| title(a).cmp(title(b)))
        .then_with(|| a.base.id.cmp(&b.base.id))
    }
}

fn title(item: &SubjectForCalendar) -> &str {
    if item.base.name_cn.is_empty() {
        &item.base.name
    } else {
        &item.base.name_cn
    }
}

/// Reorder the API's weekday groups (ids 1..=7, Monday first) so the list
/// starts with today and continues into the following days, wrapping after
/// Sunday. `today_weekday` uses the same 1..=7 numbering.
pub fn reorder_by_today(groups: &mut [Calendar], today_weekday: i64) {
    groups.sort_by_key(|g| {
        let id = g.weekday.id;
        ((id - today_weekday).rem_euclid(7), id)
    });
}

/// Weekday display name from the 1..=7 id (Monday = 1; `domain.weekday.*`).
pub fn weekday_name(id: i64) -> String {
    domain::label(domain::weekday_key(id))
}

/// Today's weekday id (1 = Monday) from a day count since the Unix epoch.
pub fn weekday_from_days(days: i64) -> i64 {
    // 1970-01-01 was a Thursday (4).
    (days + 3).rem_euclid(7) + 1
}

/// Restore collection marks when revisiting the cached schedule. The public
/// schedule contains no user data. A missing lookup preserves any local edit.
pub fn fill_status<F>(groups: &mut [Calendar], mut status_of: F)
where
    F: FnMut(i64) -> Option<CollectionStatusType>,
{
    for group in groups {
        for item in &mut group.items {
            if let Some(status) = status_of(item.base.id) {
                item.status = Some(status);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: i64) -> Calendar {
        Calendar {
            weekday: bangumi_core::models::Weekday {
                id,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn whole_week_orders_use_fixed_ties_and_keep_missing_ranks_last() {
        use CalendarOrder::*;
        let row = |id, score, rank, votes, watching, name: &str| {
            let mut c = card(id);
            c.rating.score = score;
            c.rating.total = votes;
            c.rank = rank;
            c.collection.doing = watching;
            c.base.name = name.into();
            c
        };
        let mut monday = group(1);
        monday.items = vec![
            row(1, 8., 9, 5, 11, "B"),
            row(2, 8., 1, 4, 11, "X"),
            row(3, 9., 0, 4, 12, "Y"),
            row(4, 8., 0, 7, 11, "Z"),
        ];
        let mut friday = group(5);
        friday.items = vec![
            row(5, 8., 9, 6, 10, "Z"),
            row(6, 8., 9, 5, 11, "A"),
            row(7, 7., 9, 9, 11, "C"),
            row(8, 8., 9, 5, 12, "D"),
        ];
        let days = [monday, friday];
        let ids = |order: CalendarOrder| {
            order
                .indices(&days)
                .into_iter()
                .map(|(g, i)| days[g].items[i].base.id)
                .collect::<Vec<_>>()
        };
        assert!(ids(Weekday).is_empty());
        assert_eq!(ids(ScoreDesc), [3, 2, 5, 8, 6, 1, 4, 7]);
        assert_eq!(ids(RankAsc), [2, 5, 8, 6, 1, 7, 3, 4]);
        assert_eq!(ids(WatchingDesc), [8, 3, 2, 6, 1, 7, 4, 5]);
        let sections = RankAsc.sections(&days, &RankAsc.indices(&days), true);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].items.len(), 6);
        assert_eq!(
            sections[1]
                .items
                .iter()
                .map(|item| item.base.id)
                .collect::<Vec<_>>(),
            [3, 4]
        );
    }

    #[test]
    fn status_groups_preserve_day_order_and_react_to_edits() {
        use CollectionStatusType::*;
        let mut days = [group(5), group(6)];
        days[0].items = vec![card(1), card(2), card(3)];
        days[1].items = vec![card(3), card(4), card(5), card(6)];
        fill_status(&mut days, |id| match id {
            2 => Some(Do),
            3 => Some(Wish),
            4 => Some(Dropped),
            5 => Some(OnHold),
            6 => Some(Collect),
            _ => None,
        });
        let grouped = |days: &[Calendar]| {
            CalendarOrder::Collection
                .sections(days, &[], true)
                .into_iter()
                .map(|s| s.items.into_iter().map(|i| i.base.id).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            grouped(&days),
            [vec![2], vec![6], vec![3, 3], vec![5], vec![4], vec![1]]
        );
        days[0].items[0].status = Some(Do);
        assert_eq!(
            grouped(&days),
            [vec![1, 2], vec![6], vec![3, 3], vec![5], vec![4]]
        );
    }

    #[test]
    fn rotates_week_to_start_at_today() {
        let mut groups = vec![
            group(1),
            group(2),
            group(3),
            group(4),
            group(5),
            group(6),
            group(7),
        ];
        reorder_by_today(&mut groups, 3);
        let ids: Vec<i64> = groups.iter().map(|g| g.weekday.id).collect();
        assert_eq!(ids, vec![3, 4, 5, 6, 7, 1, 2]);
    }

    #[test]
    fn computes_weekday() {
        // 2024-01-01 was a Monday; day number 19723.
        assert_eq!(weekday_from_days(19723), 1);
    }

    fn card(id: i64) -> bangumi_core::models::SubjectForCalendar {
        bangumi_core::models::SubjectForCalendar {
            base: bangumi_core::models::SubjectBase {
                id,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn week(items: Vec<bangumi_core::models::SubjectForCalendar>) -> Vec<Calendar> {
        vec![Calendar {
            weekday: bangumi_core::models::Weekday {
                id: 1,
                ..Default::default()
            },
            items,
        }]
    }

    #[test]
    fn fills_the_marks_from_the_lookup() {
        let mut groups = week(vec![card(1), card(2)]);
        fill_status(&mut groups, |id| {
            (id == 1).then_some(CollectionStatusType::Do)
        });
        assert_eq!(groups[0].items[0].status, Some(CollectionStatusType::Do));
        assert_eq!(groups[0].items[1].status, None);
    }

    #[test]
    fn a_missing_entry_keeps_the_mark_the_card_carries() {
        // A mark set in place (a fresh collection change) survives a refill
        // the status cache knows nothing about yet.
        let mut groups = week(vec![card(1)]);
        groups[0].items[0].status = Some(CollectionStatusType::Wish);
        fill_status(&mut groups, |_| None);
        assert_eq!(groups[0].items[0].status, Some(CollectionStatusType::Wish));
    }

    #[test]
    fn a_newer_entry_replaces_the_mark_the_card_carries() {
        let mut groups = week(vec![card(1)]);
        groups[0].items[0].status = Some(CollectionStatusType::Wish);
        fill_status(&mut groups, |_| Some(CollectionStatusType::Collect));
        assert_eq!(
            groups[0].items[0].status,
            Some(CollectionStatusType::Collect)
        );
    }
}
