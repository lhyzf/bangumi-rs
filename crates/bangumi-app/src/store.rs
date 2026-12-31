//! Settings and preferences use the roaming root on Windows. Credentials,
//! caches, logs and login handoff files stay local. macOS uses one root
//! and stores credentials in Keychain. Demo sessions have separate roots.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) mod cache;
mod mcp;
mod staging;

pub(crate) use staging::STALE_TEMP;

#[derive(Clone)]
pub struct Store {
    config: PathBuf,
    local: PathBuf,
    protection: Arc<ConfigProtection>,
}

/// Argus v0.10.1 settings/store.rs: an unreadable file may still be open
/// for writing by another program. Keep the decision across store clones,
/// independently for each file, until the profile is opened again.
#[derive(Default)]
struct ConfigProtection {
    settings: Mutex<bool>,
    preferences: Mutex<bool>,
}

/// Isolated sibling of the real profile under the same platform roots.
pub const DEMO_DIR_NAME: &str = "ltd.z19.bangumi-rs-demo";
const PROFILE: &str = "ltd.z19.bangumi-rs";

/// Both Windows channels share the same Roaming and Local profile names.
/// macOS keeps configuration and local data together in Application Support.
pub fn default_roots() -> (PathBuf, PathBuf) {
    if cfg!(target_os = "windows") {
        let config = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(PROFILE);
        // Fall back to a single writable root if LOCALAPPDATA is unavailable.
        let local = std::env::var("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join(PROFILE))
            .unwrap_or_else(|_| config.clone());
        (config, local)
    } else {
        let base = std::env::var("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support"))
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir = base.join(PROFILE);
        (dir.clone(), dir)
    }
}

/// Demo profiles use the same platform roots with a separate directory name.
pub fn demo_roots() -> (PathBuf, PathBuf) {
    let (config, local) = default_roots();
    let rename = |path: PathBuf| path.with_file_name(DEMO_DIR_NAME);
    (rename(config), rename(local))
}

/// Keep backups beside their corresponding configuration files.
fn is_config_file(name: &str) -> bool {
    name.starts_with("settings.json") || name.starts_with("preferences.json")
}

impl Store {
    fn from_roots(config: PathBuf, local: PathBuf) -> Self {
        Self {
            config,
            local,
            protection: Arc::default(),
        }
    }

    fn write_protection(&self, path: &Path) -> Option<MutexGuard<'_, bool>> {
        let flag = match path.strip_prefix(&self.config).ok()?.to_str()? {
            "settings.json" => &self.protection.settings,
            "preferences.json" => &self.protection.preferences,
            _ => return None,
        };
        Some(flag.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Open the user profile and reclaim interrupted atomic writes.
    pub fn open_default() -> io::Result<Self> {
        let (config, local) = default_roots();
        fs::create_dir_all(&config)?;
        fs::create_dir_all(&local)?;
        staging::sweep(&config);
        if local != config {
            staging::sweep(&local);
        }
        staging::sweep(&local.join("cache"));
        Ok(Self::from_roots(config, local))
    }

    /// Demo sessions create only the isolated sibling directories.
    pub fn open_default_for(demo: bool) -> io::Result<Self> {
        if !demo {
            return Self::open_default();
        }
        let (config, local) = demo_roots();
        fs::create_dir_all(&config)?;
        fs::create_dir_all(&local)?;
        Ok(Self::from_roots(config, local))
    }

    /// One directory for both roots (tests and the protocol helpers that open
    /// the directory they were handed).
    pub fn open(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self::from_roots(dir.clone(), dir))
    }

    /// The local (machine-bound) root: token, cache, bangumi-data and the
    /// callback handoff files live under it.
    pub fn dir(&self) -> &Path {
        &self.local
    }

    /// The roaming configuration root: `settings.json` and `preferences.json`.
    pub fn config_dir(&self) -> &Path {
        &self.config
    }

    pub fn path(&self, name: &str) -> PathBuf {
        if is_config_file(name) {
            self.config.join(name)
        } else {
            self.local.join(name)
        }
    }

    // -- generic JSON helpers ---------------------------------------------

