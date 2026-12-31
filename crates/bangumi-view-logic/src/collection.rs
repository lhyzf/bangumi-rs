//! Group collections by status within a subject category. Keep the server's group and page
//! order. A status change places the subject first in the target group and appends a newly
//! created group at the end.

use bangumi_core::models::{
    CollectionGroup, CollectionStatus, CollectionStatusType, SubjectBaseE, SubjectType,
};

use crate::domain;

/// The caption uses the server's total, which can exceed the size of the visible page.
pub fn group_title(group: &CollectionGroup) -> String {
    let status = group
        .status
        .status_type()
        .map(|s| domain::label(domain::collection_status_key(s, SubjectType::Anime)))
        .unwrap_or_else(|| group.status.name.clone());
    bangumi_core::tr!(
        "pages.collection.groupTitle",
        status = status,
        count = group.count
    )
}

/// The stable element-id key of a status group: the server's status id —
/// the group's identity rather than its position in the list (the list
/// order shifts when a status change adds or removes a group). A group
/// without an id falls back to its api type, then its display name; two
/// groups with the same key are told apart by `widgets::unique_id` at the
/// call site.
pub fn group_key(group: &CollectionGroup) -> String {
    if group.status.id != 0 {
        group.status.id.to_string()
    } else if !group.status.api_type.is_empty() {
        format!("api-{}", group.status.api_type)
    } else {
        format!("name-{}", group.status.name)
    }
}

/// Preserve response order and omit groups with neither entries nor a count.
pub fn display_groups(groups: &mut Vec<CollectionGroup>) -> Vec<CollectionGroup> {
    groups.retain(|g| !g.items.is_empty() || g.count > 0);
    groups.clone()
}

/// Move a visible subject after a successful status change. If multiple groups contain it,
/// move only the first occurrence with a different status. Adjust the server totals locally
/// and drop the source group if its visible page becomes empty. Return whether anything
/// moved.
pub fn move_to_status(
    groups: &mut Vec<CollectionGroup>,
    subject_id: i64,
    new_status: CollectionStatusType,
) -> bool {
    // `cols` + the `All(...)` early return: the groups holding the subject,
    // and the no-op when there is nothing to move away from.
    let holders: Vec<usize> = groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.items.iter().any(|i| i.subject_id == subject_id))
        .map(|(i, _)| i)
        .collect();
    if holders.is_empty()
        || holders
            .iter()
            .all(|&i| groups[i].status.status_type() == Some(new_status))
    {
        return false;
    }
    let Some(old) = holders
        .iter()
        .copied()
        .find(|&i| groups[i].status.status_type() != Some(new_status))
    else {
        return false;
    };
    let Some(pos) = groups[old]
        .items
        .iter()
        .position(|i| i.subject_id == subject_id)
    else {
        return false;
    };
    let entry = groups[old].items.remove(pos);
    groups[old].count = (groups[old].count - 1).max(0);
    if groups[old].items.is_empty() {
        groups.remove(old);
    }
    insert_entry(groups, entry, new_status);
    true
}

