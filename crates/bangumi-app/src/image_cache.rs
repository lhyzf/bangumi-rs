//! Disk cache for covers and avatars. Downloads of the same URL share one result.
//! Entries follow the response lifetime and the oldest are evicted at the size limit.
//! Disk errors fall through to the network. Clearing the API cache also clears images.

use crate::store::STALE_TEMP;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod policy;
pub use policy::CachePolicy;

/// Directory under the local data root.
pub const DIR_NAME: &str = "image-cache";

/// Fallback when the server supplies no freshness lifetime.
pub const ENTRY_TTL: Duration = Duration::from_secs(24 * 60 * 60);

// Keep the deadline and payload in one atomic replacement. The modification
// time remains the download time for capacity eviction.
const MAGIC: [u8; 4] = *b"BGI1";
const HEADER_LEN: u64 = 12;

/// Evict the oldest entries first when the cache exceeds its budget.
pub const MAX_CACHE_BYTES: u64 = 256 * 1024 * 1024;

/// Never store a single image larger than this (GPUI refuses remote images
/// past 32 MiB anyway, `elements/img.rs::MAX_REMOTE_IMAGE_BYTES`).
pub const MAX_ENTRY_BYTES: u64 = 32 * 1024 * 1024;

/// Sweep once this much has been written since the last one.
const SWEEP_AFTER_BYTES: u64 = 64 * 1024 * 1024;

/// The cache directory under the local data root.
pub fn dir(local_root: &Path) -> PathBuf {
    local_root.join(DIR_NAME)
}

/// The stable cache key of a URL: FNV-1a 128 as 32 lower-case hex digits.
/// Pure integer math over UTF-8 bytes — the same value on every platform and
/// Rust version (unlike `DefaultHasher`, which is not a stability contract).
pub fn cache_key(url: &str) -> String {
    const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
    const PRIME: u128 = 0x0000000001000000000000000000013b;
    let mut hash = OFFSET;
    for byte in url.as_bytes() {
        hash ^= *byte as u128;
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:032x}")
}

/// The deadline header precedes the image, so the URL's image extension
/// would misidentify the file to external viewers.
fn file_name(url: &str) -> String {
    cache_key(url) + ".cache"
}

/// Whether the bytes are an image GPUI can draw. This mirrors the decode
/// gate of `img()` (`elements/img.rs::ImageAssetLoader`): the `image` crate
/// for raster formats, an SVG render when the format is unknown. SVG cannot
/// be checked without the renderer, so it passes on a structural sniff; the
/// gate exists to keep error pages and truncated downloads out of the cache
/// (and to spot a corrupt entry on read).
pub fn decodes(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if image::guess_format(bytes).is_ok() {
        return image::load_from_memory(bytes).is_ok();
    }
    std::str::from_utf8(bytes).is_ok_and(|text| text.contains("<svg"))
}

/// Total size of the cache directory's files (for the 「用户缓存」 readout).
pub fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
}

/// Empty the cache directory (the 「清除缓存」 button), keeping the directory.
pub fn clear(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let _ = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
    }
}

/// What one [`ImageCache::sweep_now`] pass removed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Sweep {
    pub expired: u64,
    pub stale_temps: u64,
    pub evicted: u64,
    pub bytes_freed: u64,
}

/// Sweep expired images and stale temporary files before capacity eviction.
fn sweep(dir: &Path, now: SystemTime, max_bytes: u64) -> Sweep {
    let mut outcome = Sweep::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return outcome;
    };
    let mut kept: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let modified = meta.modified().unwrap_or(now);
        let age = now.duration_since(modified).unwrap_or_default();
        if name.ends_with(".tmp") {
            // Fresh temporary files can still belong to an active writer.
            if age > STALE_TEMP && fs::remove_file(&path).is_ok() {
                outcome.stale_temps += 1;
                outcome.bytes_freed += meta.len();
            }
            continue;
        }
        if meta.len() <= HEADER_LEN || matches!(open_fresh(&path, now), Ok(None)) {
            if fs::remove_file(&path).is_ok() {
                outcome.expired += 1;
                outcome.bytes_freed += meta.len();
            }
            continue;
        }
        kept.push((path, meta.len(), modified));
    }
    // Capacity ceiling: oldest downloads out first (a hit does not refresh
    // the timestamp, matching the toolkit's DateModified judgement).
    let mut total: u64 = kept.iter().map(|(_, len, _)| *len).sum();
    if total > max_bytes {
        kept.sort_by_key(|(_, _, modified)| *modified);
        for (path, len, _) in kept {
            if total <= max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total -= len;
                outcome.evicted += 1;
                outcome.bytes_freed += len;
            }
        }
    }
    outcome
}