    pub fn load_json<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        let path = self.path(name);
        let protected = self.write_protection(&path);
        let result = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(value) => return Some(value),
                // Repeated reads must not rename a file after a failed backup.
                Err(_) if protected.as_deref() == Some(&true) => return None,
                Err(_) => fs::rename(path, self.path(&format!("{name}.bad"))),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(e) => Err(e),
        };
        if result.is_err()
            && let Some(mut flag) = protected
        {
            *flag = true;
        }
        None
    }

    pub fn save_json<T: serde::Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
        self.write_atomic(self.path(name), &text)
    }

    /// Compact encoding for the API cache. Preferences stay human-readable.
    pub fn save_json_compact<T: serde::Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        let text = serde_json::to_vec(value).map_err(io::Error::other)?;
        self.write_atomic(self.path(name), &text)
    }

    pub fn write_atomic(&self, path: PathBuf, bytes: &[u8]) -> io::Result<()> {
        let protected = self.write_protection(&path);
        if protected.as_deref() == Some(&true) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        write_atomic(&path, bytes)
    }

    // -- opaque token blob ------------------------------------------------

    /// The Windows credential file also identifies the profile on macOS.
    pub const TOKEN_FILE: &'static str = "token.data";

    /// Protect a session using the platform vault (see [`crate::secret`]).
    pub fn save_token_blob(&self, json: &str) -> io::Result<()> {
        crate::secret::save(&self.path(Self::TOKEN_FILE), json)
    }

    pub fn load_token_blob(&self) -> Option<String> {
        crate::secret::load(&self.path(Self::TOKEN_FILE))
    }

    pub fn delete_token_blob(&self) {
        crate::secret::delete(&self.path(Self::TOKEN_FILE));
    }

    pub fn log_dir(&self) -> PathBuf {
        self.path("logs")
    }

    /// The `image-cache/` folder under the local root: remote covers and
    /// avatars, rebuildable (see [`crate::image_cache`]).
    pub fn image_cache_dir(&self) -> PathBuf {
        crate::image_cache::dir(&self.local)
    }
}

