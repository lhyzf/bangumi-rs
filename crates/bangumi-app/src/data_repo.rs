//! The bangumi-data repository: load/save the community dataset, check for
//! new versions and download updates (GitHub tags + jsDelivr).

use crate::transport::{Transport, TransportError};
use bangumi_core::api::Request;
use bangumi_core::data::season_map::{SeasonAction, SeasonIdCache, SeasonLookupResult};
use bangumi_core::data::{DataConfig, DataSet};
use std::path::PathBuf;

pub struct DataRepo<'a> {
    transport: &'a dyn Transport,
    dir: PathBuf,
}

pub enum UpdateOutcome {
    /// Already the newest version.
    UpToDate,
    /// A newer dataset was downloaded.
    Updated(String),
    /// The version check failed (rate limit etc.); a forced download may work.
    CheckFailed,
    /// A failed download retains the version discovered by the preceding check. A forced
    /// download skips that check.
    DownloadFailed {
        error: String,
        latest: Option<String>,
    },
}

impl<'a> DataRepo<'a> {
    pub fn new(transport: &'a dyn Transport, base_dir: PathBuf) -> Self {
        let dir = base_dir.join("bangumi-data");
        let _ = std::fs::create_dir_all(&dir);
        Self { transport, dir }
    }

    fn data_path(&self) -> PathBuf {
        self.dir.join("data.json")
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    fn season_cache_path(&self) -> PathBuf {
        self.dir.join("map.json")
    }

    pub fn load(&self) -> (DataSet, DataConfig) {
        let data = std::fs::read(self.data_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<DataSet>(&b).ok())
            .unwrap_or_default();
        let mut config = std::fs::read(self.config_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<DataConfig>(&b).ok())
            .unwrap_or_default();
        // Default enabled sites: every `onair` site in dataset order.
        if config.sites_enabled_order.is_empty() {
            config.sites_enabled_order = data.onair_site_keys();
        }
        (data, config)
    }

    pub fn save_config(&self, config: &DataConfig) {
        if let Ok(text) = serde_json::to_string_pretty(config) {
            let _ = crate::store::write_atomic(&self.config_path(), text.as_bytes());
        }
    }

    /// Persist media-to-season lookups in map.json.
    pub fn load_season_cache(&self) -> SeasonIdCache {
        std::fs::read(self.season_cache_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<SeasonIdCache>(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_season_cache(&self, cache: &SeasonIdCache) {
        if let Ok(text) = serde_json::to_string(cache) {
            let _ = crate::store::write_atomic(&self.season_cache_path(), text.as_bytes());
        }
    }

    /// Resolve a bilibili media id to the `bilibili://bangumi/season/{id}`
    /// season id (`BiliSeasonIdMapper.GetSeasonIdAsync`): the transport
    /// fetches `api.bilibili.com/pgc/review/user?media_id=` on a cache miss,
    /// and successes, API errors and failures all land in `map.json` so each
    /// media id is looked up at most once. `None` means "not resolvable now"
    /// (in flight, permanently gone, or the fetch failed).
    pub fn resolve_season_id(&self, cache: &mut SeasonIdCache, media_id: &str) -> Option<String> {
        match cache.request(media_id) {
            SeasonAction::Resolved(id) => {
                self.save_season_cache(cache);
                if id.is_empty() { None } else { Some(id) }
            }
            SeasonAction::InFlight => None,
            SeasonAction::Fetch => {
                let resolved = self.fetch_season_id(cache, media_id);
                self.save_season_cache(cache);
                resolved
            }
        }
    }

    fn fetch_season_id(&self, cache: &mut SeasonIdCache, media_id: &str) -> Option<String> {
        let req = Request {
            method: bangumi_core::api::Method::Get,
            url: format!("https://api.bilibili.com/pgc/review/user?media_id={media_id}"),
            form: None,
        };
        let body = match self.transport.send(&req, None) {
            Ok(body) => body,
            // Release the pending lookup after a network error so another request can
            // retry.
            Err(_) => {
                cache.complete_failure(media_id);
                return None;
            }
        };
        match bangumi_core::data::season_map::parse_season_response(&body) {
            SeasonLookupResult::Season(id) => {
                cache.complete(media_id, &id);
                Some(id)
            }
            SeasonLookupResult::ApiError(code) => {
                cache.complete_error(media_id, code);
                None
            }
            SeasonLookupResult::Invalid => {
                cache.complete_failure(media_id);
                None
            }
        }
    }

    fn latest_version(&self) -> Result<String, TransportError> {
        let req = Request {
            method: bangumi_core::api::Method::Get,
            url: "https://api.github.com/repos/bangumi-data/bangumi-data/tags".into(),
            form: None,
        };
        let body = self.transport.send(&req, None)?;
        let tags: Vec<serde_json::Value> = serde_json::from_str(&body).unwrap_or_default();
        tags.first()
            .and_then(|t| t["name"].as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| TransportError::Network("no tags".into()))
    }

    /// Check for a newer dataset and optionally download it.
    pub fn update(&self, config: &mut DataConfig, force: bool) -> UpdateOutcome {
        let latest = if force {
            None
        } else {
            match self.latest_version() {
                Ok(v) => Some(v),
                Err(_) => return UpdateOutcome::CheckFailed,
            }
        };
        if let Some(v) = &latest
            && *v == config.version
        {
            config.last_update = Some(now_iso());
            self.save_config(config);
            return UpdateOutcome::UpToDate;
        }
        let req = Request {
            method: bangumi_core::api::Method::Get,
            url: "https://cdn.jsdelivr.net/npm/bangumi-data@0.3/dist/data.json".into(),
            form: None,
        };
        // Keep the pending version visible until download succeeds. A forced run skips the
        // check.
        let pending = latest
            .as_deref()
            .filter(|v| !v.is_empty() && *v != config.version)
            .map(|v| v.to_string());
        match self.transport.send(&req, None) {
            Ok(body) => match serde_json::from_str::<DataSet>(&body) {
                Ok(data) => {
                    let _ = crate::store::write_atomic(&self.data_path(), body.as_bytes());
                    config.version = latest.unwrap_or_default();
                    config.last_update = Some(now_iso());
                    if config.sites_enabled_order.is_empty() {
                        config.sites_enabled_order = data.onair_site_keys();
                    }
                    // Remove references to sites absent from the refreshed dataset.
                    config.prune_missing_sites(&data);
                    self.save_config(config);
                    UpdateOutcome::Updated(config.version.clone())
                }
                Err(e) => UpdateOutcome::DownloadFailed {
                    error: e.to_string(),
                    latest: pending,
                },
            },
            Err(e) => UpdateOutcome::DownloadFailed {
                error: e.to_string(),
                latest: pending,
            },
        }
    }

    /// Auto-check honoring the configured interval (days).
    pub fn auto_check_due(config: &DataConfig, today: &str) -> bool {
        if !config.auto_check {
            return false;
        }
        match &config.last_update {
            Some(last) => {
                let last_day = last.get(..10).unwrap_or("1970-01-01");
                days_between(last_day, today).abs() >= config.check_interval
            }
            None => true,
        }
    }
}

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    bangumi_view_logic::format::format_js_date(secs)
}

/// Whole days between two `YYYY-MM-DD` dates (positive when `b` is later).
fn days_between(a: &str, b: &str) -> i64 {
    fn to_days(s: &str) -> i64 {
        let mut p = s.split('-');
        let y: i64 = p.next().unwrap_or("0").parse().unwrap_or(0);
        let m: i64 = p.next().unwrap_or("0").parse().unwrap_or(0);
        let d: i64 = p.next().unwrap_or("0").parse().unwrap_or(0);
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
    to_days(b) - to_days(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_math() {
        assert_eq!(days_between("2024-01-01", "2024-01-08"), 7);
        assert_eq!(days_between("2024-01-08", "2024-01-01"), -7);
    }

    /// The auto pass's gate: the switch writes these fields and the interval
    /// decides when a run is due (0 = every run).
    #[test]
    fn auto_check_respects_the_switch_and_the_interval() {
        let mut config = DataConfig::default();
        assert!(
            !DataRepo::auto_check_due(&config, "2026-12-26"),
            "off by default"
        );
        config.auto_check = true;
        assert!(
            DataRepo::auto_check_due(&config, "2026-12-26"),
            "never checked = due"
        );
        config.last_update = Some("2026-12-20T08:00".into());
        config.check_interval = 7;
        assert!(
            !DataRepo::auto_check_due(&config, "2026-12-26"),
            "inside the interval"
        );
        assert!(
            DataRepo::auto_check_due(&config, "2026-12-27"),
            "the interval elapsed"
        );
        config.check_interval = 0;
        assert!(
            DataRepo::auto_check_due(&config, "2026-12-26"),
            "0 = every run"
        );
    }

    /// A transport answering one canned body (or failing outright).
    struct StubTransport {
        body: Option<String>,
    }

    impl Transport for StubTransport {
        fn send(&self, _req: &Request, _bearer: Option<&str>) -> Result<String, TransportError> {
            self.body
                .clone()
                .ok_or_else(|| TransportError::Network("stub failure".into()))
        }
    }

    fn temp_repo_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bangumi-rs-data-repo-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn season_id_is_fetched_once_and_cached() {
        let dir = temp_repo_dir();
        let ok = StubTransport {
            body: Some(r#"{"code":0,"result":{"media":{"season_id":"88"}}}"#.into()),
        };
        let repo = DataRepo::new(&ok, dir.clone());
        let mut cache = repo.load_season_cache();
        assert_eq!(
            repo.resolve_season_id(&mut cache, "41022"),
            Some("88".into())
        );
        // Cached now: a failing transport must not be consulted again.
        let dead = StubTransport { body: None };
        let repo = DataRepo::new(&dead, dir.clone());
        assert_eq!(
            repo.resolve_season_id(&mut cache, "41022"),
            Some("88".into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn season_id_gone_is_not_retried() {
        let dir = temp_repo_dir();
        let gone = StubTransport {
            body: Some(r#"{"code":-404}"#.into()),
        };
        let repo = DataRepo::new(&gone, dir.clone());
        let mut cache = repo.load_season_cache();
        assert_eq!(repo.resolve_season_id(&mut cache, "1"), None);
        // The `[Error]-404` marker persists: no fetch on the next call.
        let dead = StubTransport { body: None };
        let repo = DataRepo::new(&dead, dir.clone());
        assert_eq!(repo.resolve_season_id(&mut cache, "1"), None);
        // ...and the cache is reloaded from `map.json` across runs.
        let repo = DataRepo::new(&dead, dir.clone());
        assert_eq!(repo.load_season_cache(), cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn season_id_network_failure_drops_the_entry() {
        let dir = temp_repo_dir();
        let dead = StubTransport { body: None };
        let repo = DataRepo::new(&dead, dir.clone());
        let mut cache = repo.load_season_cache();
        assert_eq!(repo.resolve_season_id(&mut cache, "2"), None);
        assert!(cache.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
