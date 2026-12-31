//! In-memory cache for subjects, collection status and watch progress. Updates keep related
//! records consistent. Callers supply timestamps and handle persistence.

use crate::models::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One request id → canonical subject id observation (合并条目重定向).
///
/// `GET /subject/{id}` 301-redirects a merged id to its canonical
/// (`Location: /subject/{canonical}`, verified against the live API), and
/// the transport follows, so the parsed record carries the canonical id
/// while callers asked with the merged one. The alias keeps cache-first
/// lookups keyed by either id landing on the same record.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Alias {
    /// The canonical subject id the API serves for the requested id.
    pub canonical: i64,
    /// js timestamp (Unix seconds) of the last observed redirect.
    pub at: i64,
}

/// How long one redirect observation keeps resolving without a fresh one.
/// Merges are effectively permanent (an un-merge is a rare correction), so
/// this is a bound on serving the wrong canonical after such a correction,
/// not a cache TTL: every detail visit re-observes the redirect and refreshes
/// it. An expired alias simply stops resolving (the raw id is looked up
/// again) and is pruned on the next write.
pub const ALIAS_TTL_SECS: i64 = 30 * 86_400;

/// How long one completed detail-page request keeps answering a repeat open
/// of the same subject without a fresh request (短时间重复打开条目详情页
/// 跳过请求). The stamps live beside the records they gate — the `subjects`
/// / `status` / `progress` namespaces — with `now` always
/// passed in like every other timestamped read here. A manual refresh
/// expires the stamps ([`Cache::expire_fetches`]) and fetches fresh.
pub const FETCH_TTL_SECS: i64 = 60;

/// The hop cap of [`Cache::resolve_subject_id`]: aliases are recorded one
/// step at a time and chains are short (an id merged twice); the cap — with
/// the visited check — turns a corrupt cycle into a plain id instead of a
/// loop.
const ALIAS_HOPS: usize = 8;

/// Whether a cached collection payload really is the list of `kind`: the
/// API's `CollectionE.type` names the subject category of the list, so a
/// payload whose `type` is a *different* category (the fingerprint of a
/// mis-routed response) must never be stored or served under `kind`'s key.
/// A payload without a usable `type` (the parse-failure default) is taken at
/// face value — it carries no foreign list to leak.
fn belongs_to_kind(data: &CollectionE, kind: SubjectType) -> bool {
    match SubjectType::from_value(data.kind) {
        Some(k) => k == kind,
        None => true,
    }
}

/// Logout clears only user-scoped records. The store persists these two
/// families separately so a progress update need not rewrite subject details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheNamespace {
    /// Refresh bookkeeping of the user's watching/progress data
    /// (`update_date`).
    UpdateDate,
    /// The user's watching list (`watching`, 用户收视列表).
    Watching,
    /// The user's collection lists per category (`collections`, 收藏).
    Collections,
    /// The user's collection status per subject (`status`, 条目收藏信息 —
    /// the `status_batch` marks).
    Status,
    /// The user's episode progress per subject (`progress`, 条目收视进度).
    Progress,
    /// Subject detail records (`subjects`, 条目详情/章节) — public.
    Subjects,
    /// The weekly schedule mirror (`calendar`, 时间表周表) — public.
    Calendar,
    /// Subject id redirect observations (`aliases`, 合并条目重定向) —
    /// public id routing, not account data.
    Aliases,
}

impl CacheNamespace {
    /// Every namespace.
    pub const ALL: [Self; 8] = [
        Self::UpdateDate,
        Self::Watching,
        Self::Collections,
        Self::Status,
        Self::Progress,
        Self::Subjects,
        Self::Calendar,
        Self::Aliases,
    ];

    /// Whether the namespace holds the signed-in user's own records — the
    /// ones 登出清理 removes. The public namespaces (subject details, the
    /// schedule, the id aliases) survive an account change.
    pub fn user_scoped(self) -> bool {
        matches!(
            self,
            Self::UpdateDate | Self::Watching | Self::Collections | Self::Status | Self::Progress
        )
    }
}

/// In-memory cache. The application layer persists each partition separately.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cache {
    /// js timestamp (Unix seconds) of the last successful full refresh.
    pub update_date: i64,
    pub watching: Vec<Watching>,
    /// key: `SubjectType::api_value()`
    pub collections: BTreeMap<String, CollectionE>,
    /// key: subject id
    pub subjects: BTreeMap<i64, SubjectLarge>,
    /// key: subject id — the user's own collection entry
    pub status: BTreeMap<i64, CollectionStatusE>,
    /// key: subject id — the user's episode progress
    pub progress: BTreeMap<i64, Progress>,
    pub calendar: Vec<Calendar>,
    /// key: a requested (merged) subject id → its canonical id. Cache keys
    /// are canonical ids; this map is the request id's route to them.
    pub aliases: BTreeMap<i64, Alias>,
    /// js timestamps of the last completed request per canonical subject
    /// key — the repeat-open TTL gate ([`FETCH_TTL_SECS`]). One map per
    /// record family, riding its namespace: the subject stamp goes with
    /// `subjects`, the status stamp with `status`, the progress stamp with
    /// `progress` (cleared together, kept together at logout).
    pub subjects_at: BTreeMap<i64, i64>,
    pub status_at: BTreeMap<i64, i64>,
    pub progress_at: BTreeMap<i64, i64>,
    dirty: CacheChanges,
}