/// Replace the destination only after writing a complete file beside it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // A CLI, MCP process and GUI may write the same destination concurrently.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_extension(format!("{}.{id}.tmp", std::process::id()));
    let result = fs::write(&temp, bytes).and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("bangumi-store-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn round_trips_json_and_token() {
        let dir = scratch("round-trip");
        let store = Store::open(dir.clone()).unwrap();
        store
            .save_json("settings.json", &serde_json::json!({"a": 1}))
            .unwrap();
        let back: serde_json::Value = store.load_json("settings.json").unwrap();
        assert_eq!(back["a"], 1);
        store.save_token_blob("hello").unwrap();
        assert_eq!(store.load_token_blob().as_deref(), Some("hello"));
        store.delete_token_blob();
        assert!(store.load_token_blob().is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_config_read_is_distinct_from_a_missing_file() {
        let dir = scratch("read-error");
        let store = Store::open(dir.clone()).unwrap();
        let path = store.path("settings.json");
        fs::create_dir(&path).unwrap();
        assert!(
            store
                .load_json::<serde_json::Value>("settings.json")
                .is_none()
        );
        fs::remove_dir(&path).unwrap();
        fs::write(&path, b"{}").unwrap();
        assert!(store.write_atomic(path.clone(), b"null").is_err());
        assert_eq!(fs::read(path).unwrap(), b"{}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_backup_blocks_only_the_affected_file_for_this_session() {
        const PREFS: &str = "preferences.json";
        let dir = scratch("backup-failed");
        let store = Store::open(dir.clone()).unwrap();
        let clone = store.clone();
        let path = store.path(PREFS);
        let backup = store.path("preferences.json.bad");
        fs::write(&path, b"{").unwrap();
        fs::create_dir(&backup).unwrap();
        assert!(store.load_json::<serde_json::Value>(PREFS).is_none());
        fs::remove_dir(&backup).unwrap();

        // The window placement saver reads the file again before saving it.
        assert!(clone.load_json::<serde_json::Value>(PREFS).is_none());
        let value = serde_json::json!({"values": {}});
        assert!(clone.save_json(PREFS, &value).is_err());
        assert!(store.save_json_compact(PREFS, &value).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        assert!(!backup.exists());
        store
            .save_json("settings.json", &serde_json::json!({}))
            .unwrap();

        let reopened = Store::open(dir.clone()).unwrap();
        assert!(reopened.load_json::<serde_json::Value>(PREFS).is_none());
        assert_eq!(fs::read(backup).unwrap(), b"{");
        reopened.save_json(PREFS, &value).unwrap();
        assert_eq!(reopened.load_json(PREFS), Some(value));
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn in_place_writer_can_finish_after_a_failed_settings_backup() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;

        const SETTINGS: &str = "settings.json";
        let dir = scratch("writer");
        let store = Store::open(dir.clone()).unwrap();
        let mut writer = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(1) // FILE_SHARE_READ, without FILE_SHARE_DELETE
            .open(store.path(SETTINGS))
            .unwrap();
        writer.write_all(br#"{"themeMode":"#).unwrap();
        assert!(store.load_json::<serde_json::Value>(SETTINGS).is_none());
        writer.write_all(br#""dark"}"#).unwrap();
        drop(writer);
        let finished = serde_json::json!({"themeMode": "dark"});
        assert_eq!(store.load_json(SETTINGS), Some(finished.clone()));
        assert!(store.save_json(SETTINGS, &serde_json::json!({})).is_err());
        assert_eq!(store.load_json(SETTINGS), Some(finished));
        assert!(!store.path("settings.json.bad").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tokens_use_the_platform_vault() {
        let dir = scratch("token-name");
        let store = Store::open(dir.clone()).unwrap();
        store.save_token_blob("hello").unwrap();
        // macOS keeps the token in the Keychain and leaves no file at all;
        // file-backed platforms hold the sealed blob in token.data.
        #[cfg(target_os = "macos")]
        assert!(
            !dir.join("token.data").exists(),
            "the Keychain vault leaves no file"
        );
        #[cfg(not(target_os = "macos"))]
        {
            assert!(dir.join("token.data").exists(), "the blob is token.data");
            // What is on disk is a sealed blob, not parseable JSON.
            let bytes = fs::read(dir.join("token.data")).unwrap();
            assert!(serde_json::from_slice::<serde_json::Value>(&bytes).is_err());
        }
        store.delete_token_blob();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn config_files_route_to_the_config_root() {
        let (config, local) = (scratch("split-config"), scratch("split-local"));
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&local).unwrap();
        let store = Store::from_roots(config.clone(), local.clone());
        store
            .save_json("settings.json", &serde_json::json!({"a": 1}))
            .unwrap();
        store
            .save_json("preferences.json", &serde_json::json!({"b": 2}))
            .unwrap();
        fs::create_dir_all(store.path("cache")).unwrap();
        store
            .save_json("cache/user.json", &serde_json::json!({}))
            .unwrap();
        store.save_token_blob("tok").unwrap();
        assert!(config.join("settings.json").exists());
        assert!(config.join("preferences.json").exists());
        assert!(local.join("cache/user.json").exists());
        // The token routes to the local root's vault: a file on file-backed
        // platforms, the Keychain (no file) on macOS.
        #[cfg(not(target_os = "macos"))]
        assert!(local.join("token.data").exists());
        #[cfg(target_os = "macos")]
        assert!(!local.join("token.data").exists());
        assert!(!local.join("settings.json").exists());
        assert!(!config.join("cache").exists());
        store.delete_token_blob();
        let _ = fs::remove_dir_all(config);
        let _ = fs::remove_dir_all(local);
    }

    #[test]
    fn write_atomic_leaves_no_temp_behind() {
        let dir = scratch("atomic");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.json");
        write_atomic(&path, b"{}").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn all_channels_use_the_same_profile_names() {
        let (config, local) = default_roots();
        for path in [config, local] {
            assert!(path.ends_with("ltd.z19.bangumi-rs"));
        }
        assert_eq!(DEMO_DIR_NAME, format!("{PROFILE}-demo"));
    }

    #[test]
    fn the_demo_profile_is_an_isolated_sibling_of_the_real_roots() {
        let (config, local) = default_roots();
        let (demo_config, demo_local) = demo_roots();
        assert_ne!(
            demo_config, config,
            "the demo profile is not the real config root"
        );
        assert_ne!(
            demo_local, local,
            "the demo profile is not the real local root"
        );
        assert_eq!(
            demo_config.parent(),
            config.parent(),
            "same platform parent directory"
        );
        assert_eq!(
            demo_local.parent(),
            local.parent(),
            "same platform parent directory"
        );
        assert_eq!(
            demo_config.file_name().and_then(|n| n.to_str()),
            Some(DEMO_DIR_NAME)
        );
        assert_eq!(
            demo_local.file_name().and_then(|n| n.to_str()),
            Some(DEMO_DIR_NAME)
        );
        if config == local {
            assert_eq!(
                demo_config, demo_local,
                "a single-root platform keeps one demo root"
            );
        }
    }
}