/// Why a fetch produced no image. `status` is 0 for transport failures;
/// `body` carries the response body of an HTTP error (the caller may surface
/// it the way GPUI reports `BadStatus`), and `message` is a short description
/// without URLs or raw exception text — safe for logs and error outputs.
#[derive(Clone, Debug)]
pub struct FetchError {
    pub status: u16,
    pub body: Vec<u8>,
    pub message: String,
}

impl FetchError {
    pub fn new(status: u16, body: Vec<u8>, message: impl Into<String>) -> Self {
        Self {
            status,
            body,
            message: message.into(),
        }
    }

    /// A transport-level failure (no HTTP response).
    pub fn transport(message: impl Into<String>) -> Self {
        Self::new(0, Vec::new(), message)
    }

    /// The fetch closure panicked; the panic is caught and reported.
    pub fn panicked() -> Self {
        Self::transport("image fetch panicked")
    }
}

/// Counters for diagnostics (the smoke test's load-source evidence).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub writes: u64,
    pub corrupt: u64,
}

/// The disk cache of remote images, keyed by URL. Cheap to construct over any
/// directory; [`ImageCache::new`] additionally sweeps in the background.
pub struct ImageCache {
    dir: PathBuf,
    max_age: Duration,
    max_bytes: u64,
    flights: Mutex<HashMap<String, Arc<Flight>>>,
    bytes_since_sweep: AtomicU64,
    hits: AtomicU64,
    misses: AtomicU64,
    writes: AtomicU64,
    corrupt: AtomicU64,
}

/// The shared state of one in-flight load (the toolkit's `_concurrentTasks`
/// entry): `None` while the leader loads, the outcome for every waiter after.
#[derive(Default)]
struct Flight {
    state: Mutex<Option<FlightOutcome>>,
    done: Condvar,
}

type FlightOutcome = Result<Arc<[u8]>, Arc<FetchError>>;

