//! Synchronous application services for API requests, caching, authorization and progress
//! refresh. Run these operations on a background thread.

use crate::persist::{CACHE_FLUSH_INTERVAL, CacheFlusher};
use crate::store::Store;
use crate::transport::{Transport, TransportError};
use bangumi_core::CoreError;
use bangumi_core::api::{self, Method, Request};
use bangumi_core::cache::Cache;
use bangumi_core::data::AirSite;
use bangumi_core::models::*;
use bangumi_view_logic::progress_throttle;
use bangumi_view_logic::watch::WatchProgress;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

mod changes;
mod session;

/// Keep a missing dataset distinct from a work without enabled links.
pub enum AirSiteLookup {
    DatasetUnavailable,
    Unmatched,
    Matched(Vec<AirSite>),
}

impl AirSiteLookup {
    fn into_links(self) -> Vec<(String, String)> {
        match self {
            Self::Matched(sites) => sites.into_iter().map(|s| (s.title, s.url)).collect(),
            Self::DatasetUnavailable | Self::Unmatched => Vec::new(),
        }
    }
}

pub struct BgmService {
    transport: Box<dyn Transport>,
    store: Store,
    pub cache: Arc<Mutex<Cache>>,
    token: OnceLock<Mutex<Option<Arc<AccessToken>>>>,
    /// Keep vault mutations ordered without holding the token lock over I/O.
    session_write: Mutex<()>,
    /// Serialize status checks and renewals without locking out API requests.
    /// A weak reference identifies the exact grant without retaining it.
    token_check: Mutex<Option<(Weak<AccessToken>, i64)>>,
    user: Mutex<Option<User>>,
    demo: bool,
    /// Whether the last [`Self::calendar`] load used the live schedule
    /// (demo mode falls back to the sample week when offline).
    calendar_live: AtomicBool,
    /// The parsed bangumi-data dataset, memoized by the file's mtime: the
    /// file runs to megabytes and re-parsing it per call made the air-sites
    /// stream land frames late. Only [`Self::load_dataset`] re-checks the
    /// file and refreshes the parse; [`Self::air_sites_local_warm`] reads
    /// the memo as it stands (no disk, no parse).
    dataset: Mutex<Option<(std::time::SystemTime, bangumi_core::data::DataSet)>>,
    /// Flushes changed cache partitions periodically and on drop.
    flusher: CacheFlusher,
}

/// Result of one API call plus whether the cache should be written back.
pub type Result<T> = std::result::Result<T, CoreError>;

/// The `values` bag of a `preferences.json` root object, created or replaced
/// as needed (a damaged entry is not kept).
fn values_of(
    root: &mut serde_json::Map<String, serde_json::Value>,
) -> &mut serde_json::Map<String, serde_json::Value> {
    use serde_json::Value;
    let values = root
        .entry("values")
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    if !values.is_object() {
        *values = Value::Object(serde_json::Map::new());
    }
    values.as_object_mut().expect("preferences values object")
}

/// Cached records for the initial subject page.
pub struct CachedSubject {
    pub subject: Option<SubjectLarge>,
    pub status: Option<CollectionStatusE>,
    pub progress: Progress,
}

impl BgmService {
    pub fn new(transport: Box<dyn Transport>, store: Store, demo: bool) -> Self {
        let service = Self::with_deferred_session(transport, store, demo);
        // Restore before the GUI event loop starts. Rendering must never open the vault.
        service.session();
        service
    }

    /// CLI and MCP can handle local commands and access checks without a session.
    pub fn with_deferred_session(transport: Box<dyn Transport>, store: Store, demo: bool) -> Self {
        Self::build(transport, store, demo, CACHE_FLUSH_INTERVAL)
    }

    /// Allow tests to shorten the flush interval.
    fn build(
        transport: Box<dyn Transport>,
        store: Store,
        demo: bool,
        flush_interval: std::time::Duration,
    ) -> Self {
        let cache = store.load_cache();
        let cache = Arc::new(Mutex::new(cache));
        let flusher = CacheFlusher::spawn(cache.clone(), store.clone(), flush_interval);
        Self {
            transport,
            store,
            cache,
            token: OnceLock::new(),
            session_write: Mutex::new(()),
            token_check: Mutex::new(None),
            user: Mutex::new(None),
            demo,
            calendar_live: AtomicBool::new(true),
            dataset: Mutex::new(None),
            flusher,
        }
    }

    pub fn is_demo(&self) -> bool {
        self.demo
    }

    /// Let the live GUI own disk snapshots when this is a CLI/MCP session.
    pub fn defer_cache_to_gui(&self) {
        self.flusher.defer_to_gui();
    }

    // -- token -------------------------------------------------------------

    pub fn is_login(&self) -> bool {
        self.session().lock().unwrap().is_some()
    }

    pub fn user_id(&self) -> Option<i64> {
        self.session().lock().unwrap().as_ref().map(|t| t.user_id)
    }

    pub fn current_user(&self) -> Option<User> {
        self.user.lock().unwrap().clone()
    }

    pub fn set_current_user(&self, user: User) {
        *self.user.lock().unwrap() = Some(user);
    }

