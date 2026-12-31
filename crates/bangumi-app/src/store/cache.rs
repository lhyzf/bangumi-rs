//! The public and account partitions load and retry independently.

use super::*;
use bangumi_core::cache::{Alias, Cache, CacheChanges};
use bangumi_core::models::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const USER: &str = "cache/user.json";
const PUBLIC: &str = "cache/public.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct UserData {
    update_date: i64,
    watching: Vec<Watching>,
    collections: BTreeMap<String, CollectionE>,
    status: BTreeMap<i64, CollectionStatusE>,
    progress: BTreeMap<i64, Progress>,
    status_at: BTreeMap<i64, i64>,
    progress_at: BTreeMap<i64, i64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct PublicData {
    subjects: BTreeMap<i64, SubjectLarge>,
    calendar: Vec<Calendar>,
    aliases: BTreeMap<i64, Alias>,
    subjects_at: BTreeMap<i64, i64>,
}

pub(crate) struct Snapshot {
    user: Option<UserData>,
    public: Option<PublicData>,
}

impl Snapshot {
    pub(crate) fn take(cache: &mut Cache) -> Option<Self> {
        let changes = cache.take_changes();
        if !changes.public && !changes.user {
            return None;
        }
        Some(Self {
            user: changes.user.then(|| UserData {
                update_date: cache.update_date,
                watching: cache.watching.clone(),
                collections: cache.collections.clone(),
                status: cache.status.clone(),
                progress: cache.progress.clone(),
                status_at: cache.status_at.clone(),
                progress_at: cache.progress_at.clone(),
            }),
            public: changes.public.then(|| PublicData {
                subjects: cache.subjects.clone(),
                calendar: cache.calendar.clone(),
                aliases: cache.aliases.clone(),
                subjects_at: cache.subjects_at.clone(),
            }),
        })
    }

    /// Return only the partitions that need another attempt.
    pub(crate) fn write(self, store: &Store) -> CacheChanges {
        let missing = fs::create_dir_all(store.path("cache")).is_err();
        CacheChanges {
            user: self
                .user
                .is_some_and(|v| missing || store.save_json_compact(USER, &v).is_err()),
            public: self
                .public
                .is_some_and(|v| missing || store.save_json_compact(PUBLIC, &v).is_err()),
        }
    }
}

impl Store {
    pub(crate) fn load_cache(&self) -> Cache {
        let mut cache = Cache::new();
        if let Some(user) = self.load_json::<UserData>(USER) {
            cache.update_date = user.update_date;
            cache.watching = user.watching;
            cache.collections = user.collections;
            cache.status = user.status;
            cache.progress = user.progress;
            cache.status_at = user.status_at;
            cache.progress_at = user.progress_at;
        }
        if let Some(public) = self.load_json::<PublicData>(PUBLIC) {
            cache.subjects = public.subjects;
            // Strip any account marks on disk before exposing shared data.
            cache.update_calendar(public.calendar);
            cache.take_changes();
            cache.aliases = public.aliases;
            cache.subjects_at = public.subjects_at;
        }
        cache
    }