impl ImageCache {
    /// The cache under `dir` with the shipped limits; expired entries and
    /// stale temps are swept on a background thread at startup.
    pub fn new(dir: PathBuf) -> Arc<Self> {
        let cache = Self::with_limits(dir, ENTRY_TTL, MAX_CACHE_BYTES);
        let (dir, max_bytes) = (cache.dir.clone(), cache.max_bytes);
        std::thread::spawn(move || {
            // A cleanup bug must not take the process down.
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
                let _ = sweep(&dir, SystemTime::now(), max_bytes);
            }));
        });
        cache
    }

    /// The cache with explicit limits (tests, embedders that sweep themselves).
    pub fn with_limits(dir: PathBuf, max_age: Duration, max_bytes: u64) -> Arc<Self> {
        Arc::new(Self {
            dir,
            max_age,
            max_bytes,
            flights: Mutex::new(HashMap::new()),
            bytes_since_sweep: AtomicU64::new(0),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            writes: AtomicU64::new(0),
            corrupt: AtomicU64::new(0),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The cached bytes of `url`, or `None` on a miss. An entry that expired
    /// (or no longer decodes) is deleted and reported as a miss — the next
    /// load fetches it again.
    pub fn read(&self, url: &str) -> Option<Vec<u8>> {
        self.read_at(url, SystemTime::now())
    }

    fn read_at(&self, url: &str, now: SystemTime) -> Option<Vec<u8>> {
        let path = self.dir.join(file_name(url));
        let Some(file) = open_fresh(&path, now).ok()? else {
            let _ = fs::remove_file(&path);
            return None;
        };
        let mut bytes = Vec::new();
        file.take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES || !decodes(&bytes) {
            // Corrupt or truncated on disk: self-heal by dropping it.
            self.corrupt.fetch_add(1, Ordering::Relaxed);
            trace("corrupt", &cache_key(url));
            let _ = fs::remove_file(&path);
            return None;
        }
        self.hits.fetch_add(1, Ordering::Relaxed);
        trace("hit", &cache_key(url));
        Some(bytes)
    }

    /// Store the bytes of `url` atomically. Undecodable or oversized payloads
    /// (error pages, truncated downloads) are not stored; an existing entry
    /// is left alone.
    pub fn store(&self, url: &str, bytes: &[u8]) {
        self.store_with_policy(url, bytes, CachePolicy::Default);
    }

    fn store_with_policy(&self, url: &str, bytes: &[u8], policy: CachePolicy) {
        let deadline = match policy {
            CachePolicy::Skip => return,
            CachePolicy::Until(end) => end,
            CachePolicy::Default => {
                let Some(end) = SystemTime::now().checked_add(self.max_age) else {
                    return;
                };
                end
            }
        };
        if bytes.is_empty()
            || bytes.len() as u64 > MAX_ENTRY_BYTES
            || !decodes(bytes)
            || deadline <= SystemTime::now()
        {
            return;
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let path = self.dir.join(file_name(url));
        if write_entry(&path, bytes, deadline).is_err() {
            return;
        }
        self.writes.fetch_add(1, Ordering::Relaxed);
        trace("write", &cache_key(url));
        let added = bytes.len() as u64 + HEADER_LEN;
        if self.bytes_since_sweep.fetch_add(added, Ordering::Relaxed) + added > SWEEP_AFTER_BYTES {
            self.bytes_since_sweep.store(0, Ordering::Relaxed);
            let _ = sweep(&self.dir, SystemTime::now(), self.max_bytes);
        }
    }

    /// Load `url` through the cache chain — memory (the caller's decoded
    /// asset cache) → disk → `fetch` — with concurrent loads of one URL
    /// sharing a single fetch (the toolkit's `_concurrentTasks` semantics).
    ///
    /// Runs on the caller's thread; `fetch` should do its blocking work the
    /// way the HTTP client does (on a worker thread). A panic in `fetch` is
    /// caught and reported as [`FetchError::panicked`].
    pub fn load_with<F>(&self, url: &str, fetch: F) -> Result<Vec<u8>, FetchError>
    where
        F: FnOnce() -> Result<Vec<u8>, FetchError>,
    {
        self.load_with_policy(url, || fetch().map(|bytes| (bytes, CachePolicy::Default)))
    }

    /// Use the server's policy for the disk copy, sharing the download even
    /// when the response cannot be reused for future requests.
    pub fn load_with_policy<F>(&self, url: &str, fetch: F) -> Result<Vec<u8>, FetchError>
    where
        F: FnOnce() -> Result<(Vec<u8>, CachePolicy), FetchError>,
    {
        let (flight, leader) = {
            let mut flights = self.flights.lock().unwrap();
            match flights.entry(url.to_string()) {
                std::collections::hash_map::Entry::Occupied(entry) => (entry.get().clone(), false),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let flight = Arc::new(Flight::default());
                    entry.insert(flight.clone());
                    (flight, true)
                }
            }
        };
        let outcome: FlightOutcome = if leader {
            let outcome =
                match std::panic::catch_unwind(AssertUnwindSafe(|| self.load_once(url, fetch))) {
                    Ok(result) => result.map(Arc::from).map_err(Arc::new),
                    Err(_) => Err(Arc::new(FetchError::panicked())),
                };
            // Publish before leaving the map, so a late arrival that finds
            // this flight still gets the shared outcome.
            *flight.state.lock().unwrap() = Some(outcome.clone());
            flight.done.notify_all();
            self.flights.lock().unwrap().remove(url);
            outcome
        } else {
            let mut state = flight.state.lock().unwrap();
            while state.is_none() {
                state = flight.done.wait(state).unwrap();
            }
            state.clone().unwrap()
        };
        outcome
            .map(|bytes| bytes.to_vec())
            .map_err(|error| (*error).clone())
    }

    /// The chain below the single flight: disk first, network second, a
    /// successful download stored for the runs to come.
    fn load_once<F>(&self, url: &str, fetch: F) -> Result<Vec<u8>, FetchError>
    where
        F: FnOnce() -> Result<(Vec<u8>, CachePolicy), FetchError>,
    {
        if let Some(bytes) = self.read(url) {
            return Ok(bytes);
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        trace("miss", &cache_key(url));
        let (bytes, policy) = fetch()?;
        self.store_with_policy(url, &bytes, policy);
        Ok(bytes)
    }

    /// Run one cleanup pass now (expired entries, stale temps, capacity).
    pub fn sweep_now(&self) -> Sweep {
        self.bytes_since_sweep.store(0, Ordering::Relaxed);
        sweep(&self.dir, SystemTime::now(), self.max_bytes)
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            writes: self.writes.load(Ordering::Relaxed),
            corrupt: self.corrupt.load(Ordering::Relaxed),
        }
    }
}

/// The file cursor is positioned at the image on success. An unreadable
/// file is distinct from an invalid entry that can safely be discarded.
fn open_fresh(path: &Path, now: SystemTime) -> io::Result<Option<fs::File>> {
    let mut file = fs::File::open(path)?;
    let mut header = [0u8; HEADER_LEN as usize];
    if let Err(error) = file.read_exact(&mut header) {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            return Ok(None);
        }
        return Err(error);
    }
    let deadline = u64::from_le_bytes(header[4..].try_into().expect("fixed header"));
    let now = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    Ok((header[..4] == MAGIC && now < u128::from(deadline)).then_some(file))
}

/// Temp file + rename (the `store::write_atomic` convention) under a
/// per-process temp name, so two instances caching the same URL cannot
/// interleave writes into one temp file. Crash leftovers end in `*.tmp` and
/// are swept like any other staging file.
fn write_entry(path: &Path, bytes: &[u8], deadline: SystemTime) -> io::Result<()> {
    let millis = deadline
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let millis = u64::try_from(millis).map_err(|_| io::ErrorKind::InvalidInput)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create(&temp)?;
    file.write_all(&MAGIC)?;
    file.write_all(&millis.to_le_bytes())?;
    file.write_all(bytes)?;
    drop(file);
    fs::rename(&temp, path)?;
    Ok(())
}

/// Opt-in diagnostics (`BANGUMI_IMAGE_CACHE_LOG` set): one line per cache
/// event. Keys are hashes — never URLs — so logs stay free of addresses,
/// query strings and account data.
fn trace(event: &str, key: &str) {
    if std::env::var_os("BANGUMI_IMAGE_CACHE_LOG").is_some() {
        eprintln!("[image-cache] {event} {key}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;
    use std::sync::Barrier;
    use std::sync::atomic::AtomicUsize;

    const URL: &str = "https://lain.bgm.tv/r/400/pic/cover/l/12/34/56789.jpg";
    const OTHER: &str = "https://lain.bgm.tv/r/400/pic/cover/l/98/76/54321.png";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bangumi-image-cache-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png_bytes() -> Vec<u8> {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([10, 20, 30, 255])));
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn cache_at(name: &str) -> (PathBuf, Arc<ImageCache>) {
        let dir = scratch(name);
        let cache = ImageCache::with_limits(dir.clone(), ENTRY_TTL, MAX_CACHE_BYTES);
        (dir, cache)
    }

    fn backdate(path: &Path, age: Duration) {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - age).unwrap();
    }

    #[test]
    fn cache_and_renderer_share_the_web_and_application_codecs() {
        use ImageFormat::{Bmp, Gif, Ico, Jpeg, Png, WebP};
        for format in [Bmp, Gif, Ico, Jpeg, Png, WebP] {
            let mut out = Cursor::new(Vec::new());
            // Windows icons carry an alpha channel. JPEG cannot encode it.
            let image = if format == Jpeg {
                DynamicImage::new_rgb8(2, 2)
            } else {
                DynamicImage::new_rgba8(2, 2)
            };
            image.write_to(&mut out, format).unwrap();
            assert!(decodes(out.get_ref()), "{format:?}");
        }
        assert!(decodes(br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#));
        // Apple platform dependencies also request codecs for the pasteboard.
        #[cfg(target_os = "windows")]
        for format in ImageFormat::all() {
            assert_eq!(
                format.reading_enabled(),
                matches!(format, Bmp | Gif | Ico | Jpeg | Png | WebP),
                "{format:?}"
            );
        }
    }

    #[test]
    fn keys_are_stable_and_cache_names_are_independent_of_image_format() {
        // Fixed vectors: the same URL must map to the same file on every
        // platform and Rust version.
        assert_eq!(
            cache_key("https://lain.bgm.tv/r/400/pic/cover/l/12/34/56789.jpg"),
            "04c92f6a4f0b7606a5d579e059ddc2d1"
        );
        assert_eq!(cache_key(""), "6c62272e07bb014262b821756295c58d");
        for url in [
            URL,
            OTHER,
            "https://example.com/cover.JPG?size=400",
            "https://example.com/avatar.svg",
            "https://example.com/a.b/avatar",
        ] {
            assert_eq!(file_name(url), format!("{}.cache", cache_key(url)));
        }
    }

    #[test]
    fn stores_atomically_and_reads_back() {
        let (dir, cache) = cache_at("atomic");
        let png = png_bytes();
        cache.store(URL, &png);
        assert_eq!(cache.read(URL).as_deref(), Some(png.as_slice()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let entry = fs::read(dir.join(format!("{}.cache", cache_key(URL)))).unwrap();
        assert_eq!(entry[..4], MAGIC);
        assert_eq!(&entry[HEADER_LEN as usize..], png);
        assert_eq!(dir_size(&dir), png.len() as u64 + HEADER_LEN);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn response_deadlines_survive_restart_and_apply_to_reads_and_sweeps() {
        let (dir, cache) = cache_at("deadlines");
        let png = png_bytes();
        let now = SystemTime::now();
        let short = now + Duration::from_secs(60);
        let long = now + ENTRY_TTL * 7;
        for (url, deadline) in [(URL, short), (OTHER, long)] {
            let bytes = cache
                .load_with_policy(url, || Ok((png.clone(), CachePolicy::Until(deadline))))
                .unwrap();
            assert_eq!(bytes, png);
        }
        drop(cache);
        let reopened = ImageCache::with_limits(dir.clone(), ENTRY_TTL, MAX_CACHE_BYTES);
        assert_eq!(reopened.read_at(URL, now), Some(png.clone()));
        assert_eq!(sweep(&dir, short, MAX_CACHE_BYTES).expired, 1);
        assert!(!dir.join(file_name(URL)).exists());
        assert_eq!(reopened.read_at(OTHER, now + ENTRY_TTL * 2), Some(png));
        assert_eq!(reopened.read_at(OTHER, long), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn non_reusable_responses_still_reach_the_caller() {
        let (dir, cache) = cache_at("no-store");
        let png = png_bytes();
        for policy in [CachePolicy::Skip, CachePolicy::Until(UNIX_EPOCH)] {
            let bytes = cache
                .load_with_policy(URL, || Ok((png.clone(), policy)))
                .unwrap();
            assert_eq!(bytes, png);
            assert_eq!(dir_size(&dir), 0);
        }
        assert_eq!(cache.stats().misses, 2);
        assert_eq!(cache.stats().writes, 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_decodable_images_are_stored() {
        let (dir, cache) = cache_at("decodable");
        cache.store(URL, b"<html>502 from the image host</html>");
        cache.store(URL, b"");
        assert!(
            fs::read_dir(&dir).unwrap().next().is_none(),
            "error pages never reach the cache"
        );
        let png = png_bytes();
        cache.store(URL, &png);
        // A later undecodable payload leaves the good entry alone.
        let mut truncated = png.clone();
        truncated.truncate(png.len() / 2);
        cache.store(URL, &truncated);
        assert_eq!(cache.read(URL).as_deref(), Some(png.as_slice()));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_corrupt_entry_is_deleted_and_refetched() {
        let (dir, cache) = cache_at("self-heal");
        let png = png_bytes();
        cache.store(URL, &png);
        // Truncated on disk: the magic bytes survive but decoding fails.
        let mut truncated = png.clone();
        truncated.truncate(png.len() / 2);
        write_entry(
            &dir.join(file_name(URL)),
            &truncated,
            SystemTime::now() + ENTRY_TTL,
        )
        .unwrap();

        assert!(cache.read(URL).is_none(), "decode failure is a miss");
        assert!(
            !dir.join(file_name(URL)).exists(),
            "the corrupt entry is deleted"
        );
        let calls = AtomicUsize::new(0);
        let fetched = cache
            .load_with(URL, || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(png.clone())
            })
            .unwrap();
        assert_eq!(fetched, png);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(decodes(&cache.read(URL).unwrap()), "stored copy is valid");
        // The healed entry is a hit — no second fetch.
        cache
            .load_with(URL, || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(png.clone())
            })
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn expired_and_empty_entries_are_swept() {
        let (dir, cache) = cache_at("expiry");
        write_entry(&dir.join(file_name(URL)), &png_bytes(), UNIX_EPOCH).unwrap();
        fs::write(dir.join(file_name(OTHER)), b"").unwrap();

        let outcome = cache.sweep_now();
        assert_eq!(outcome.expired, 2);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        assert_eq!(cache.read(URL), None, "an expired entry is a miss");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn read_drops_an_entry_past_the_ttl() {
        let (dir, cache) = cache_at("ttl-read");
        cache.store(URL, &png_bytes());
        assert!(cache.read_at(URL, SystemTime::now() + ENTRY_TTL).is_none());
        assert!(!dir.join(file_name(URL)).exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn capacity_evicts_the_oldest_entries() {
        let png = png_bytes();
        let cap = (png.len() as u64 + HEADER_LEN) * 2 + 1;
        let dir = scratch("capacity");
        let cache = ImageCache::with_limits(dir.clone(), ENTRY_TTL, cap);
        cache.store(URL, &png);
        cache.store(OTHER, &png);
        cache.store("https://example.com/new.png", &png);
        backdate(&dir.join(file_name(URL)), Duration::from_secs(3 * 60 * 60));
        backdate(
            &dir.join(file_name(OTHER)),
            Duration::from_secs(2 * 60 * 60),
        );

        let outcome = cache.sweep_now();
        assert_eq!(outcome.evicted, 1, "the oldest download goes first");
        assert!(!dir.join(file_name(URL)).exists());
        assert!(dir.join(file_name(OTHER)).exists());
        assert!(dir.join(file_name("https://example.com/new.png")).exists());
        assert!(dir_size(&dir) <= cap);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_atomic_write_temps_are_swept() {
        let (dir, cache) = cache_at("temps");
        cache.store(URL, &png_bytes());
        let stale = dir.join("leftover.1234.tmp");
        fs::write(&stale, b"half-written").unwrap();
        backdate(&stale, Duration::from_secs(2 * 60 * 60));
        let fresh = dir.join("inflight.5678.tmp");
        fs::write(&fresh, b"writer in flight").unwrap();

        let outcome = cache.sweep_now();
        assert_eq!(outcome.stale_temps, 1);
        assert!(!stale.exists());
        assert!(fresh.exists(), "a fresh temp belongs to a live writer");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn concurrent_loads_share_one_fetch() {
        let (dir, cache) = cache_at("single-flight");
        let png = png_bytes();
        let calls = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let cache = cache.clone();
                let png = png.clone();
                let calls = calls.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    let got = cache
                        .load_with(URL, || {
                            calls.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(Duration::from_millis(100));
                            Ok(png.clone())
                        })
                        .unwrap();
                    assert_eq!(got, png);
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "one download for eight loads"
        );

        // The next load is a disk hit — the fetch must not run again.
        cache
            .load_with(URL, || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(png.clone())
            })
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let stats = cache.stats();
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.writes, 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_panicking_fetch_does_not_block_a_retry() {
        let (dir, cache) = cache_at("panic");
        let error = cache.load_with(URL, || -> Result<Vec<u8>, FetchError> {
            panic!("boom");
        });
        assert_eq!(error.unwrap_err().message, "image fetch panicked");
        assert!(!dir.join(file_name(URL)).exists());

        // A failed flight must not stay in the map and poison later loads.
        let png = png_bytes();
        assert_eq!(cache.load_with(URL, || Ok(png.clone())).unwrap(), png);
        assert_eq!(cache.read(URL).as_deref(), Some(png.as_slice()));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn clear_empties_the_directory() {
        let (dir, cache) = cache_at("clear");
        cache.store(URL, &png_bytes());
        fs::write(dir.join("leftover.tmp"), b"t").unwrap();
        clear(&dir);
        assert!(dir.exists(), "the directory itself stays");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }
}