    /// Try the authorization code exchange up to five times at two-second intervals.
    pub fn login_with_code(&self, code: &str, now: i64) -> Result<User> {
        self.require_oauth()?;
        let mut last = Err(CoreError::Unauthorized);
        for _ in 0..5 {
            match self.send_raw(
                &api::oauth::exchange_code(
                    bangumi_core::CLIENT_ID,
                    bangumi_core::CLIENT_SECRET,
                    code.trim(),
                    bangumi_core::REDIRECT_URL,
                ),
                None,
            ) {
                Ok(body) => {
                    let mut token = api::parse_token(&body)?;
                    // Derive the absolute expiry from the lifetime in the response.
                    token.expires = now + token.expires_in;
                    self.store_token(token)?;
                    let user = self.me()?;
                    return Ok(user);
                }
                Err(e) => {
                    last = Err(e);
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
            }
        }
        last
    }

    /// Validate the session on the daily timer or when local expiry is uncertain.
    pub fn ensure_token(&self, now: i64) -> Result<()> {
        let mut checked = self.token_check.lock().unwrap();
        let token = self.current_grant()?;
        if self.demo {
            return Ok(());
        }
        // Session restore, a first progress pull and the daily timer can all
        // run within seconds. Share only a successful check of this grant.
        let grant = Arc::downgrade(&token);
        if let Some((previous, at)) = checked.as_ref()
            && previous.ptr_eq(&grant)
            && (0..30).contains(&now.saturating_sub(*at))
        {
            return Ok(());
        }
        // The status endpoint requires the bearer header even when the request includes the
        // token.
        let response = self.send_raw(&api::oauth::token_status(), Some(&token.access_token));
        let current = self.current_grant()?;
        if !Arc::ptr_eq(&token, &current) {
            return Err(CoreError::TokenRefreshed);
        }
        match response {
            Ok(body) => {
                let status = api::parse_token(&body)?;
                // Prefer the server expiry, falling back to the stored one.
                let expires = if status.expires > 0 {
                    status.expires
                } else {
                    current.expires
                };
                if status.user_id == current.user_id && expires >= now + 86_400 {
                    *checked = Some((grant, now));
                    return Ok(());
                }
            }
            Err(CoreError::StatusUnauthorized | CoreError::Unauthorized) => {}
            Err(e) => return Err(e),
        }
        let refreshed = self.refresh_token(&token)?;
        *checked = Some((Arc::downgrade(&refreshed), now));
        Ok(())
    }

    // -- cache-first reads -------------------------------------------------

    /// Resolve redirects for copy and share actions. An unseen ID resolves to itself.
    pub fn resolve_subject_id(&self, subject_id: i64) -> i64 {
        self.cache
            .lock()
            .unwrap()
            .resolve_subject_id(subject_id, now_seconds())
    }

    /// Render the cached subject, collection status and progress immediately. Network
    /// results update the same records.
    pub fn cached_subject(&self, subject_id: i64) -> CachedSubject {
        let now = now_seconds();
        let cache = self.cache.lock().unwrap();
        CachedSubject {
            subject: cache
                .cached_subject(subject_id, now)
                .filter(api::usable_detail)
                .map(|subject| self.display_subject(subject, &cache)),
            status: cache.cached_status(subject_id, now),
            progress: cache.cached_progress(subject_id, now),
        }
    }

    /// The cached collection list of one type (the collection page paints it
    /// before its refresh lands).
    pub fn cached_collections(&self, kind: SubjectType) -> Option<CollectionE> {
        self.cache.lock().unwrap().cached_collections(kind)
    }

    /// The cached schedule (the calendar page paints it first).
    pub fn cached_calendar(&self) -> Vec<Calendar> {
        self.cache.lock().unwrap().cached_calendar().to_vec()
    }

    /// The cached watching list (the progress page paints it first).
    pub fn cached_watching(&self) -> Vec<Watching> {
        self.cache.lock().unwrap().cached_watching().to_vec()
    }

    /// The progress cards for the cache-first paint (`assemble_cached`): the
    /// same dataset air-time inference as the refresh (gated by
    /// `use_bangumi_data_air_time`), reading the dataset through its mtime
    /// memo. The synchronous read is accepted for the cold-start first frame.
    pub fn cached_progress_cards(&self, order_by_air_time: bool) -> Vec<WatchProgress> {
        let list = self.cache.lock().unwrap().watching.clone();
        crate::assemble::assemble_cached(self, &list, order_by_air_time)
    }

    // -- API calls ----------------------------------------------------------

    pub fn me(&self) -> Result<User> {
        let uid = self.user_id().ok_or(CoreError::Unauthorized)?;
        let body = self.send(&api::user(uid))?;
        let user = api::parse_user(&body)?;
        self.set_current_user(user.clone());
        Ok(user)
    }

    pub fn watching(&self, now: i64) -> Result<Vec<Watching>> {
        let mut grant = self.current_grant()?;
        let uid = grant.user_id;
        // The daily timer handles proactive renewal. A locally valid grant
        // can go straight to the list, even while that check is in flight.
        if grant.expires <= now {
            self.ensure_token(now)?;
            grant = self.current_grant()?;
            if grant.user_id != uid {
                return Err(CoreError::TokenRefreshed);
            }
        }
        let body = self.send_as(&api::watching(uid), Some(&grant))?;
        let list = api::parse_watching(&body)?;
        self.with_user_cache(uid, |cache| cache.update_watching(list.clone()))?;
        Ok(list)
    }

    pub fn collections(&self, kind: SubjectType) -> Result<CollectionE> {
        let uid = self.user_id().ok_or(CoreError::Unauthorized)?;
        let body = self.send(&api::collections(uid, kind))?;
        let data = api::parse_collections(&body)?;
        if self.user_id() != Some(uid) {
            return Err(CoreError::TokenRefreshed);
        }
        // The payload names its own category (`CollectionE.type`): one that
        // disagrees with the request is a mis-routed answer
        // and is refused at the gate — neither the cache nor the screen may
        // show another category's list under this request.
        if !self
            .cache
            .lock()
            .unwrap()
            .update_collections(kind, data.clone())
        {
            return Err(CoreError::Parse("收藏响应的分类与请求不符".to_string())); // i18n-ignore
        }
        Ok(data)
    }

    fn display_subject(&self, mut subject: SubjectLarge, cache: &Cache) -> SubjectLarge {
        // Reuse public schedule metadata on a demo detail page without
        // sending any subject, account or progress requests to the live API.
        if self.demo
            && self.calendar_used_live()
            && let Some(item) = cache
                .cached_calendar()
                .iter()
                .flat_map(|day| &day.items)
                .find(|item| item.base.id == subject.base.id)
        {
            subject.base = item.base.clone();
            subject.rating = item.rating.clone();
            subject.rank = item.rank;
            subject.collection = item.collection.clone();
        }
        subject
    }

    /// `GET /subject/{id}` — the subject record (the 详情请求). A repeat
    /// open inside `bangumi_core::cache::FETCH_TTL_SECS` of the last
    /// completed request answers from the `subjects` namespace of the cache
    /// without touching the network (短时间重复打开条目详情页跳过请求);
    /// [`Self::expire_detail_fetches`] drops the stamp for a forced fetch.
    pub fn subject(&self, subject_id: i64) -> Result<SubjectLarge> {
        let now = now_seconds();
        {
            let cache = self.cache.lock().unwrap();
            if let Some(subject) = cache
                .fresh_subject(subject_id, now)
                .filter(api::usable_detail)
            {
                return Ok(self.display_subject(subject, &cache));
            }
        }
        let response = self
            .send(&api::subject(subject_id))
            .and_then(|body| api::parse_subject(&body));
        let subject = match response {
            Ok(subject) if api::usable_detail(&subject) => subject,
            Err(CoreError::Api(ref reason)) if reason == "HTTP 403" || reason == "HTTP 404" => {
                return self.unavailable_subject(subject_id, now);
            }
            Err(CoreError::SubjectUnavailable) | Ok(_) => {
                return self.unavailable_subject(subject_id, now);
            }
            Err(error) => return Err(error),
        };
        let now = now_seconds();
        {
            let mut cache = self.cache.lock().unwrap();
            // A merged subject redirects (301) to its canonical id and the
            // transport follows, so the record's id can differ from the id
            // asked for: note the pair either way (equal ids drop a stale
            // alias), then cache under the canonical key.
            cache.note_alias(subject_id, subject.base.id, now);
            cache.update_subject(subject.clone());
            cache.note_subject_fetch(subject.base.id, now);
            Ok(self.display_subject(subject, &cache))
        }
    }

    fn unavailable_subject(&self, id: i64, now: i64) -> Result<SubjectLarge> {
        let mut cache = self.cache.lock().unwrap();
        let canonical = cache.resolve_subject_id(id, now);
        cache.subjects_at.remove(&canonical);
        // Do not evict a valid merge target when only the alias disappeared.
        cache.subjects.remove(&id);
        cache.aliases.remove(&id);
        cache.mark_dirty();
        Err(CoreError::SubjectUnavailable)
    }

    pub fn subject_ep(&self, subject_id: i64) -> Result<SubjectLarge> {
        // The episode endpoint returns an empty stub for merged subjects. Request the
        // canonical ID when known to avoid replacing its episode list.
        let resolved = self
            .cache
            .lock()
            .unwrap()
            .resolve_subject_id(subject_id, now_seconds());
        let body = self.send(&api::subject_ep(resolved))?;
        let subject = api::parse_subject(&body)?;
        self.cache
            .lock()
            .unwrap()
            .update_subject_ep(resolved, subject.clone(), now_seconds());
        Ok(subject)
    }

    /// The episode progress of one subject, under the same repeat-open TTL
    /// as [`Self::subject`] (an empty progress is a stored answer).
    pub fn progress(&self, subject_id: i64) -> Result<Progress> {
        self.read_progress(subject_id, false)
    }

    /// A long-running companion can have older marks than the desktop. Only
    /// demo writes are local to this process and absent from the transport.
    pub fn progress_for_batch(&self, subject_id: i64) -> Result<Progress> {
        self.read_progress(subject_id, !self.demo)
    }

    fn read_progress(&self, subject_id: i64, for_batch: bool) -> Result<Progress> {
        let grant = self.current_grant()?;
        let uid = grant.user_id;
        let now = now_seconds();
        let before = {
            let cache = self.cache.lock().unwrap();
            if !for_batch && let Some(progress) = cache.fresh_progress(subject_id, now) {
                return Ok(progress);
            }
            cache.cached_progress(subject_id, now)
        };
        let body = self.send_as(&api::progress(uid, subject_id), Some(&grant))?;
        let mut progress = api::parse_progress(&body)?;
        // A permissively decoded error object must not turn into permission
        // to overwrite every episode. The API uses null for empty progress.
        if for_batch && body.trim() != "null" && progress.subject_id != subject_id {
            return Err(CoreError::Api("无法确认章节进度，未执行批量标记".into()));
        }
        // A null response decodes to a default record with ID zero. Key it by the request
        // so an empty book progress record still satisfies the daily refresh check.
        progress.subject_id = subject_id;
        let now = now_seconds();
        self.with_user_cache(uid, |cache| {
            let key = cache.resolve_subject_id(subject_id, now);
            if let Some(current) = cache.progress.get(&key)
                && current != &before
            {
                // A confirmed episode edit raced this read. Keep it, including removals.
                return current.clone();
            }
            cache.update_progress(progress.clone(), now);
            cache.note_progress_fetch(subject_id, now);
            progress
        })
    }

    /// The user's collection entry for one subject (the 收藏状态请求), under
    /// the same repeat-open TTL as [`Self::subject`].
    pub fn status(&self, subject_id: i64) -> Result<CollectionStatusE> {
        let now = now_seconds();
        let before = {
            let cache = self.cache.lock().unwrap();
            if let Some(entry) = cache.fresh_status(subject_id, now) {
                return Ok(entry);
            }
            cache.cached_status(subject_id, now)
        };
        let uid = self.user_id();
        let body = self.send(&api::collection_status(subject_id))?;
        let status = api::parse_collection_status(&body)?;
        let now = now_seconds();
        if self.user_id() != uid {
            return Err(CoreError::TokenRefreshed);
        }
        {
            let mut cache = self.cache.lock().unwrap();
            if cache.cached_status(subject_id, now) != before {
                return cache
                    .fresh_status(subject_id, now)
                    .ok_or(CoreError::TokenRefreshed);
            }
            cache.update_status(subject_id, Some(status.clone()), now);
            cache.note_status_fetch(subject_id, now);
        }
        Ok(status)
    }

    /// Drop the repeat-open TTL stamps of one subject: the manual refresh
    /// fetches fresh even inside the TTL window.
    pub fn expire_detail_fetches(&self, subject_id: i64) {
        self.cache
            .lock()
            .unwrap()
            .expire_fetches(subject_id, now_seconds());
    }

    pub fn status_batch(&self, subject_ids: &[i64]) -> Result<BTreeMap<i64, CollectionStatus>> {
        let uid = self.user_id().ok_or(CoreError::Unauthorized)?;
        let mut out = BTreeMap::new();
        for req in api::collection_status_batch(uid, subject_ids) {
            let body = self.send(&req)?;
            out.extend(api::parse_collection_status_map(&body)?);
        }
        self.cache
            .lock()
            .unwrap()
            .update_status_map(out.clone(), now_seconds());
        Ok(out)
    }

    /// `POST /collection/{id}/update` — set status/rating/comment.
    pub fn update_collection(
        &self,
        subject_id: i64,
        status: CollectionStatusType,
        comment: &str,
        rating: i64,
        privacy: bool,
    ) -> Result<CollectionStatusE> {
        // A quick action from search has no detail page to enforce this
        // prerequisite. Reuse a fresh successful fetch when possible.
        self.subject(subject_id)?;
        let body = self.send(&api::collection_update(
            subject_id, status, comment, rating, privacy,
        ))?;
        let entry = api::parse_collection_status(&body)?;
        if entry.status.status_type() != Some(status) {
            return Err(CoreError::Api("收藏状态未确认".into()));
        }
        let mut cache = self.cache.lock().unwrap();
        let now = now_seconds();
        cache.update_status(subject_id, Some(entry.clone()), now);
        cache.note_status_fetch(subject_id, now);
        Self::regroup_collection(&mut cache, subject_id, status, now);
        Ok(entry)
    }

    /// `GET /ep/{ep}/status/{status}` — one episode state.
    pub fn set_ep_status(&self, ep_id: i64, status: EpStatusType) -> Result<()> {
        let body = self.send(&api::ep_status(ep_id, status))?;
        if !api::body_confirms(&body, "OK") {
            return Err(CoreError::Api("操作失败".into()));
        }
        self.cache
            .lock()
            .unwrap()
            .update_ep_progress(ep_id, status, now_seconds());
        Ok(())
    }

    /// `POST /ep/{ep}/status/watched` — mark a batch watched.
    pub fn set_ep_status_batch(&self, ep_id: i64, ep_ids: &[i64]) -> Result<()> {
        let body = self.send(&api::ep_status_batch(ep_id, ep_ids))?;
        if !api::body_confirms(&body, "OK") {
            return Err(CoreError::Api("操作失败".into()));
        }
        {
            let mut cache = self.cache.lock().unwrap();
            for id in ep_ids {
                cache.update_ep_progress(*id, EpStatusType::Watched, now_seconds());
            }
        }
        Ok(())
    }

    /// `POST /subject/{id}/update/watched_eps` — book chapter/volume progress.
    pub fn update_book_progress(&self, subject_id: i64, eps: i64, vols: i64) -> Result<()> {
        let body = self.send(&api::book_progress(subject_id, eps, vols))?;
        if !api::body_confirms(&body, "Accepted") {
            return Err(CoreError::Api("操作失败".into()));
        }
        self.cache
            .lock()
            .unwrap()
            .update_book_progress(subject_id, eps, vols, now_seconds());
        Ok(())
    }

    pub fn calendar(&self) -> Result<Vec<Calendar>> {
        if self.demo {
            // The schedule comes from the real API even in demo mode,
            // through the proxy configured in the app settings; when the
            // live schedule is unreachable or empty, fall back to the
            // sample week below and say so through `calendar_used_live`.
            let settings = self
                .store
                .load_json::<bangumi_view_logic::prefs::Settings>("settings.json")
                .unwrap_or_default();
            let live = crate::transport::UreqTransport::with_proxy(
                &settings.proxy_mode,
                &settings.proxy_url,
            );
            if let Ok(body) = Transport::send(&live, &api::calendar(), None)
                && let Ok(list) = api::parse_calendar(&body)
                && list.iter().any(|g| !g.items.is_empty())
            {
                self.calendar_live.store(true, Ordering::Relaxed);
                self.cache.lock().unwrap().update_calendar(list.clone());
                return Ok(list);
            }
            self.calendar_live.store(false, Ordering::Relaxed);
        }
        let body = self.send(&api::calendar())?;
        let list = api::parse_calendar(&body)?;
        self.cache.lock().unwrap().update_calendar(list.clone());
        Ok(list)
    }

    /// Whether the last [`Self::calendar`] load used the live schedule.
    pub fn calendar_used_live(&self) -> bool {
        self.calendar_live.load(Ordering::Relaxed)
    }

    pub fn search(
        &self,
        keyword: &str,
        kind: Option<SubjectType>,
        start: i64,
        max_results: i64,
    ) -> Result<SearchResult> {
        let body = self.send(&api::search(keyword, kind, start, max_results))?;
        api::parse_search(&body)
    }

    /// Refresh the watching list and fetch episodes and progress for changed entries. Limit
    /// concurrency to two and retry HTTP 503 up to three times.
    pub fn refresh_progress_data(&self, now: i64) -> Result<Vec<Watching>> {
        let uid = self.user_id().ok_or(CoreError::Unauthorized)?;
        // Snapshot the list before the request replaces the cached copy used to detect
        // changes.
        let cached_watching = self.cache.lock().unwrap().watching.clone();
        let list = self.watching(now)?;
        let cache = self.cache.lock().unwrap();
        // Fetch the list every time. On the first refresh of each local day, reload all
        // details. Within the day, refresh changed or incomplete entries.
        let updated_today = progress_throttle::is_updated_today(cache.update_date, now);
        enum Detail {
            Episodes(i64),
            Progress(i64),
        }
        let requests: Vec<_> = list
            .iter()
            .filter(|w| {
                let cached = cached_watching
                    .iter()
                    .find(|c| c.subject_id == w.subject_id);
                progress_throttle::needs_refresh(
                    updated_today,
                    cached != Some(w),
                    cache.subjects.contains_key(&w.subject_id),
                    cache.progress.contains_key(&w.subject_id),
                )
            })
            .flat_map(|w| {
                [
                    Detail::Episodes(w.subject_id),
                    Detail::Progress(w.subject_id),
                ]
            })
            .collect();
        drop(cache);

        // Independent reads for one subject can occupy both slots.
        let next = std::sync::atomic::AtomicUsize::new(0);
        let workers = requests.len().min(2);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while self.user_id() == Some(uid) {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        match requests.get(index) {
                            Some(Detail::Episodes(id)) => {
                                let _ = self.fetch_with_retry(uid, || self.subject_ep(*id));
                            }
                            Some(Detail::Progress(id)) => {
                                let _ = self.fetch_with_retry(uid, || self.progress(*id));
                            }
                            None => break,
                        }
                    }
                });
            }
        });
        self.with_user_cache(uid, |cache| {
            cache.set_updated_on(bangumi_view_logic::format::local_day_start(now));
        })?;
        Ok(list)
    }

    fn fetch_with_retry<T>(&self, uid: i64, f: impl Fn() -> Result<T>) -> Result<T> {
        let mut attempt = 0;
        loop {
            match f() {
                Err(CoreError::Api(e)) if e.contains("503") && attempt < 3 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_secs(1 << attempt));
                    if self.user_id() != Some(uid) {
                        return Err(CoreError::TokenRefreshed);
                    }
                }
                other => return other,
            }
        }
    }

    // -- transport plumbing -------------------------------------------------

    fn send(&self, req: &Request) -> Result<String> {
        let grant = self.session().lock().unwrap().clone();
        self.send_as(req, grant.as_ref())
    }

    fn send_as(&self, req: &Request, grant: Option<&Arc<AccessToken>>) -> Result<String> {
        let result = self.send_raw(req, grant.map(|t| t.access_token.as_str()));
        if matches!(result, Err(CoreError::StatusUnauthorized))
            && let Some(rejected) = grant
        {
            let fresh = self.renew_after_401(rejected)?;
            return self.send_raw(req, Some(&fresh.access_token));
        }
        result
    }

    fn send_raw(&self, req: &Request, bearer: Option<&str>) -> Result<String> {
        self.transport.send(req, bearer).map_err(map_transport)
    }

    /// Flush pending cache partitions without waiting for the periodic worker.
    pub fn persist(&self) {
        self.flusher.flush_now();
    }

    /// Clear the API partitions and downloaded images.
    pub fn clear_cache(&self) {
        // Serialize with write-back so a pending snapshot cannot restore deleted data.
        self.flusher.run_exclusive(|| {
            *self.cache.lock().unwrap() = Cache::new();
            self.store.delete_cache_file();
        });
        crate::image_cache::clear(&self.store.image_cache_dir());
    }

    /// Combined size of API and image caches.
    pub fn cache_file_len(&self) -> u64 {
        self.store.cache_file_len() + crate::image_cache::dir_size(&self.store.image_cache_dir())
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// `settings.json` (typed settings, camelCase, non-default values only —
    /// Argus `settings/store.rs::saved`) and the appearance half of
    /// `preferences.json`'s `values` bag (Argus keeps `fontSize`/`uiScale`/
    /// `fontFamily`/`monoFontFamily`/`motion.ui` in the preferences bag).
    pub fn save_settings(&self, settings: &bangumi_view_logic::prefs::Settings) {
        let _ = self
            .store
            .save_json("settings.json", &settings.saved_value());
        let appearance = settings.appearance_values();
        self.update_preferences_file(|root| {
            let values = values_of(root);
            for key in bangumi_view_logic::prefs::APPEARANCE_KEYS {
                values.remove(key);
            }
            for (key, value) in appearance {
                values.insert(key, value);
            }
        });
    }

    pub fn load_settings(&self) -> bangumi_view_logic::prefs::Settings {
        let mut s = self
            .store
            .load_json::<bangumi_view_logic::prefs::Settings>("settings.json")
            .unwrap_or_default();
        if let Some(root) = self
            .store
            .load_json::<serde_json::Map<String, serde_json::Value>>("preferences.json")
            && let Some(values) = root.get("values").and_then(|v| v.as_object())
        {
            s.apply_appearance(values);
        }
        s.sanitize();
        s
    }

    /// `preferences.json` in the Argus shape: `{"values": {…}, "window": {…}}`
    /// — the preference entries and the window's normal placement (Argus
    /// `preferences.rs::save_window`), over whatever else the file holds.
    pub fn save_prefs(&self, prefs: &bangumi_view_logic::prefs::Prefs) {
        let entries = prefs.values();
        let window = prefs.window_placement();
        self.update_preferences_file(|root| {
            let values = values_of(root);
            for key in bangumi_view_logic::prefs::PREFS_VALUE_KEYS {
                values.remove(key);
            }
            for (key, value) in entries {
                values.insert(key, value);
            }
            match window {
                Some(window) => {
                    root.insert(
                        "window".into(),
                        serde_json::to_value(window).unwrap_or(serde_json::Value::Null),
                    );
                }
                None => {
                    root.remove("window");
                }
            }
        });
    }

    pub fn load_prefs(&self) -> bangumi_view_logic::prefs::Prefs {
        use bangumi_view_logic::prefs::{Prefs, WindowPlacement};
        let mut prefs = Prefs::default();
        let Some(root) = self
            .store
            .load_json::<serde_json::Map<String, serde_json::Value>>("preferences.json")
        else {
            return prefs;
        };
        if let Some(values) = root.get("values").and_then(|v| v.as_object()) {
            prefs.apply_values(values);
        }
        if let Some(window) = root
            .get("window")
            .and_then(|v| serde_json::from_value::<WindowPlacement>(v.clone()).ok())
        {
            prefs.apply_window(&window);
        }
        prefs
    }

    /// Rewrites `preferences.json` through `change` (one read, one atomic
    /// write), keeping the keys nothing owns and the file's other top-level
    /// fields (Argus preserves them).
    fn update_preferences_file(
        &self,
        change: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
    ) {
        let mut root = self
            .store
            .load_json::<serde_json::Map<String, serde_json::Value>>("preferences.json")
            .unwrap_or_default();
        change(&mut root);
        let _ = self.store.save_json("preferences.json", &root);
    }

    /// The HTTP method marker keeps `Method` referenced for the demo transport.
    pub fn method_of(req: &Request) -> Method {
        req.method
    }

    /// The transport port (used by the bangumi-data repository).
    pub fn transport(&self) -> &dyn Transport {
        self.transport.as_ref()
    }

    fn require_oauth(&self) -> Result<()> {
        if self.transport.oauth_available() {
            Ok(())
        } else {
            Err(CoreError::Api(bangumi_core::tr!(
                "actions.login.unconfigured"
            )))
        }
    }

    /// Configuration of the bangumi-data dataset.
    pub fn load_data_config(&self) -> bangumi_core::data::DataConfig {
        self.store
            .load_json::<bangumi_core::data::DataConfig>("bangumi-data/config.json")
            .unwrap_or_default()
    }

    pub fn save_data_config(&self, config: &bangumi_core::data::DataConfig) {
        let dir = self.store.dir().join("bangumi-data");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(text) = serde_json::to_string_pretty(config) {
            let _ = self
                .store
                .write_atomic(dir.join("config.json"), text.as_bytes());
        }
    }

    /// The enabled site order, defaulting to every `onair` site in dataset
    /// order when the user has not configured one.
    pub fn enabled_site_order(&self) -> Vec<String> {
        let config = self.load_data_config();
        if !config.sites_enabled_order.is_empty() {
            return config.sites_enabled_order;
        }
        self.load_dataset().onair_site_keys()
    }

    /// The bangumi-data dataset (embedded sample in demo mode), parsed at
    /// most once per file version (the `dataset` memo above).
    pub fn load_dataset(&self) -> bangumi_core::data::DataSet {
        self.with_dataset(|set| set.clone())
    }

    /// Run `f` over the memoized dataset (the demo's embedded sample in
    /// demo mode), re-parsing `bangumi-data/data.json` only when its mtime
    /// moved — a dataset download or update lands with the next read.
    fn with_dataset<R>(&self, f: impl FnOnce(&bangumi_core::data::DataSet) -> R) -> R {
        let mut memo = self.dataset.lock().unwrap();
        let mtime = if self.demo {
            std::time::SystemTime::UNIX_EPOCH
        } else {
            std::fs::metadata(self.store.path("bangumi-data/data.json"))
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        };
        if memo.as_ref().map(|(seen, _)| *seen) != Some(mtime) {
            let set = if self.demo {
                crate::demo::demo_dataset()
            } else {
                self.store
                    .load_json::<bangumi_core::data::DataSet>("bangumi-data/data.json")
                    .unwrap_or_default()
            };
            *memo = Some((mtime, set));
        }
        let (_, set) = memo.as_ref().expect("dataset memo just set");
        f(set)
    }

    /// The settings page only needs to distinguish an unversioned dataset from an absent
    /// one. Check for the demo dataset or a nonempty file without parsing the entire
    /// dataset.
    pub fn dataset_present(&self) -> bool {
        if self.demo {
            return true;
        }
        std::fs::metadata(self.store.path("bangumi-data/data.json"))
            .map(|meta| meta.len() > 0)
            .unwrap_or(false)
    }

    /// Streaming-site links for one subject
    /// (`BangumiDataApi.GetAirSitesByBangumiIdAsync`): the enabled sites in
    /// configured order with resolved URLs. With `use_bili_app`, bilibili
    /// links open through the 哔哩哔哩动画 app scheme, resolving the media id
    /// to a season id through `BiliSeasonIdMapper` (cached in `map.json`).
    /// Demo mode keeps template links and never touches the network.
    pub fn air_site_links(&self, subject_id: i64) -> Vec<(String, String)> {
        self.lookup_air_sites(subject_id).into_links()
    }

    /// Same lookup as the desktop links, retaining site keys and resource
    /// flags for structured consumers. Callers apply the display preference.
    pub fn lookup_air_sites(&self, subject_id: i64) -> AirSiteLookup {
        self.with_dataset(|set| self.air_sites_from(set, subject_id, true))
    }

    /// Resolve links from the local dataset and season cache first.
    /// [`Self::air_site_links`] can then refine links that require network lookups.
    pub fn air_site_links_local(&self, subject_id: i64) -> Vec<(String, String)> {
        self.with_dataset(|set| self.air_sites_from(set, subject_id, false))
            .into_links()
    }

    /// [`Self::air_site_links_local`] **without the dataset parse**: the
    /// first-frame paint of the sites row (`reduce::air_sites_refresh`)
    /// takes these when the `dataset` memo is already warm and falls back to
    /// the background job when it is not (demo mode is always warm). `None`
    /// means the parse has not happened yet — no disk read is done here.
    pub fn air_sites_local_warm(&self, subject_id: i64) -> Option<Vec<(String, String)>> {
        if self.demo {
            return Some(self.air_site_links_local(subject_id));
        }
        let memo = self.dataset.lock().unwrap();
        let Some((_, dataset)) = &*memo else {
            return None;
        };
        Some(self.air_sites_from(dataset, subject_id, false).into_links())
    }

    /// `resolve` selects the bilibili season-id half: cache hits apply in
    /// either pass, only the full pass fetches the missing ones. The site
    /// order comes from the dataset itself when the user has not configured
    /// one (`enabled_site_order`'s rule, minus the dataset clone).
    fn air_sites_from(
        &self,
        dataset: &bangumi_core::data::DataSet,
        subject_id: i64,
        resolve: bool,
    ) -> AirSiteLookup {
        if dataset.items.is_empty() || dataset.site_meta.is_empty() {
            return AirSiteLookup::DatasetUnavailable;
        }
        let Some(item) = dataset.item_by_bangumi_id(subject_id) else {
            return AirSiteLookup::Unmatched;
        };
        let config = self.load_data_config();
        let order = if config.sites_enabled_order.is_empty() {
            dataset.onair_site_keys()
        } else {
            config.sites_enabled_order
        };
        let mut sites = dataset.air_sites(item, &order);
        if self.demo || !self.load_settings().use_bili_app {
            return AirSiteLookup::Matched(sites);
        }
        let repo =
            crate::data_repo::DataRepo::new(self.transport(), self.store.dir().to_path_buf());
        let mut cache = repo.load_season_cache();
        for site in &mut sites {
            if site.key.starts_with("bilibili") && !site.id.is_empty() {
                let season_id = if resolve {
                    repo.resolve_season_id(&mut cache, &site.id)
                } else {
                    cache.peek(&site.id)
                };
                if let Some(season_id) = season_id {
                    site.apply_season_id(&season_id);
                }
            }
        }
        AirSiteLookup::Matched(sites)
    }
}