/// Disk partitions changed since the last successful write.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheChanges {
    pub user: bool,
    pub public: bool,
}

impl Cache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the cache holds changes no write has taken yet.
    pub fn is_dirty(&self) -> bool {
        self.dirty.user || self.dirty.public
    }

    /// Snapshot the dirty partitions and start tracking subsequent changes.
    pub fn take_changes(&mut self) -> CacheChanges {
        std::mem::take(&mut self.dirty)
    }

    /// Retry failed partitions without losing changes made during the write.
    pub fn retry_changes(&mut self, changes: CacheChanges) {
        self.dirty.user |= changes.user;
        self.dirty.public |= changes.public;
    }

    /// Mark a change spanning both partitions.
    pub fn mark_dirty(&mut self) {
        self.dirty = CacheChanges {
            user: true,
            public: true,
        };
    }

    /// Compare the last successful refresh with the start of the caller's local day.
    pub fn is_updated_on(&self, day_start: i64) -> bool {
        self.update_date == day_start
    }

    /// Record the local day (`day_start`, in Unix seconds) of a successful
    /// progress refresh.
    pub fn set_updated_on(&mut self, day_start: i64) {
        self.update_date = day_start;
        self.dirty.user = true;
    }

    // -- whole-list updates -------------------------------------------------

    pub fn update_watching(&mut self, list: Vec<Watching>) {
        self.watching = list;
        self.dirty.user = true;
    }

    /// Store one type's collection list. Returns `false` — storing nothing —
    /// when the payload names a different category.
    pub fn update_collections(&mut self, kind: SubjectType, data: CollectionE) -> bool {
        // A payload that names another category never enters the cache: a
        // poisoned slot would then repaint that other category's list under
        // this key on every cache-first read (the cache-first
        // read still showed the previous category). The key alone is not evidence — the payload's
        // own `type` field must agree with it.
        if !belongs_to_kind(&data, kind) {
            return false;
        }
        self.collections.insert(kind.api_value().to_string(), data);
        self.dirty.user = true;
        true
    }

    pub fn update_subject(&mut self, subject: SubjectLarge) {
        self.subjects.insert(subject.base.id, subject);
        self.dirty.public = true;
    }

    /// Replace only the episodes for the resolved subject. The episode endpoint can return
    /// an empty stub for a merged ID. Reject mismatched payloads to preserve the canonical
    /// record.
    pub fn update_subject_ep(&mut self, subject_id: i64, mut subject: SubjectLarge, now: i64) {
        let key = self.resolve_subject_id(subject_id, now);
        if subject.base.id != key {
            return;
        }
        self.dirty.public = true;
        if let Some(eps) = &mut subject.eps {
            eps.sort_by(|a, b| {
                a.kind.cmp(&b.kind).then(
                    a.sort
                        .partial_cmp(&b.sort)
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
            });
        }
        if let Some(existing) = self.subjects.get_mut(&key) {
            existing.eps = subject.eps;
        } else {
            // First sight of this subject: keep the whole record so the
            // progress cards can build their episode lists.
            self.subjects.insert(key, subject);
        }
    }

    pub fn update_calendar(&mut self, mut list: Vec<Calendar>) {
        // A calendar hydrated by a view can carry the account's marks.
        for item in list.iter_mut().flat_map(|day| &mut day.items) {
            item.status = None;
        }
        self.calendar = list;
        self.dirty.public = true;
    }

    pub fn update_progress(&mut self, progress: Progress, now: i64) {
        let key = self.resolve_subject_id(progress.subject_id, now);
        self.progress.insert(key, progress);
        self.dirty.user = true;
    }

    /// Batch statuses keyed by subject id.
    pub fn update_status_map(&mut self, map: BTreeMap<i64, CollectionStatus>, now: i64) {
        let nonempty = !map.is_empty();
        for (id, status) in map {
            let id = self.resolve_subject_id(id, now);
            if let Some(existing) = self.status.get_mut(&id) {
                existing.status = status;
            } else {
                self.status.insert(
                    id,
                    CollectionStatusE {
                        status,
                        ..CollectionStatusE::default()
                    },
                );
            }
        }
        if nonempty {
            self.dirty.user = true;
        }
    }

    // -- subject id aliases (合并条目重定向) ------------------------------

    /// Follow `subject_id` through the recorded aliases to the canonical id
    /// a cache key lives under. A chain resolves to its end; an expired or
    /// self-referential alias stops resolving, so the raw id is looked up;
    /// a corrupt cycle stops where it closes instead of looping.
    pub fn resolve_subject_id(&self, subject_id: i64, now: i64) -> i64 {
        let mut current = subject_id;
        let mut seen = vec![subject_id];
        while seen.len() <= ALIAS_HOPS {
            let Some(alias) = self.aliases.get(&current) else {
                break;
            };
            if alias.canonical == current || now.saturating_sub(alias.at) > ALIAS_TTL_SECS {
                break;
            }
            if seen.contains(&alias.canonical) {
                break;
            }
            seen.push(alias.canonical);
            current = alias.canonical;
        }
        current
    }

    /// Record one redirect observation: `requested` is served as `canonical`
    /// (the response to a merged id carries the canonical id — service layer
    /// compares them). `canonical == requested` drops a stale alias instead
    /// (the server un-merged the pair and serves the id as itself again).
    ///
    /// Recording also heals what the alias would otherwise strand:
    /// - a pre-merge stub record at the alias key (its own id equal to the
    ///   merged id, verified shape: empty summary/eps on the live API) is
    ///   dead data under the canonical identity — dropped, so it can never
    ///   be served after the alias expires;
    /// - user records (status/progress) keyed by the merged id move to the
    ///   canonical key (an entry already there wins — it was fetched under
    ///   the canonical identity).
    pub fn note_alias(&mut self, requested: i64, canonical: i64, now: i64) {
        if requested == canonical {
            if self.aliases.remove(&requested).is_some() {
                self.dirty.public = true;
            }
            return;
        }
        self.mark_dirty();
        self.aliases.insert(requested, Alias { canonical, at: now });
        // Prune observations no longer trusted, so the map stays bounded by
        // the ids actually in use.
        self.aliases
            .retain(|_, alias| now.saturating_sub(alias.at) <= ALIAS_TTL_SECS);
        if let Some(stub) = self.subjects.get(&requested)
            && stub.base.id == requested
        {
            self.subjects.remove(&requested);
        }
        rekey_alias(&mut self.status, requested, canonical);
        rekey_alias(&mut self.progress, requested, canonical);
        rekey_alias(&mut self.subjects_at, requested, canonical);
        rekey_alias(&mut self.status_at, requested, canonical);
        rekey_alias(&mut self.progress_at, requested, canonical);
    }

    // -- consistency-carrying updates --------------------------------------

    /// Update the collection entry and keep the watching list in sync. Only eligible cached
    /// subjects with a Do status belong on that list. Books also carry chapter progress.
    pub fn update_status(&mut self, subject_id: i64, status: Option<CollectionStatusE>, now: i64) {
        let key = self.resolve_subject_id(subject_id, now);
        match status {
            Some(entry) => {
                let st = entry.status.status_type();
                if st != Some(CollectionStatusType::Do) {
                    self.watching.retain(|w| w.subject_id != subject_id);
                }
                if st == Some(CollectionStatusType::Do) {
                    let kind = self.subjects.get(&key).map(|s| s.base.subject_type());
                    let in_watching = self.watching.iter().any(|w| w.subject_id == subject_id);
                    if !in_watching
                        && matches!(
                            kind,
                            Some(SubjectType::Anime)
                                | Some(SubjectType::Real)
                                | Some(SubjectType::Book)
                        )
                    {
                        if let Some(subject) = self.subjects.get(&key) {
                            self.watching.push(Watching {
                                name: subject.base.display_name(),
                                subject_id,
                                ep_status: entry.ep_status,
                                vol_status: entry.vol_status,
                                lasttouch: now,
                                subject: SubjectForWatching {
                                    base: subject.base.clone(),
                                    eps_count: subject.eps_count,
                                    vols_count: subject.vols_count,
                                    collection: subject.collection.clone(),
                                },
                            });
                        }
                    } else if kind == Some(SubjectType::Book) {
                        // Synchronize chapter counts for books already on the watching
                        // list.
                        self.update_book_progress(
                            subject_id,
                            entry.ep_status,
                            entry.vol_status,
                            now,
                        );
                    }
                }
                self.status.insert(key, entry);
            }
            None => {
                self.status.remove(&key);
                self.watching.retain(|w| w.subject_id != subject_id);
            }
        }
        self.dirty.user = true;
    }

    /// Record a status change and touch the watching entry. Removing a status never creates
    /// a progress record.
    pub fn update_ep_progress(&mut self, ep_id: i64, ep_status: EpStatusType, now: i64) {
        // Find which subject owns the episode.
        let owner = self.subjects.iter().find_map(|(sid, s)| {
            s.eps
                .as_ref()
                .map(|eps| eps.iter().any(|e| e.id == ep_id))
                .unwrap_or(false)
                .then_some(*sid)
        });
        let Some(subject_id) = owner else { return };
        self.update_subject_ep_progress(subject_id, ep_id, ep_status, now);
    }

    /// A companion process can identify the owner before the GUI has its episodes.
    pub fn update_subject_ep_progress(
        &mut self,
        subject_id: i64,
        ep_id: i64,
        ep_status: EpStatusType,
        now: i64,
    ) {
        let subject_id = self.resolve_subject_id(subject_id, now);
        self.dirty.user = true;
        if ep_status == EpStatusType::Remove {
            if let Some(progress) = self.progress.get_mut(&subject_id) {
                progress.eps.retain(|e| e.id != ep_id);
            }
        } else {
            let progress = self.progress.entry(subject_id).or_default();
            progress.subject_id = subject_id;
            if let Some(existing) = progress.eps.iter_mut().find(|e| e.id == ep_id) {
                existing.status = ep_status.to_ep_status();
            } else {
                progress.eps.push(EpStatusE {
                    id: ep_id,
                    status: ep_status.to_ep_status(),
                });
            }
        }
        if let Some(w) = self
            .watching
            .iter_mut()
            .find(|w| w.subject_id == subject_id)
        {
            w.lasttouch = now;
        }
    }

    /// Synchronize book counters without changing the last-touch timestamp.
    pub fn update_book_progress(&mut self, subject_id: i64, eps: i64, vols: i64, _now: i64) {
        let key = self.resolve_subject_id(subject_id, _now);
        if let Some(entry) = self.status.get_mut(&key) {
            entry.ep_status = eps;
            entry.vol_status = vols;
        }
        if let Some(w) = self
            .watching
            .iter_mut()
            .find(|w| w.subject_id == subject_id)
        {
            w.ep_status = eps;
            w.vol_status = vols;
        }
        self.dirty.user = true;
    }

    // -- queries -----------------------------------------------------------

    /// The cached subject record (the cache-first read of the subject pages).
    /// A merged id resolves to its canonical key first (合并条目别名命中).
    pub fn cached_subject(&self, subject_id: i64, now: i64) -> Option<SubjectLarge> {
        self.subjects
            .get(&self.resolve_subject_id(subject_id, now))
            .cloned()
    }

    pub fn cached_status(&self, subject_id: i64, now: i64) -> Option<CollectionStatusE> {
        self.status
            .get(&self.resolve_subject_id(subject_id, now))
            .cloned()
    }

    pub fn cached_progress(&self, subject_id: i64, now: i64) -> Progress {
        self.progress
            .get(&self.resolve_subject_id(subject_id, now))
            .cloned()
            .unwrap_or_default()
    }

    /// Treat a mismatched collection category as a cache miss so it cannot appear under
    /// another tab.
    pub fn cached_collections(&self, kind: SubjectType) -> Option<CollectionE> {
        let data = self.collections.get(kind.api_value())?;
        belongs_to_kind(data, kind).then(|| data.clone())
    }

    /// The cached watching list (cache-first read).
    pub fn cached_watching(&self) -> &[Watching] {
        &self.watching
    }

    /// The cached schedule (cache-first read).
    pub fn cached_calendar(&self) -> &[Calendar] {
        &self.calendar
    }

    // -- repeat-open fetch stamps (TTL) ------------------------------------

    /// Stamp the subject-detail request (`GET /subject/{id}`) under the
    /// canonical key the record carries (合并条目 301 lands canonical).
    pub fn note_subject_fetch(&mut self, canonical_id: i64, now: i64) {
        stamp(&mut self.subjects_at, canonical_id, now);
        self.dirty.public = true;
    }

    /// Stamp the collection-status request of one subject.
    pub fn note_status_fetch(&mut self, subject_id: i64, now: i64) {
        let key = self.resolve_subject_id(subject_id, now);
        stamp(&mut self.status_at, key, now);
        self.dirty.user = true;
    }

    /// Stamp the episode-progress request of one subject.
    pub fn note_progress_fetch(&mut self, subject_id: i64, now: i64) {
        let key = self.resolve_subject_id(subject_id, now);
        stamp(&mut self.progress_at, key, now);
        self.dirty.user = true;
    }

    /// The subject record while its request stamp is inside the TTL — the
    /// repeat-open skip of the detail request. A stamp without its record
    /// (cleared namespace, partial write) is not a fresh answer.
    pub fn fresh_subject(&self, subject_id: i64, now: i64) -> Option<SubjectLarge> {
        let key = self.resolve_subject_id(subject_id, now);
        self.subjects_at
            .get(&key)
            .filter(|at| now.saturating_sub(**at) <= FETCH_TTL_SECS)?;
        self.subjects.get(&key).cloned()
    }

    /// The collection entry while its request stamp is inside the TTL. An
    /// uncollected subject stores no entry (the fetch's empty answer is the
    /// absence), so a fresh stamp without one falls through to a real
    /// request rather than re-asserting "uncollected" from a cleared map.
    pub fn fresh_status(&self, subject_id: i64, now: i64) -> Option<CollectionStatusE> {
        let key = self.resolve_subject_id(subject_id, now);
        self.status_at
            .get(&key)
            .filter(|at| now.saturating_sub(**at) <= FETCH_TTL_SECS)?;
        self.status.get(&key).cloned()
    }

    /// A timestamp alone cannot satisfy a progress lookup. Even an empty response has a
    /// record keyed by the requested subject.
    pub fn fresh_progress(&self, subject_id: i64, now: i64) -> Option<Progress> {
        let key = self.resolve_subject_id(subject_id, now);
        self.progress_at
            .get(&key)
            .filter(|at| now.saturating_sub(**at) <= FETCH_TTL_SECS)?;
        self.progress.get(&key).cloned()
    }

    /// Drop the fetch stamps of one subject (the manual refresh: the next
    /// load must go to the network even inside the TTL).
    pub fn expire_fetches(&mut self, subject_id: i64, now: i64) {
        let key = self.resolve_subject_id(subject_id, now);
        self.dirty.public |= self.subjects_at.remove(&key).is_some();
        self.dirty.user |= self.status_at.remove(&key).is_some();
        self.dirty.user |= self.progress_at.remove(&key).is_some();
    }

    // -- namespace cleanup (登出清理) --------------------------------------

    /// Clear the records of one namespace.
    pub fn clear_namespace(&mut self, namespace: CacheNamespace) {
        match namespace {
            CacheNamespace::UpdateDate => self.update_date = 0,
            CacheNamespace::Watching => self.watching.clear(),
            CacheNamespace::Collections => self.collections.clear(),
            CacheNamespace::Status => {
                self.status.clear();
                self.status_at.clear();
            }
            CacheNamespace::Progress => {
                self.progress.clear();
                self.progress_at.clear();
            }
            CacheNamespace::Subjects => {
                self.subjects.clear();
                self.subjects_at.clear();
            }
            CacheNamespace::Calendar => self.calendar.clear(),
            CacheNamespace::Aliases => self.aliases.clear(),
        }
        if namespace.user_scoped() {
            self.dirty.user = true;
        } else {
            self.dirty.public = true;
        }
    }

    /// Drop account-specific records while retaining reusable public data.
    pub fn clear_user_scoped(&mut self) {
        for namespace in CacheNamespace::ALL {
            if namespace.user_scoped() {
                self.clear_namespace(namespace);
            }
        }
    }
}