    pub fn cache_file_len(&self) -> u64 {
        [USER, PUBLIC]
            .into_iter()
            .filter_map(|name| fs::metadata(self.path(name)).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    }

    pub fn delete_cache_file(&self) {
        for name in [USER, PUBLIC] {
            let _ = fs::remove_file(self.path(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_only_flush_skips_public_data() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let mut cache = Cache::new();
        let mut subject = SubjectLarge::default();
        subject.base.summary = "x".repeat(256 * 1024);
        cache.subjects.insert(1, subject);
        cache.update_progress(
            Progress {
                subject_id: 1,
                ..Default::default()
            },
            1,
        );
        let snapshot = Snapshot::take(&mut cache).unwrap();
        assert!(snapshot.public.is_none());
        assert_eq!(snapshot.write(&store), CacheChanges::default());
        assert!(!store.path(PUBLIC).exists());
        assert_eq!(store.load_cache().progress, cache.progress);
    }

    #[test]
    #[ignore = "measure snapshot and JSON encoding cost for progress updates"]
    fn compare_progress_encoding() {
        let mut cache = Cache::new();
        let mut subject = SubjectLarge::default();
        subject.base.summary = "x".repeat(4096);
        for id in 1..=256 {
            subject.base.id = id;
            cache.subjects.insert(id, subject.clone());
            cache.progress.insert(
                id,
                Progress {
                    subject_id: id,
                    ..Default::default()
                },
            );
        }
        for include_public in [true, false] {
            let start = std::time::Instant::now();
            let mut bytes = 0;
            for i in 1..=32 {
                cache.set_updated_on(i);
                if include_public {
                    cache.mark_dirty();
                }
                let snapshot = Snapshot::take(&mut cache).unwrap();
                let user = serde_json::to_vec(&snapshot.user.unwrap()).unwrap();
                bytes += std::hint::black_box(user).len();
                if let Some(public) = snapshot.public {
                    bytes += std::hint::black_box(serde_json::to_vec(&public).unwrap()).len();
                }
            }
            println!(
                "include_public={include_public}, bytes={}, elapsed={:?}",
                bytes / 32,
                start.elapsed()
            );
        }
    }

    #[test]
    fn partitions_round_trip_independently_and_strip_calendar_marks() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path().into()).unwrap();
        let mut cache = Cache::new();
        cache.set_updated_on(10);
        cache.update_calendar(vec![Calendar {
            items: vec![SubjectForCalendar {
                status: Some(CollectionStatusType::Do),
                ..Default::default()
            }],
            ..Default::default()
        }]);
        cache.subjects_at.insert(1, 42);
        cache.progress_at.insert(2, 45);
        let snapshot = Snapshot::take(&mut cache).unwrap();
        assert_eq!(snapshot.write(&store), CacheChanges::default());
        assert_eq!(cache.calendar[0].items[0].status, None);
        let private = store.load_json::<serde_json::Value>(USER).unwrap();
        let public = store.load_json::<serde_json::Value>(PUBLIC).unwrap();
        assert!(private.get("calendar").is_none() && public.get("watching").is_none());
        assert_eq!(public["subjects_at"]["1"], 42);
        assert_eq!(private["progress_at"]["2"], 45);
        assert!(private.get("dirty").is_none() && public.get("dirty").is_none());
        let loaded = store.load_cache();
        assert_eq!(loaded, cache);
        assert!(!loaded.is_dirty());
        fs::write(store.path(USER), b"{").unwrap();
        let recovered = store.load_cache();
        assert_eq!(recovered.update_date, 0);
        assert_eq!(recovered.calendar.len(), 1);
    }

    #[test]
    fn only_failed_partitions_are_retried() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let mut cache = Cache::new();
        cache.set_updated_on(99);
        cache.note_subject_fetch(1, 123);
        fs::create_dir_all(store.path(PUBLIC)).unwrap();
        let failed = Snapshot::take(&mut cache).unwrap().write(&store);
        assert!(!failed.user && failed.public);
        assert_eq!(store.load_cache().update_date, 99);
        fs::remove_dir(store.path(PUBLIC)).unwrap();
        cache.retry_changes(failed);
        let retry = Snapshot::take(&mut cache).unwrap();
        assert!(retry.user.is_none());
        assert_eq!(retry.write(&store), CacheChanges::default());
        let mut cache = store.load_cache();
        assert_eq!(cache.update_date, 99);
        assert_eq!(cache.subjects_at[&1], 123);
        cache.clear_user_scoped();
        let snapshot = Snapshot::take(&mut cache).unwrap();
        assert!(snapshot.public.is_none());
        assert_eq!(snapshot.write(&store), CacheChanges::default());
        assert_eq!(store.load_cache().update_date, 0);
    }
}
