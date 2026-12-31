//! Apply confirmed writes to a local session without issuing a second write.

use super::*;
use crate::protocol::{AccountChange, Change};
use bangumi_view_logic::collection::{insert_entry, move_to_status};

impl BgmService {
    pub fn accept_change(&self, event: AccountChange) -> bool {
        let token = self.session().lock().unwrap();
        if token.as_ref().map(|t| t.user_id) != Some(event.user_id) {
            return false;
        }
        let now = now_seconds();
        let mut cache = self.cache.lock().unwrap();
        let id = event.subject_id;
        let key = cache.resolve_subject_id(id, now);
        match event.change {
            Change::Episode { id: ep, status } => {
                cache.update_subject_ep_progress(id, ep, status, now);
            }
            Change::Collection {
                status,
                rating,
                chapters,
                volumes,
                ..
            } => {
                let entry = CollectionStatusE {
                    status: CollectionStatus {
                        id: status as i64,
                        api_type: status.api_value().into(),
                        ..Default::default()
                    },
                    rating,
                    ep_status: chapters,
                    vol_status: volumes,
                    ..Default::default()
                };
                cache.update_status(id, Some(entry), now);
                // The editor must fetch the private fields omitted by the IPC message.
                cache.status_at.remove(&key);
                Self::regroup_collection(&mut cache, id, status, now);
            }
        }
        true
    }

    pub(super) fn regroup_collection(
        cache: &mut Cache,
        id: i64,
        status: CollectionStatusType,
        now: i64,
    ) {
        let key = cache.resolve_subject_id(id, now);
        let Some(subject) = cache.subjects.get(&key) else {
            for list in cache.collections.values_mut() {
                move_to_status(&mut list.groups, id, status);
            }
            return;
        };
        let Some(list) = cache
            .collections
            .get_mut(subject.base.subject_type().api_value())
        else {
            return;
        };
        if list
            .groups
            .iter()
            .any(|g| g.items.iter().any(|i| i.subject_id == id))
        {
            move_to_status(&mut list.groups, id, status);
        } else {
            insert_entry(
                &mut list.groups,
                SubjectBaseE {
                    subject_id: id,
                    subject: subject.base.clone(),
                },
                status,
            );
        }
    }

    /// Restore membership after a racing list read or a previously missing detail.
    pub fn reconcile_collection(&self, id: i64) {
        let now = now_seconds();
        let mut cache = self.cache.lock().unwrap();
        if let Some(entry) = cache.cached_status(id, now)
            && let Some(status) = entry.status.status_type()
        {
            cache.update_status(id, Some(entry), now);
            Self::regroup_collection(&mut cache, id, status, now);
        }
    }

    /// Fill only the missing data for one changed subject, off the UI thread.
    pub fn changed_card(&self, id: i64) -> Option<WatchProgress> {
        if !self.is_login() {
            return None;
        }
        if self.cached_subject(id).subject.is_none() {
            self.subject(id).ok()?;
        }
        self.reconcile_collection(id);
        let row = self
            .cache
            .lock()
            .unwrap()
            .watching
            .iter()
            .find(|w| w.subject_id == id)?
            .clone();
        if row.subject.base.subject_type() != SubjectType::Book {
            let _ = self.progress(id);
        }
        crate::assemble::assemble_cached(self, &[row], false).pop()
    }
}