/// Unix seconds ("js timestamp") of now.
pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The transport's answer, in the shared error vocabulary.
fn map_transport(err: TransportError) -> CoreError {
    match err {
        TransportError::Status(401, _) => CoreError::StatusUnauthorized,
        TransportError::Status(code, _) => CoreError::Api(format!("HTTP {code}")),
        TransportError::Network(e) => CoreError::Http(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::TransportError;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    mod progress_requests;

    #[test]
    fn demo_details_reuse_public_calendar_fields_on_cold_and_warm_reads() {
        let service = BgmService::new(Box::new(crate::demo::DemoTransport), store(), true);
        let id = 80010;
        let mut item = SubjectForCalendar::default();
        item.base.id = id;
        item.base.name = "Weekly example".into();
        item.base.images.common = "https://images.example.invalid/calendar.jpg".into();
        item.rank = 31;
        service
            .cache
            .lock()
            .unwrap()
            .update_calendar(vec![Calendar {
                items: vec![item.clone()],
                ..Default::default()
            }]);
        for subject in [
            service.subject(id).unwrap(),
            service.subject(id).unwrap(),
            service.cached_subject(id).subject.unwrap(),
        ] {
            assert_eq!(subject.base, item.base);
            assert_eq!(subject.rank, 31);
            assert!(subject.eps.is_some());
        }
        assert_ne!(service.subject(id + 1).unwrap().base.name, item.base.name);
    }

    /// The scripted answer a test transport returns per request.
    type ScriptedReply =
        dyn Fn(&Request, Option<&str>) -> std::result::Result<String, TransportError> + Send + Sync;

    /// A transport scripted per test (the token lifecycle needs answers the
    /// demo transport cannot stage).
    struct Scripted(Box<ScriptedReply>);

    impl Transport for Scripted {
        fn send(
            &self,
            req: &Request,
            bearer: Option<&str>,
        ) -> std::result::Result<String, TransportError> {
            (self.0)(req, bearer)
        }
    }

    fn scripted(
        f: impl Fn(&Request, Option<&str>) -> std::result::Result<String, TransportError>
        + Send
        + Sync
        + 'static,
    ) -> Box<dyn Transport> {
        Box::new(Scripted(Box::new(f)))
    }

    fn store() -> Store {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("bangumi-service-{}-{seq}", std::process::id()));
        Store::open(dir).unwrap()
    }

    fn service_with(transport: Box<dyn Transport>, token: Option<AccessToken>) -> BgmService {
        let store = store();
        if let Some(token) = &token {
            store
                .save_token_blob(&serde_json::to_string(token).unwrap())
                .unwrap();
        }
        BgmService::new(transport, store, false)
    }

    /// Create a test service with a custom flush interval.
    fn service_with_flush_interval(
        transport: Box<dyn Transport>,
        flush_interval: std::time::Duration,
    ) -> BgmService {
        BgmService::build(transport, store(), false, flush_interval)
    }

    fn token_of(access: &str, refresh: &str, expires: i64, user_id: i64) -> AccessToken {
        AccessToken {
            access_token: access.into(),
            expires_in: 604_800,
            expires,
            token_type: "Bearer".into(),
            refresh_token: refresh.into(),
            user_id,
            ..Default::default()
        }
    }

    fn status_body(user_id: i64, expires: i64) -> String {
        format!(
            r#"{{"access_token":"server-copy","expires_in":604800,"expires":{expires},"token_type":"Bearer","scope":"","refresh_token":"server-refresh","user_id":{user_id}}}"#
        )
    }

    #[test]
    fn local_commands_do_not_open_the_vault_and_session_reads_are_shared() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let service = BgmService::with_deferred_session(
            scripted(|_, _| panic!("local operation")),
            store.clone(),
            false,
        );
        service.defer_cache_to_gui();
        assert_eq!(service.cache_file_len(), 0);
        assert!(service.token.get().is_none());
        store.save_token_blob(&status_body(7, 0)).unwrap();
        assert_eq!(service.user_id(), Some(7));
        store.delete_token_blob();
        assert_eq!(service.user_id(), Some(7));
    }

    #[test]
    fn demo_session_changes_leave_the_vault_alone() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let saved = status_body(7, 0);
        store.save_token_blob(&saved).unwrap();
        let service = BgmService::new(Box::new(crate::demo::DemoTransport), store.clone(), true);
        assert_eq!(service.user_id(), Some(1));
        service.store_token(token_of("a", "r", 42, 8)).unwrap();
        assert_eq!(store.load_token_blob().as_ref(), Some(&saved));
        service.logout();
        assert!(!service.is_login());
        assert_eq!(store.load_token_blob().as_ref(), Some(&saved));
        store.delete_token_blob();
    }

    #[test]
    fn another_service_reuses_the_desktop_session() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let desktop = BgmService::new(
            scripted(|req, _| {
                if req.url.ends_with("/oauth/access_token") {
                    return Ok(status_body(7, 0));
                }
                if req.url.ends_with("/user/7") {
                    return Ok(r#"{"id":7,"nickname":"Demo"}"#.into());
                }
                panic!("unexpected authorization request");
            }),
            store.clone(),
            false,
        );
        let user = desktop.login_with_code("demo-code", now_seconds()).unwrap();
        let companion = BgmService::new(
            scripted(|_, _| panic!("restoring the session must be local")),
            store.clone(),
            false,
        );
        assert_eq!(companion.user_id(), Some(user.id));
        desktop.logout();
        let signed_out = BgmService::new(
            scripted(|_, _| panic!("opening a profile must be local")),
            store,
            false,
        );
        assert!(!signed_out.is_login());
    }

    #[test]
    fn a_dead_refresh_grant_logs_the_user_out() {
        // An invalid refresh grant terminates the session.
        let service = service_with(
            scripted(|req, _| {
                if req.url.contains("/oauth/token_status") {
                    return Ok(status_body(7, 0));
                }
                if req.url.contains("/oauth/access_token") {
                    return Err(TransportError::Status(
                        400,
                        r#"{"error":"invalid_grant","error_description":"Invalid refresh token"}"#
                            .into(),
                    ));
                }
                panic!("unexpected request");
            }),
            Some(token_of("old", "dead-refresh", now_seconds(), 7)),
        );
        assert!(service.is_login());
        assert!(service.ensure_token(now_seconds()).is_err());
        assert!(!service.is_login(), "the dead session is cleared");
    }

    #[test]
    fn a_401_turns_the_token_over_and_retries_the_call() {
        // Refresh after a 401 and retry the request once with the new credential.
        let retried = std::sync::Arc::new(AtomicBool::new(false));
        let user_calls = AtomicUsize::new(0);
        let service = service_with(
            scripted({
                let retried = retried.clone();
                move |req, bearer| {
                    if req.url.contains("/oauth/access_token") {
                        return Ok(status_body(7, 0));
                    }
                    if req.url.contains("/user/7") {
                        if user_calls.fetch_add(1, Ordering::SeqCst) == 0 {
                            return Err(TransportError::Status(401, String::new()));
                        }
                        assert_eq!(
                            bearer,
                            Some("server-copy"),
                            "the retry carries the new token"
                        );
                        retried.store(true, Ordering::SeqCst);
                        return Ok(r#"{"id":7,"nickname":"占位用户"}"#.into());
                    }
                    panic!("unexpected request");
                }
            }),
            Some(token_of("old", "refresh", now_seconds() + 3_600, 7)),
        );
        let user = service.me().unwrap();
        assert_eq!(user.id, 7);
        assert!(retried.load(Ordering::SeqCst), "the call went out again");
    }

    #[test]
    fn startup_checks_share_only_a_recent_success_for_the_same_grant() {
        let now = now_seconds();
        let calls = Arc::new(AtomicUsize::new(0));
        let hits = calls.clone();
        let service = service_with(
            scripted(move |req, _| {
                assert!(req.url.ends_with("/oauth/token_status"));
                if hits.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Err(TransportError::Status(503, String::new()));
                }
                Ok(status_body(7, now + 30 * 86_400))
            }),
            Some(token_of("first", "refresh", now + 30 * 86_400, 7)),
        );
        assert!(service.ensure_token(now).is_err());
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| service.ensure_token(now).unwrap());
            }
        });
        service.ensure_token(now + 2).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        service.ensure_token(now + 30).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        service
            .store_token(token_of("next", "refresh", now + 30 * 86_400, 7))
            .unwrap();
        service.ensure_token(now + 31).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        service.logout();
        assert!(matches!(
            service.ensure_token(now + 32),
            Err(CoreError::Unauthorized)
        ));
    }

    #[test]
    fn token_status_reports_before_it_refreshes() {
        // A healthy token needs no refresh round trip (CheckToken's compare).
        let refreshes = std::sync::Arc::new(AtomicUsize::new(0));
        let service = service_with(
            scripted({
                let refreshes = refreshes.clone();
                move |req, bearer| {
                    if req.url.contains("/oauth/token_status") {
                        assert!(bearer.is_some(), "the check carries the credential");
                        return Ok(status_body(7, now_seconds() + 30 * 86_400));
                    }
                    if req.url.contains("/oauth/access_token") {
                        refreshes.fetch_add(1, Ordering::SeqCst);
                        return Ok(status_body(7, 0));
                    }
                    panic!("unexpected request");
                }
            }),
            Some(token_of("old", "refresh", now_seconds() + 30 * 86_400, 7)),
        );
        service.ensure_token(now_seconds()).unwrap();
        assert_eq!(refreshes.load(Ordering::SeqCst), 0, "nothing expired");
        assert!(service.is_login());
    }

    #[test]
    fn response_bodies_do_not_cross_the_error_boundary() {
        for code in [400, 403, 503] {
            let error = map_transport(TransportError::Status(
                code,
                r#"{"error":"sensitive"}"#.into(),
            ));
            assert_eq!(error.to_string(), format!("HTTP {code}"));
        }
    }

    #[test]
    fn exports_stay_out_of_the_error_text() {
        // The error vocabulary never carries the credential (红线).
        let service = service_with(
            scripted(|_, _| {
                Err(TransportError::Status(
                    401,
                    String::from("secret-token-value"),
                ))
            }),
            Some(token_of(
                "secret-token-value",
                "r",
                now_seconds() + 3_600,
                7,
            )),
        );
        let error = service.me().unwrap_err().to_string();
        assert!(!error.contains("secret-token-value"), "{error}");
    }

    #[test]
    fn appearance_values_live_in_the_preferences_bag() {
        let service = service_with(scripted(|_, _| panic!("no network")), None);
        let settings = bangumi_view_logic::prefs::Settings {
            theme_mode: "dark".into(),
            font_size: 17,
            ui_scale: 110,
            font_family: "Contoso Sans".into(),
            mono_font_family: "Contoso Mono".into(),
            ui_motion: "off".into(),
            ..Default::default()
        };
        service.save_settings(&settings);

        let raw = service
            .store
            .load_json::<serde_json::Value>("settings.json")
            .unwrap();
        let obj = raw.as_object().unwrap();
        assert_eq!(obj.get("themeMode"), Some(&serde_json::json!("dark")));
        assert!(obj.get("theme_mode").is_none(), "keys are camelCase");
        assert!(obj.get("fontSize").is_none(), "no appearance keys here");
        assert!(
            obj.get("showStatusBar").is_none(),
            "the display switches live in the bag"
        );

        let prefs: serde_json::Value = service.store.load_json("preferences.json").unwrap();
        assert_eq!(prefs["values"]["fontSize"], serde_json::json!(17));
        assert_eq!(prefs["values"]["uiScale"], serde_json::json!(110));
        assert_eq!(
            prefs["values"]["fontFamily"],
            serde_json::json!("Contoso Sans")
        );
        assert_eq!(
            prefs["values"]["monoFontFamily"],
            serde_json::json!("Contoso Mono")
        );
        assert_eq!(prefs["values"]["motion.ui"], serde_json::json!("off"));

        let back = service.load_settings();
        assert_eq!(back.theme_mode, "dark");
        assert_eq!(back.font_size, 17);
        assert_eq!(back.ui_scale, 110);
        assert_eq!(back.font_family, "Contoso Sans");
        assert_eq!(back.mono_font_family, "Contoso Mono");
        assert_eq!(back.ui_motion, "off");
    }

    #[test]
    fn saving_prefs_writes_the_values_and_window_bags() {
        let service = service_with(scripted(|_, _| panic!("no network")), None);
        let settings = bangumi_view_logic::prefs::Settings {
            font_size: 15,
            ..Default::default()
        };
        service.save_settings(&settings);
        // A top-level field nothing owns (Argus preserves those).
        let mut raw: serde_json::Value = service.store.load_json("preferences.json").unwrap();
        raw["hand_added"] = serde_json::json!("kept");
        service.store.save_json("preferences.json", &raw).unwrap();

        let mut prefs = bangumi_view_logic::prefs::Prefs {
            window_x: 100.,
            window_y: 200.,
            window_width: 800.,
            window_height: 600.,
            window_maximized: true,
            nav_collapsed: true,
            ..Default::default()
        };
        service.save_prefs(&prefs);

        let file: serde_json::Value = service.store.load_json("preferences.json").unwrap();
        assert_eq!(
            file["window"],
            serde_json::json!({"rect": [100, 200, 900, 800], "maximized": true}),
            "the window bag keeps the normal placement"
        );
        assert_eq!(file["values"]["navExpanded"], serde_json::json!(false));
        assert_eq!(
            file["values"]["fontSize"],
            serde_json::json!(15),
            "appearance survives"
        );
        assert_eq!(file["hand_added"], serde_json::json!("kept"));
        assert!(
            file["values"]["navPosition"].is_null(),
            "defaults write nothing"
        );
        assert!(file["window_width"].is_null(), "no flat fields");

        let back = service.load_prefs();
        prefs.window_width = 800.;
        assert_eq!(back, prefs);
        assert_eq!(service.load_settings().font_size, 15);

        // A window that shrinks out of the usable range drops the bag
        // (opens centered next time), as it is not a placement at all.
        let mut tiny = prefs.clone();
        tiny.window_width = 0.;
        tiny.window_height = 0.;
        tiny.window_maximized = false;
        service.save_prefs(&tiny);
        let file: serde_json::Value = service.store.load_json("preferences.json").unwrap();
        assert!(file.get("window").is_none());
    }

    #[test]
    fn loading_display_preferences_does_not_open_settings() {
        let service = service_with(scripted(|_, _| panic!("no network")), None);
        let path = service.store.path("settings.json");
        std::fs::write(&path, b"{").unwrap();
        assert_eq!(
            service.load_prefs(),
            bangumi_view_logic::prefs::Prefs::default()
        );
        let prefs = bangumi_view_logic::prefs::Prefs {
            show_status_bar: true,
            show_memory: false,
            ..Default::default()
        };
        service.save_prefs(&prefs);
        assert_eq!(service.load_prefs(), prefs);
        assert_eq!(std::fs::read(&path).unwrap(), b"{");
    }

    #[test]
    fn the_user_cache_counts_and_clears_the_image_cache_too() {
        let service = service_with(scripted(|_, _| panic!("no network")), None);
        let image_dir = service.store.image_cache_dir();
        std::fs::create_dir_all(&image_dir).unwrap();
        let image_bytes = vec![7u8; 40];
        std::fs::write(
            image_dir.join("04c92f6a4f0b7606a5d579e059ddc2d1.jpg"),
            &image_bytes,
        )
        .unwrap();
        std::fs::create_dir_all(service.store.path("cache")).unwrap();
        std::fs::write(service.store.path("cache/user.json"), b"{}").unwrap();
        std::fs::write(service.store.path("cache/public.json"), b"{}").unwrap();
        let cache_len = service.store.cache_file_len();
        assert_eq!(cache_len, 4);

        assert_eq!(
            service.cache_file_len(),
            cache_len + image_bytes.len() as u64,
            "both API partitions and the image cache"
        );

        service.clear_cache();
        assert_eq!(std::fs::read_dir(&image_dir).unwrap().count(), 0);
        assert!(!service.store.path("cache/user.json").exists());
        assert!(!service.store.path("cache/public.json").exists());
        assert_eq!(service.cache_file_len(), 0);
    }

    #[test]
    fn changing_accounts_discards_only_personal_cache() {
        let service = service_with(
            scripted(|_, _| panic!("no network")),
            Some(token_of("a", "r", now_seconds() + 3_600, 7)),
        );
        {
            let mut cache = service.cache.lock().unwrap();
            cache.set_updated_on(99);
            cache.update_calendar(vec![Calendar::default()]);
        }
        service
            .store_token(token_of("b", "r", now_seconds() + 3_600, 7))
            .unwrap();
        assert_eq!(service.cache.lock().unwrap().update_date, 99);
        service
            .store_token(token_of("c", "r", now_seconds() + 3_600, 8))
            .unwrap();
        let restored = service.store.load_cache();
        assert_eq!(restored.update_date, 0);
        assert_eq!(restored.calendar.len(), 1);
    }

    /// Logout keeps reusable data, preferences and the audit log.
    #[test]
    fn logout_clears_the_user_keys_and_keeps_the_public_data() {
        let service = service_with(
            scripted(|_, _| panic!("no network")),
            Some(token_of("a", "r", now_seconds() + 3_600, 7)),
        );
        // One record of every cache namespace, written like the app writes it.
        {
            let now = 86_400 * 10;
            let mut cache = service.cache.lock().unwrap();
            cache.set_updated_on(now);
            cache.update_watching(vec![Watching::default()]);
            cache.update_collections(
                SubjectType::Book,
                CollectionE {
                    kind: 1,
                    ..Default::default()
                },
            );
            cache.update_subject(SubjectLarge {
                base: SubjectBase {
                    id: 7,
                    ..Default::default()
                },
                ..Default::default()
            });
            cache.update_status_map(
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
            cache.update_progress(
                Progress {
                    subject_id: 7,
                    ..Default::default()
                },
                now,
            );
            cache.update_calendar(vec![Calendar::default()]);
        }
        service.persist();
        // The user-independent neighbours of the cache file.
        let image_dir = service.store.image_cache_dir();
        std::fs::create_dir_all(&image_dir).unwrap();
        std::fs::write(image_dir.join("cover.jpg"), [7u8; 40]).unwrap();
        let data_dir = service.store.dir().join("bangumi-data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(data_dir.join("data.json"), b"{\"items\":[]}").unwrap();
        service
            .store
            .save_json("settings.json", &serde_json::json!({"themeMode": "dark"}))
            .unwrap();
        std::fs::create_dir_all(service.store.log_dir()).unwrap();
        let log = service.store.mcp_log_path();
        std::fs::write(&log, b"{}\n").unwrap();

        service.logout();

        // The credential goes with the session (existing rule).
        assert!(service.store.load_token_blob().is_none());
        // The cache file keeps the public namespaces only.
        let on_disk = service.store.load_cache();
        assert!(on_disk.watching.is_empty(), "收视列表清空");
        assert!(on_disk.collections.is_empty(), "收藏清空");
        assert!(on_disk.status.is_empty(), "收藏状态标记清空");
        assert!(on_disk.progress.is_empty(), "收视进度清空");
        assert_eq!(on_disk.update_date, 0);
        assert!(on_disk.subjects.contains_key(&7), "条目详情留下");
        assert_eq!(on_disk.calendar.len(), 1, "时间表周表留下");
        assert!(service.cache.lock().unwrap().subjects.contains_key(&7));
        // The user-independent files are untouched.
        assert_eq!(
            std::fs::read(image_dir.join("cover.jpg")).unwrap().len(),
            40
        );
        assert!(data_dir.join("data.json").exists());
        assert!(service.store.path("settings.json").exists());
        assert_eq!(std::fs::read(log).unwrap(), b"{}\n");
    }

    // Cache persistence

    #[test]
    fn persist_writes_pending_changes_at_once() {
        // A forced flush writes immediately even when the interval has not elapsed.
        let service = service_with_flush_interval(
            scripted(|_, _| panic!("no network")),
            std::time::Duration::from_secs(3600),
        );
        service
            .cache
            .lock()
            .unwrap()
            .update_watching(vec![Watching::default()]);
        assert_eq!(
            service.flusher.flush_count(),
            0,
            "the hourly timer has not ticked"
        );
        service.persist();
        assert_eq!(
            service.flusher.flush_count(),
            1,
            "the forced write lands now"
        );
        let on_disk = service.store.load_cache();
        assert_eq!(on_disk.watching.len(), 1);
    }

    #[test]
    fn dropping_the_service_writes_what_the_worker_had_not() {
        // The CLI/MCP exit path: dropping the service flushes through the
        // worker's Drop (`BgmService` keeps no other write-back state).
        let store = store();
        {
            let service = BgmService::build(
                scripted(|_, _| panic!("no network")),
                store.clone(),
                false,
                std::time::Duration::from_secs(3600),
            );
            service
                .cache
                .lock()
                .unwrap()
                .update_watching(vec![Watching::default()]);
        }
        let on_disk = store.load_cache();
        assert_eq!(
            on_disk.watching.len(),
            1,
            "the pending change lands at exit"
        );
    }

    #[test]
    fn the_worker_batches_updates_into_window_writes() {
        // Updates within one interval produce a single write at the next tick.
        let service = service_with_flush_interval(
            scripted(|_, _| panic!("no network")),
            std::time::Duration::from_millis(150),
        );
        for subject_id in 0..5 {
            service.cache.lock().unwrap().update_progress(
                Progress {
                    subject_id,
                    ..Default::default()
                },
                0,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert_eq!(service.flusher.flush_count(), 1, "5 changes, one write");
    }

    #[test]
    fn unavailable_subject_never_becomes_an_alias_or_a_collection_write() {
        let service = service_with(
            scripted(|req, _| {
                assert_eq!(req.method, Method::Get);
                assert!(req.url.contains("/subject/91?"));
                Ok(r#"{"code":404,"error":"unavailable"}"#.into())
            }),
            None,
        );
        assert_eq!(service.subject(91), Err(CoreError::SubjectUnavailable));
        assert_eq!(
            service.update_collection(91, CollectionStatusType::Wish, "", 0, false),
            Err(CoreError::SubjectUnavailable)
        );
        assert_eq!(service.resolve_subject_id(91), 91);
        assert!(service.cached_subject(91).subject.is_none());
        assert!(!service.cache.lock().unwrap().subjects.contains_key(&0));
    }

    #[test]
    fn rejected_collection_writes_do_not_change_cached_status() {
        for response in [
            r#"{"code":403,"error":"unavailable"}"#,
            r#"{"status":{"id":2,"type":"collect"}}"#,
            r#"{"rating":4}"#,
        ] {
            let service = service_with(
                scripted(move |req, _| match req.method {
                    Method::Get => Ok(r#"{"id":91,"type":2,"name":"Test"}"#.into()),
                    Method::Post => Ok(response.into()),
                }),
                None,
            );
            assert!(
                service
                    .update_collection(91, CollectionStatusType::Wish, "", 0, false)
                    .is_err()
            );
            assert!(service.cached_subject(91).subject.is_some());
            assert!(service.cached_subject(91).status.is_none());
        }
    }

    #[test]
    fn one_grouped_request_per_category_preserves_the_last_good_snapshot_on_error() {
        let calls = Arc::new(AtomicUsize::new(0));
        let hits = calls.clone();
        let service = service_with(
            scripted(move |req, bearer| {
                assert!(req.url.contains("/user/7/collections/anime?"));
                assert!(req.url.ends_with("&max_results=25"));
                assert_eq!(bearer, Some("test-token"));
                Ok(match hits.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        r#"[{"type":2,"collects":[{"count":37,"list":[]},{"count":8,"list":[]}]}]"#
                    }
                    1 => r#"{"code":404,"error":"unavailable"}"#,
                    2 => r#"[{"code":404}]"#,
                    3 => r#"[{"type":1,"collects":[]}]"#,
                    4 => "null",
                    _ => panic!("unexpected collection request"),
                }
                .into())
            }),
            Some(token_of(
                "test-token",
                "test-refresh",
                now_seconds() + 3600,
                7,
            )),
        );
        let kind = SubjectType::Anime;
        let old = service.collections(kind).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(old.groups.len(), 2);
        assert_eq!(old.groups[0].count, 37);
        for _ in 0..3 {
            assert!(service.collections(kind).is_err());
            assert_eq!(service.cached_collections(kind).as_ref(), Some(&old));
        }
        assert!(service.collections(kind).unwrap().groups.is_empty());
        assert!(service.cached_collections(kind).unwrap().groups.is_empty());
    }

    /// The repeat-open TTL: a second detail load inside the window answers
    /// from the cache without a request, and the manual refresh drops the
    /// stamp and fetches again.
    #[test]
    fn repeat_detail_loads_skip_the_request_inside_the_ttl() {
        let calls = Arc::new(AtomicUsize::new(0));
        let hits = calls.clone();
        let service = service_with(
            scripted(move |req, _| {
                hits.fetch_add(1, Ordering::SeqCst);
                if req.url.contains("/subject/7") {
                    return Ok(r#"{"id":7,"type":2,"name":"s7"}"#.into());
                }
                panic!("unexpected request");
            }),
            None,
        );
        assert_eq!(service.subject(7).unwrap().base.id, 7);
        service.subject(7).unwrap();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "the repeat open must not reach the network"
        );
        service.expire_detail_fetches(7);
        service.subject(7).unwrap();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "the manual refresh fetches again"
        );
    }

    /// The TTL window is the cache's own clock: a stamp older than
    /// `FETCH_TTL_SECS` is a miss (the window arithmetic itself is pure
    /// logic with synthetic `now` in `bangumi-core`'s cache tests).
    #[test]
    fn an_expired_detail_stamp_fetches_again() {
        let calls = Arc::new(AtomicUsize::new(0));
        let hits = calls.clone();
        let service = service_with(
            scripted(move |req, _| {
                hits.fetch_add(1, Ordering::SeqCst);
                if req.url.contains("/subject/7") {
                    return Ok(r#"{"id":7,"type":2,"name":"s7"}"#.into());
                }
                panic!("unexpected request");
            }),
            None,
        );
        service.subject(7).unwrap();
        service
            .cache
            .lock()
            .unwrap()
            .subjects_at
            .insert(7, now_seconds() - bangumi_core::cache::FETCH_TTL_SECS - 1);
        service.subject(7).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2, "the window has passed");
    }

    /// The status and progress halves of the detail load carry the same
    /// repeat-open TTL (their stamps ride the user-scoped namespaces).
    #[test]
    fn repeat_status_and_progress_loads_skip_the_request_inside_the_ttl() {
        let calls = Arc::new(AtomicUsize::new(0));
        let hits = calls.clone();
        let service = service_with(
            scripted(move |req, _| {
                hits.fetch_add(1, Ordering::SeqCst);
                if req.url.contains("/collection/7") {
                    return Ok(r#"{"rating":8,"comment":"短评"}"#.into());
                }
                if req.url.contains("/user/7/progress") {
                    return Ok(r#"{"subject_id":7}"#.into());
                }
                panic!("unexpected request");
            }),
            Some(token_of("t", "r", now_seconds() + 3_600, 7)),
        );
        assert!(service.status(7).is_ok());
        assert!(service.progress(7).is_ok());
        assert!(service.status(7).is_ok());
        assert!(service.progress(7).is_ok());
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "one request per family, the repeats ride the cache"
        );
    }

    #[test]
    fn batch_progress_bypasses_fresh_marks_and_rejects_unrelated_answers() {
        let calls = Arc::new(AtomicUsize::new(0));
        let hits = calls.clone();
        let service = service_with(
            scripted(move |_, _| {
                Ok(match hits.fetch_add(1, Ordering::SeqCst) {
                    0 => r#"{"subject_id":7,"eps":[]}"#,
                    1 => r#"{"subject_id":8,"eps":[]}"#,
                    2 => r#"{"error":"invalid"}"#,
                    _ => "null",
                }
                .into())
            }),
            Some(token_of("t", "r", now_seconds() + 3_600, 7)),
        );
        service.progress(7).unwrap();
        assert!(service.progress_for_batch(7).is_err());
        assert!(service.progress_for_batch(7).is_err());
        assert!(service.progress_for_batch(7).unwrap().eps.is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 4);
    }

    /// Reuse the parsed dataset on repeat reads and reload it on a new mtime.
    #[test]
    fn the_dataset_parse_is_memoized_until_the_file_changes() {
        use std::io::Write;
        use std::time::{Duration, UNIX_EPOCH};

        let store = store();
        let dir = store.dir().join("bangumi-data");
        std::fs::create_dir_all(&dir).unwrap();
        // Back-to-back writes can share a filesystem timestamp on Windows.
        let write = |items: &str, modified| {
            let mut file = std::fs::File::create(dir.join("data.json")).unwrap();
            write!(file, r#"{{"siteMeta":{{}},"items":[{items}]}}"#).unwrap();
            file.set_modified(modified).unwrap();
        };
        let item_a = r#"{"title":"A","sites":[{"site":"bangumi","id":"7"}]}"#;
        let item_b = r#"{"title":"B","sites":[{"site":"bangumi","id":"8"}]}"#;
        let initial = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write(item_a, initial);
        let service = BgmService::new(scripted(|_, _| panic!("no network")), store, false);
        assert_eq!(service.load_dataset().items.len(), 1);
        assert!(service.air_sites_local_warm(7).is_some());

        write(item_b, initial);
        assert!(service.load_dataset().item_by_bangumi_id(7).is_some());

        let updated = initial + Duration::from_secs(60);
        write(&format!("{item_a},{item_b}"), updated);
        assert_eq!(service.load_dataset().items.len(), 2);
    }

    /// Before the first parse the warm probe answers `None` (the reducer
    /// falls back to the background job that primes the memo), and after it
    /// the probe is memory-only.
    #[test]
    fn the_warm_probe_is_cold_before_the_first_parse() {
        let store = store();
        let dir = store.dir().join("bangumi-data");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("data.json"),
            r#"{"siteMeta":{},"items":[{"title":"A","sites":[{"site":"bangumi","id":"7"}]}]}"#,
        )
        .unwrap();
        let service = BgmService::new(scripted(|_, _| panic!("no network")), store, false);
        assert!(service.air_sites_local_warm(7).is_none());
        let _ = service.load_dataset();
        assert!(service.air_sites_local_warm(7).is_some());
    }

    #[test]
    fn progress_refresh_is_throttled_per_local_day() {
        let now = 1_800_000_000i64;
        let ep_calls = Arc::new(AtomicUsize::new(0));
        let counter = ep_calls.clone();
        let transport = scripted(move |req, bearer| {
            if req.url.contains("/ep") {
                counter.fetch_add(1, Ordering::SeqCst);
            }
            crate::demo::DemoTransport.send(req, bearer)
        });
        let service = service_with(transport, Some(token_of("a", "r", 9_999_999_999, 1)));

        // The first refresh of the local day fetches every watching's episodes.
        let list = service.refresh_progress_data(now).unwrap();
        let watchings = list.len();
        assert!(watchings >= 2, "the demo watching list has several entries");
        assert_eq!(ep_calls.load(Ordering::SeqCst), watchings);
        assert_eq!(
            service.cache.lock().unwrap().update_date,
            bangumi_view_logic::format::local_day_start(now)
        );

        // Same local day: the watching request still runs, but unchanged,
        // cached watchings are not fetched again.
        service.refresh_progress_data(now + 3_600).unwrap();
        assert_eq!(ep_calls.load(Ordering::SeqCst), watchings);

        // A watching whose server-side copy differs from the cached snapshot
        // is fetched once, even on the same day (the snapshot must be taken
        // before `watching()` replaces the cache copy).
        service.cache.lock().unwrap().watching[0].ep_status += 1;
        service.refresh_progress_data(now + 7_200).unwrap();
        assert_eq!(ep_calls.load(Ordering::SeqCst), watchings + 1);

        // A new local day: every watching is fetched again.
        service.refresh_progress_data(now + 2 * 86_400).unwrap();
        assert_eq!(ep_calls.load(Ordering::SeqCst), watchings * 2 + 1);
    }

    #[test]
    fn a_null_progress_answer_does_not_defeat_the_daily_gate() {
        let now = 1_800_000_000i64;
        let ep_calls = Arc::new(AtomicUsize::new(0));
        let counter = ep_calls.clone();
        let transport = scripted(move |req, bearer| {
            if req.url.contains("/ep") {
                counter.fetch_add(1, Ordering::SeqCst);
            }
            if req.url.contains("/progress?subject_id=4") {
                return Ok("null".to_string());
            }
            crate::demo::DemoTransport.send(req, bearer)
        });
        let service = service_with(transport, Some(token_of("a", "r", 9_999_999_999, 1)));

        // The first (new-day) refresh fetches every watching, including the
        // book whose /progress answer is null.
        let first = service.refresh_progress_data(now).unwrap();
        let first_eps = ep_calls.load(Ordering::SeqCst);
        assert!(first.iter().any(|w| w.subject_id == 4));
        {
            let cache = service.cache.lock().unwrap();
            assert!(
                cache.progress.contains_key(&4),
                "the null progress answer is cached under the requested id"
            );
            assert_eq!(cache.progress[&4].subject_id, 4);
        }

        // Same-day second cold start: nothing changed and every requested
        // progress record exists, so no detail request is repeated.
        service.refresh_progress_data(now + 3_600).unwrap();
        assert_eq!(
            ep_calls.load(Ordering::SeqCst),
            first_eps,
            "a null progress answer must not make every same-day cold start refetch details"
        );
    }
}