pub fn insert_entry(
    groups: &mut Vec<CollectionGroup>,
    entry: SubjectBaseE,
    new_status: CollectionStatusType,
) {
    if let Some(target) = groups
        .iter_mut()
        .find(|g| g.status.status_type() == Some(new_status))
    {
        target.items.insert(0, entry);
        target
            .items
            .truncate(bangumi_core::api::COLLECTION_MAX_RESULTS);
        target.count += 1;
    } else {
        groups.push(CollectionGroup {
            status: CollectionStatus {
                id: new_status as i64,
                api_type: new_status.api_value().to_string(),
                name: domain::label(domain::collection_status_key(
                    new_status,
                    SubjectType::Anime,
                )),
            },
            count: 1,
            items: vec![entry],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_core::models::SubjectBase;

    fn group(status: CollectionStatusType, ids: &[i64]) -> CollectionGroup {
        CollectionGroup {
            status: CollectionStatus {
                id: status as i64,
                api_type: status.api_value().into(),
                name: domain::label(domain::collection_status_key(status, SubjectType::Anime)),
            },
            count: ids.len() as i64,
            items: ids
                .iter()
                .map(|id| SubjectBaseE {
                    subject_id: *id,
                    subject: SubjectBase {
                        id: *id,
                        ..Default::default()
                    },
                })
                .collect(),
        }
    }

    /// The element-id key of a group is its identity, not its list
    /// position: reordering the response (or a group earlier in the list
    /// disappearing) leaves every remaining group's key alone, and each
    /// status has its own.
    #[test]
    fn group_key_follows_the_status_not_the_position() {
        let do_group = group(CollectionStatusType::Do, &[1]);
        let wish_group = group(CollectionStatusType::Wish, &[2]);
        let do_key = group_key(&do_group);
        let wish_key = group_key(&wish_group);
        assert_ne!(do_key, wish_key);
        assert_eq!(do_key, "3");
        assert_eq!(wish_key, "1");
        let mut reordered = vec![wish_group.clone(), do_group.clone()];
        assert_eq!(group_key(&reordered[0]), wish_key);
        assert_eq!(group_key(&reordered[1]), do_key);
        // A group with no server id falls back to its api type (then name).
        let mut anonymous = group(CollectionStatusType::Wish, &[]);
        anonymous.status.id = 0;
        assert_eq!(group_key(&anonymous), "api-wish");
        anonymous.status.api_type.clear();
        anonymous.status.name = "custom".into();
        assert_eq!(group_key(&anonymous), "name-custom");
        // The same id twice still keys the same value; `unique_id` is what
        // tells the two mounts apart within a frame.
        let duplicate = group(CollectionStatusType::Do, &[3]);
        reordered.push(duplicate);
        assert_eq!(group_key(&reordered[2]), do_key);
    }

    #[test]
    fn moves_between_groups() {
        let mut groups = vec![group(CollectionStatusType::Do, &[1, 2])];
        assert!(move_to_status(
            &mut groups,
            2,
            CollectionStatusType::Collect
        ));
        assert_eq!(groups.len(), 2);
        let collect = groups
            .iter()
            .find(|g| g.status.status_type() == Some(CollectionStatusType::Collect))
            .unwrap();
        assert_eq!(collect.items[0].subject_id, 2);
    }

    /// A move preserves group order and places the subject first in its target group.
    #[test]
    fn the_entry_lands_at_the_head_and_the_group_order_stays() {
        let mut groups = vec![
            group(CollectionStatusType::Wish, &[7]),
            group(CollectionStatusType::Do, &[1, 2]),
            group(CollectionStatusType::Collect, &[3]),
        ];
        assert!(move_to_status(
            &mut groups,
            2,
            CollectionStatusType::Collect
        ));
        let order: Vec<_> = groups.iter().map(|g| g.status.status_type()).collect();
        assert_eq!(
            order,
            [
                Some(CollectionStatusType::Wish),
                Some(CollectionStatusType::Do),
                Some(CollectionStatusType::Collect)
            ]
        );
        let ids = |g: &CollectionGroup| g.items.iter().map(|i| i.subject_id).collect::<Vec<_>>();
        assert_eq!(ids(&groups[1]), vec![1], "the old group keeps the rest");
        assert_eq!(ids(&groups[2]), vec![2, 3], "the entry joins at the head");
    }

    /// Update the total by one even when the visible page is capped at 25 entries.
    #[test]
    fn counts_step_one_around_a_move() {
        let mut groups = vec![
            group(CollectionStatusType::Do, &[1, 2]),
            group(CollectionStatusType::Collect, &[3]),
        ];
        groups[0].count = 24; // 2 shown of 24 collected
        groups[1].count = 137;
        assert!(move_to_status(
            &mut groups,
            1,
            CollectionStatusType::Collect
        ));
        assert_eq!(groups[0].count, 23);
        assert_eq!(groups[1].count, 138);
    }

    /// Drop a group when the visible page empties even if its total remains positive.
    #[test]
    fn an_emptied_old_group_leaves_the_screen() {
        let mut groups = vec![group(CollectionStatusType::Do, &[1, 2])];
        groups[0].count = 24;
        assert!(move_to_status(&mut groups, 1, CollectionStatusType::Wish));
        assert!(move_to_status(&mut groups, 2, CollectionStatusType::Wish));
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].status.status_type(),
            Some(CollectionStatusType::Wish)
        );
        assert_eq!(groups[0].items.len(), 2);
    }

    /// Duplicates from the server are resolved one occurrence at a time.
    #[test]
    fn a_glitch_duplicate_moves_out_of_one_group_only() {
        let mut groups = vec![
            group(CollectionStatusType::Do, &[1]),
            group(CollectionStatusType::Wish, &[1]),
        ];
        assert!(move_to_status(
            &mut groups,
            1,
            CollectionStatusType::Collect
        ));
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[0].status.status_type(),
            Some(CollectionStatusType::Wish)
        );
        assert_eq!(
            groups[0].items.len(),
            1,
            "the other holder keeps the glitch"
        );
        assert_eq!(
            groups[1].status.status_type(),
            Some(CollectionStatusType::Collect)
        );
        assert_eq!(groups[1].items[0].subject_id, 1);
    }

    /// A subject outside the visible pages leaves the groups unchanged.
    #[test]
    fn an_absent_subject_changes_nothing() {
        let mut groups = vec![group(CollectionStatusType::Do, &[1])];
        assert!(!move_to_status(
            &mut groups,
            42,
            CollectionStatusType::Collect
        ));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].items.len(), 1);
        assert_eq!(groups[0].count, 1);
    }

    #[test]
    fn no_op_when_already_there() {
        let mut groups = vec![group(CollectionStatusType::Do, &[1])];
        assert!(!move_to_status(&mut groups, 1, CollectionStatusType::Do));
    }

    #[test]
    fn creates_missing_group() {
        let mut groups = vec![group(CollectionStatusType::Wish, &[7])];
        assert!(move_to_status(
            &mut groups,
            7,
            CollectionStatusType::Dropped
        ));
        assert!(
            groups
                .iter()
                .any(|g| g.status.status_type() == Some(CollectionStatusType::Dropped))
        );
    }

    /// The caption reflects the total across pages.
    #[test]
    fn group_title_shows_the_server_count() {
        crate::catalog::register();
        let mut g = group(CollectionStatusType::Do, &[1, 2]);
        g.count = 30; // 2 shown of 30 collected
        let title = group_title(&g);
        assert!(
            title.ends_with("（30）") || title.ends_with(" (30)"),
            "{title}"
        );
    }

    /// Preserve server order while skipping empty groups.
    #[test]
    fn display_groups_keeps_the_server_order() {
        let mut groups = vec![
            group(CollectionStatusType::Do, &[1]),
            group(CollectionStatusType::Collect, &[2]),
            CollectionGroup::default(), // an empty shell
        ];
        let shown = display_groups(&mut groups);
        assert_eq!(shown.len(), 2);
        assert_eq!(
            shown[0].status.status_type(),
            Some(CollectionStatusType::Do)
        );
        assert_eq!(
            shown[1].status.status_type(),
            Some(CollectionStatusType::Collect)
        );
    }

    /// Append a newly populated target group without reordering the others.
    #[test]
    fn a_created_group_appends_at_the_end() {
        let mut groups = vec![
            group(CollectionStatusType::Do, &[1, 9]),
            group(CollectionStatusType::Wish, &[2]),
        ];
        assert!(move_to_status(
            &mut groups,
            1,
            CollectionStatusType::Dropped
        ));
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups[0].status.status_type(),
            Some(CollectionStatusType::Do)
        );
        assert_eq!(
            groups[2].status.status_type(),
            Some(CollectionStatusType::Dropped)
        );
    }
}