/// Move a record from a merged id's key to the canonical one; a record
/// already at the canonical key wins (it was fetched under the canonical
/// identity).
fn rekey_alias<V>(map: &mut BTreeMap<i64, V>, from: i64, to: i64) {
    if from == to {
        return;
    }
    if let Some(entry) = map.remove(&from) {
        map.entry(to).or_insert(entry);
    }
}

/// Record one completed request in its fetch-stamp map (its answer is in
/// the cache now); the stale stamps are pruned here, so each map stays
/// bounded by the subjects actually in use (the `aliases` rule).
fn stamp(map: &mut BTreeMap<i64, i64>, key: i64, now: i64) {
    map.insert(key, now);
    map.retain(|_, at| now.saturating_sub(*at) <= FETCH_TTL_SECS);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject(id: i64, kind: SubjectType) -> SubjectLarge {
        SubjectLarge {
            base: SubjectBase {
                id,
                kind: kind as i64,
                name: format!("s{id}"),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn status_entry(kind: CollectionStatusType) -> CollectionStatusE {
        CollectionStatusE {
            status: CollectionStatus {
                id: kind as i64,
                api_type: kind.api_value().to_string(),
                name: String::new(),
            },
            ..Default::default()
        }
    }

    #[test]
    fn doing_status_readds_to_watching() {
        let mut c = Cache::new();
        c.update_subject(subject(9, SubjectType::Anime));
        c.update_status(9, Some(status_entry(CollectionStatusType::Do)), 1000);
        assert_eq!(c.watching.len(), 1);
        c.update_status(9, Some(status_entry(CollectionStatusType::Wish)), 1000);
        assert!(c.watching.is_empty());
    }

    #[test]
    fn removing_status_clears_everything() {
        let mut c = Cache::new();
        c.update_subject(subject(9, SubjectType::Anime));
        c.update_status(9, Some(status_entry(CollectionStatusType::Do)), 1000);
        c.update_status(9, None, 1000);
        assert!(c.watching.is_empty());
        assert!(c.status.is_empty());
    }

    #[test]
    fn ep_progress_touches_watching() {
        let mut c = Cache::new();
        let mut s = subject(9, SubjectType::Anime);
        s.eps = Some(vec![Episode {
            id: 55,
            sort: 1.0,
            ..Default::default()
        }]);
        c.update_subject(s);
        c.update_status(9, Some(status_entry(CollectionStatusType::Do)), 1000);
        c.update_ep_progress(55, EpStatusType::Watched, 2000);
        assert_eq!(c.watching[0].lasttouch, 2000);
        assert_eq!(c.progress[&9].eps[0].status.id, EpStatusType::Watched);
    }

    /// A merged id's cache-first reads land on the canonical record (别名命中).
    #[test]
    fn alias_resolves_cache_first_reads() {
        let mut c = Cache::new();
        c.note_alias(3, 1836, 1_000);
        c.update_subject(subject(1836, SubjectType::Anime));
        assert_eq!(c.cached_subject(3, 1_000).map(|s| s.base.id), Some(1836));
        assert_eq!(c.cached_subject(1836, 1_000).map(|s| s.base.id), Some(1836));
    }

    /// The whole first visit under the merged id (record + user records),
    /// then a second entry reading by that id again with no fetch in
    /// between: everything paints from the cache (重定向后二次进入直接命中).
    #[test]
    fn redirect_then_second_entry_hits_directly() {
        let mut c = Cache::new();
        c.note_alias(3, 1836, 1_000);
        c.update_subject(subject(1836, SubjectType::Anime));
        c.update_status(3, Some(status_entry(CollectionStatusType::Do)), 1_000);
        c.update_progress(
            Progress {
                subject_id: 3,
                ..Default::default()
            },
            1_000,
        );
        assert!(c.cached_subject(3, 2_000).is_some());
        assert!(c.cached_status(3, 2_000).is_some());
        assert_eq!(c.cached_progress(3, 2_000).subject_id, 3);
    }

    /// An expired observation stops resolving (别名过期): the merged id
    /// misses, sending the next visit back to the network where the
    /// redirect is observed again; the stale entry is pruned on a write.
    #[test]
    fn expired_alias_stops_resolving() {
        let mut c = Cache::new();
        c.note_alias(3, 1836, 1_000);
        c.update_subject(subject(1836, SubjectType::Anime));
        assert!(c.cached_subject(3, 1_000 + ALIAS_TTL_SECS).is_some());
        assert!(c.cached_subject(3, 1_000 + ALIAS_TTL_SECS + 1).is_none());
        c.note_alias(5, 1900, 1_000 + ALIAS_TTL_SECS + 1);
        assert!(!c.aliases.contains_key(&3));
        assert!(c.aliases.contains_key(&5));
    }

    /// Recording the redirect heals what the alias would strand: the dead
    /// pre-merge stub at the merged key is dropped and user records move to
    /// the canonical key, where an existing record wins.
    #[test]
    fn alias_recording_heals_keys() {
        let mut c = Cache::new();
        c.update_subject(subject(3, SubjectType::Anime));
        c.update_status(3, Some(status_entry(CollectionStatusType::Do)), 1_000);
        c.note_alias(3, 1836, 1_000);
        assert!(!c.subjects.contains_key(&3));
        assert!(c.status.contains_key(&1836));
        assert!(!c.status.contains_key(&3));

        c.update_status(7, Some(status_entry(CollectionStatusType::Do)), 1_000);
        c.update_status(9, Some(status_entry(CollectionStatusType::Wish)), 1_000);
        c.note_alias(7, 9, 1_000);
        assert!(!c.status.contains_key(&7));
        assert_eq!(
            c.status[&9].status.status_type(),
            Some(CollectionStatusType::Wish)
        );
    }

    /// Chains resolve to their end; a corrupt cycle stops where it closes
    /// instead of looping.
    #[test]
    fn alias_chains_and_cycles_resolve() {
        let mut c = Cache::new();
        c.note_alias(3, 1836, 1_000);
        c.note_alias(1836, 42, 1_000);
        assert_eq!(c.resolve_subject_id(3, 1_000), 42);

        let mut cyc = Cache::new();
        cyc.note_alias(3, 4, 1_000);
        cyc.note_alias(4, 3, 1_000);
        assert_eq!(cyc.resolve_subject_id(3, 1_000), 4);
        assert_eq!(cyc.resolve_subject_id(4, 1_000), 3);
    }

    /// An observation that the id is served as itself drops a stale alias
    /// (the server un-merged the pair).
    #[test]
    fn self_observation_drops_stale_alias() {
        let mut c = Cache::new();
        c.note_alias(3, 1836, 1_000);
        c.note_alias(3, 3, 2_000);
        assert_eq!(c.resolve_subject_id(3, 2_000), 3);
    }

    /// A merged subject stub cannot overwrite canonical episodes.
    #[test]
    fn merged_ep_stub_never_wipes_canonical_episodes() {
        let mut c = Cache::new();
        c.note_alias(3, 1836, 1_000);
        let mut full = subject(1836, SubjectType::Anime);
        full.eps = Some(vec![Episode {
            id: 55,
            sort: 1.0,
            ..Default::default()
        }]);
        c.update_subject(full);

        let mut stub = subject(3, SubjectType::Anime);
        stub.eps = Some(vec![]);
        c.update_subject_ep(3, stub, 1_000);
        assert_eq!(c.subjects[&1836].eps.as_ref().map(|e| e.len()), Some(1));
        assert!(!c.subjects.contains_key(&3));

        let mut more = subject(1836, SubjectType::Anime);
        more.eps = Some(vec![
            Episode {
                id: 55,
                sort: 1.0,
                ..Default::default()
            },
            Episode {
                id: 56,
                sort: 2.0,
                ..Default::default()
            },
        ]);
        c.update_subject_ep(3, more, 1_000);
        assert_eq!(c.subjects[&1836].eps.as_ref().map(|e| e.len()), Some(2));
    }

    // -- collection payloads carry their own category -----------------------

    fn collection_payload(kind: i64) -> CollectionE {
        CollectionE {
            kind,
            groups: vec![CollectionGroup {
                status: CollectionStatus {
                    id: 3,
                    api_type: "do".into(),
                    name: "在看".into(),
                },
                count: 1,
                items: vec![SubjectBaseE {
                    subject_id: 7,
                    subject: SubjectBase {
                        id: 7,
                        ..Default::default()
                    },
                }],
            }],
            ..Default::default()
        }
    }

    /// A response for another category must never overwrite the requested one.
    #[test]
    fn a_payload_of_another_kind_is_never_cached() {
        let mut c = Cache::new();
        c.update_collections(SubjectType::Book, collection_payload(2));
        assert!(c.collections.is_empty());
        assert!(c.cached_collections(SubjectType::Book).is_none());
    }

    /// A mismatched payload stays hidden until a response for the requested category
    /// replaces it.
    #[test]
    fn a_poisoned_cache_entry_reads_as_a_miss() {
        let mut c = Cache::new();
        c.collections.insert("book".into(), collection_payload(2));
        assert!(c.cached_collections(SubjectType::Book).is_none());

        c.update_collections(SubjectType::Book, collection_payload(1));
        let healed = c.cached_collections(SubjectType::Book).unwrap();
        assert_eq!(healed.kind, 1);
    }

    #[test]
    fn a_matching_payload_round_trips() {
        let mut c = Cache::new();
        c.update_collections(SubjectType::Book, collection_payload(1));
        let got = c.cached_collections(SubjectType::Book).unwrap();
        assert_eq!(got.groups[0].items[0].subject_id, 7);
    }

    #[test]
    fn writes_consume_only_the_changed_partitions() {
        let mut c = Cache::new();
        assert!(!c.is_dirty(), "a fresh cache has nothing to write");
        c.update_watching(vec![Watching::default()]);
        assert!(c.is_dirty());
        assert_eq!(
            c.take_changes(),
            CacheChanges {
                user: true,
                public: false
            }
        );
        assert!(!c.is_dirty());
        assert_eq!(c.take_changes(), CacheChanges::default());
    }

    #[test]
    fn a_refused_payload_leaves_the_cache_clean() {
        // A wrong-kind payload stores nothing, so there is
        // nothing to write either.
        let mut c = Cache::new();
        assert!(!c.update_collections(SubjectType::Book, collection_payload(2)));
        assert!(!c.is_dirty());
    }

    #[test]
    fn an_empty_batch_does_not_clear_a_pending_write() {
        // The flag only ever turns on: a no-op update must not cancel the
        // write owed for an earlier change.
        let mut c = Cache::new();
        c.update_watching(vec![Watching::default()]);
        c.update_status_map(BTreeMap::new(), 0);
        assert!(c.is_dirty());
    }

    // -- namespace cleanup (登出清理) --------------------------------------

    /// One record of every namespace.
    fn seeded(now: i64) -> Cache {
        let mut c = Cache::new();
        c.set_updated_on(now);
        c.update_watching(vec![Watching::default()]);
        c.update_collections(SubjectType::Book, collection_payload(1));
        c.update_subject(subject(7, SubjectType::Anime));
        c.update_status_map(
            BTreeMap::from([(
                7,
                CollectionStatus {
                    id: CollectionStatusType::Do as i64,
                    api_type: "do".into(),
                    name: String::new(),
                },
            )]),
            now,
        );
        c.update_progress(
            Progress {
                subject_id: 7,
                ..Default::default()
            },
            now,
        );
        c.update_calendar(vec![Calendar::default()]);
        c.note_alias(3, 7, now);
        c
    }

    /// Logout removes account data and refresh state but preserves public
    /// subject records, the calendar and redirect aliases.
    #[test]
    fn logout_clears_the_user_namespaces_and_keeps_the_public_ones() {
        let now = 86_400 * 10;
        let mut c = seeded(now);
        c.clear_user_scoped();

        assert_eq!(c.update_date, 0);
        assert!(c.watching.is_empty());
        assert!(c.collections.is_empty());
        assert!(c.status.is_empty());
        assert!(c.progress.is_empty());

        assert!(c.subjects.contains_key(&7), "条目详情留下");
        assert_eq!(c.calendar.len(), 1, "时间表周表留下");
        assert!(c.aliases.contains_key(&3), "id 别名留下");
    }

    /// `clear_namespace` touches only its own map — the granularity the
    /// 登出清理 selector composes from.
    #[test]
    fn clearing_one_namespace_leaves_the_others_alone() {
        let now = 86_400 * 10;
        let mut c = seeded(now);
        c.clear_namespace(CacheNamespace::Status);
        assert!(c.status.is_empty());
        assert!(!c.progress.is_empty());
        assert!(!c.subjects.is_empty());
        assert_eq!(c.update_date, now);
    }

    /// The classification is exhaustive and stable: exactly the account
    /// record families are user-scoped.
    #[test]
    fn the_namespace_classification_covers_every_key() {
        let user: Vec<CacheNamespace> = CacheNamespace::ALL
            .iter()
            .copied()
            .filter(|ns| ns.user_scoped())
            .collect();
        assert_eq!(
            user,
            vec![
                CacheNamespace::UpdateDate,
                CacheNamespace::Watching,
                CacheNamespace::Collections,
                CacheNamespace::Status,
                CacheNamespace::Progress,
            ]
        );
    }

    /// The repeat-open TTL: one fetched detail load answers the reopens
    /// inside the TTL window and stops answering the moment it expires.
    #[test]
    fn a_fetched_detail_load_answers_reopens_inside_the_ttl() {
        let mut c = Cache::new();
        c.update_subject(subject(7, SubjectType::Anime));
        c.note_subject_fetch(7, 1_000);
        c.update_status(7, Some(status_entry(CollectionStatusType::Do)), 1_000);
        c.note_status_fetch(7, 1_000);
        c.update_progress(
            Progress {
                subject_id: 7,
                eps: Vec::new(),
            },
            1_000,
        );
        c.note_progress_fetch(7, 1_000);
        let at = 1_000 + FETCH_TTL_SECS;
        assert!(c.fresh_subject(7, at).is_some());
        assert!(c.fresh_status(7, at).is_some());
        assert!(c.fresh_progress(7, at).is_some());
        let later = at + 1;
        assert!(c.fresh_subject(7, later).is_none());
        assert!(c.fresh_status(7, later).is_none());
        assert!(c.fresh_progress(7, later).is_none());
    }

    /// A manual refresh drops the stamps: the next load goes out even
    /// inside the TTL window.
    #[test]
    fn the_manual_refresh_expires_the_fetch_stamps() {
        let mut c = Cache::new();
        c.update_subject(subject(7, SubjectType::Anime));
        c.note_subject_fetch(7, 1_000);
        assert!(c.fresh_subject(7, 1_000).is_some());
        c.expire_fetches(7, 1_000);
        assert!(c.fresh_subject(7, 1_000).is_none());
    }

    /// A stamp over a missing record is not a fresh answer (a half-written
    /// cache heals by fetching instead of asserting an empty answer).
    #[test]
    fn a_stamp_without_its_record_is_not_a_fresh_answer() {
        let mut c = Cache::new();
        c.update_subject(subject(7, SubjectType::Anime));
        c.note_subject_fetch(7, 1_000);
        c.subjects.clear();
        assert!(c.fresh_subject(7, 1_000).is_none());
    }

    /// The stamps ride their namespaces: a namespace clear drops its stamps
    /// with its records and leaves the other families' stamps standing.
    #[test]
    fn clearing_a_namespace_drops_its_fetch_stamps() {
        let mut c = Cache::new();
        c.update_status(7, Some(status_entry(CollectionStatusType::Do)), 1_000);
        c.note_status_fetch(7, 1_000);
        c.update_subject(subject(7, SubjectType::Anime));
        c.note_subject_fetch(7, 1_000);
        c.clear_namespace(CacheNamespace::Status);
        assert!(c.fresh_status(7, 1_000).is_none());
        assert!(c.fresh_subject(7, 1_000).is_some());
    }
}
