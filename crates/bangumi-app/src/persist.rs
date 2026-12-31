//! Flush changed cache partitions at fixed 30-second intervals and on exit.
//! Taking a snapshot clears its dirty bits under the cache lock. Failed
//! writes restore only the affected bits, preserving concurrent changes.

use crate::store::Store;
use bangumi_core::cache::Cache;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Interval between scheduled cache flushes.
pub const CACHE_FLUSH_INTERVAL: Duration = Duration::from_secs(30);

/// Schedule flushes at fixed intervals so frequent updates cannot postpone a write
/// indefinitely. Keeping the clock separate makes timing tests deterministic.
pub struct FlushSchedule {
    interval: Duration,
    next_tick: Instant,
}

impl FlushSchedule {
    /// Schedule the first tick one interval after creation.
    pub fn new(interval: Duration, now: Instant) -> Self {
        // A zero interval would spin the flush thread.
        let interval = interval.max(Duration::from_millis(1));
        Self {
            interval,
            next_tick: now + interval,
        }
    }

    /// How long until the next tick; zero once it is due.
    pub fn next_tick_in(&self, now: Instant) -> Duration {
        self.next_tick.saturating_duration_since(now)
    }

    /// Skip missed ticks after sleep. Neither a write nor a new change resets the cadence.
    pub fn advance(&mut self, now: Instant) {
        while self.next_tick <= now {
            self.next_tick += self.interval;
        }
    }
}

/// A fixed-cadence worker that flushes pending changes on drop.
pub struct CacheFlusher {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

struct Shared {
    cache: Arc<Mutex<Cache>>,
    store: Store,
    /// Stop request paired with [`Shared::signal`].
    stop: Mutex<bool>,
    signal: Condvar,
    /// Serialize writes and clears to avoid restoring deleted entries.
    io: Mutex<()>,
    /// Successful flush count.
    flushes: AtomicU64,
    companion: AtomicBool,
    delegated: AtomicBool,
}

impl Shared {
    fn new(cache: Arc<Mutex<Cache>>, store: Store) -> Arc<Self> {
        Arc::new(Self {
            cache,
            store,
            stop: Mutex::new(false),
            signal: Condvar::new(),
            io: Mutex::new(()),
            flushes: AtomicU64::new(0),
            companion: AtomicBool::new(false),
            delegated: AtomicBool::new(false),
        })
    }
}

impl CacheFlusher {
    pub(crate) fn defer_to_gui(&self) {
        self.shared.companion.store(true, Ordering::Release);
        self.shared.gui_owns_cache();
    }

    /// Start the worker with a fixed flush interval.
    pub fn spawn(cache: Arc<Mutex<Cache>>, store: Store, interval: Duration) -> Self {
        let shared = Shared::new(cache, store);
        let handle = std::thread::Builder::new()
            .name("cache-flush".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    // A write-back bug must not take the process down (the
                    // guard the image cache sweep runs under).
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        run(&shared, FlushSchedule::new(interval, Instant::now()));
                    }));
                }
            })
            .ok();
        Self { shared, handle }
    }

    /// Flush pending changes immediately. Returns true after a successful write.
    pub fn flush_now(&self) -> bool {
        flush_once(&self.shared)
    }

    /// Run `f` serialized against in-flight cache writes (the clear paths).
    pub fn run_exclusive<T>(&self, f: impl FnOnce() -> T) -> T {
        let _io = self.lock_io();
        f()
    }

    /// Completed flushes since startup.
    pub fn flush_count(&self) -> u64 {
        self.shared.flushes.load(Ordering::Relaxed)
    }

    fn lock_io(&self) -> MutexGuard<'_, ()> {
        self.shared.io.lock().unwrap()
    }
}

impl Drop for CacheFlusher {
    fn drop(&mut self) {
        {
            let mut stop = self.shared.stop.lock().unwrap();
            *stop = true;
        }
        self.shared.signal.notify_all();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        // Drop path (CLI/MCP exit, app teardown): flush whatever the timer
        // had not reached. A clean cache makes this a no-op.
        flush_once(&self.shared);
    }
}

/// The tick loop: wait for the next tick (or a stop), write a dirty cache,
/// advance the fixed cadence. The stop exit leaves the final flush to
/// [`CacheFlusher::drop`], which runs after this thread is joined.
fn run(shared: &Shared, mut schedule: FlushSchedule) {
    loop {
        {
            let mut stop = shared.stop.lock().unwrap();
            while !*stop {
                let wait = schedule.next_tick_in(Instant::now());
                if wait.is_zero() {
                    break;
                }
                let (guard, _) = shared.signal.wait_timeout(stop, wait).unwrap();
                stop = guard;
            }
            if *stop {
                return;
            }
        }
        flush_once(shared);
        schedule.advance(Instant::now());
    }
}

/// Only snapshotting and restoring failed dirty flags need the cache lock.
fn flush_once(shared: &Shared) -> bool {
    let _io = shared.io.lock().unwrap();
    if shared.gui_owns_cache() {
        return false;
    }
    let snapshot = crate::store::cache::Snapshot::take(&mut shared.cache.lock().unwrap());
    let Some(snapshot) = snapshot else {
        return false;
    };
    let failed = snapshot.write(&shared.store);
    if failed.user || failed.public {
        shared.cache.lock().unwrap().retry_changes(failed);
        return false;
    }
    shared.flushes.fetch_add(1, Ordering::Relaxed);
    true
}

impl Shared {
    // A long-lived MCP session must never overwrite a newer GUI snapshot,
    // including on exit after the window closed.
    fn gui_owns_cache(&self) -> bool {
        if !self.companion.load(Ordering::Acquire) {
            return false;
        }
        if !self.delegated.load(Ordering::Acquire)
            && self.store.path(crate::protocol::ENDPOINT_FILE).exists()
            && crate::protocol::forward_to_running(self.store.dir(), "")
        {
            self.delegated.store(true, Ordering::Release);
        }
        self.delegated.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_core::models::{Calendar, Progress, Watching};

    fn scratch(name: &str) -> (Arc<Mutex<Cache>>, Store, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("bangumi-persist-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (
            Arc::new(Mutex::new(Cache::new())),
            Store::open(dir.clone()).unwrap(),
            dir,
        )
    }

    // -- cadence (pure) -----------------------------------------------------

    #[test]
    fn the_first_tick_falls_one_interval_after_the_start() {
        let t0 = Instant::now();
        let schedule = FlushSchedule::new(Duration::from_secs(30), t0);
        assert_eq!(
            schedule.next_tick_in(t0 + Duration::from_secs(29)),
            Duration::from_secs(1)
        );
        assert!(
            schedule
                .next_tick_in(t0 + Duration::from_secs(30))
                .is_zero()
        );
    }

    #[test]
    fn the_cadence_never_resets_on_the_writes_between_ticks() {
        // A change between ticks belongs to the next scheduled write.
        let t0 = Instant::now();
        let mut schedule = FlushSchedule::new(Duration::from_secs(30), t0);
        schedule.advance(t0 + Duration::from_millis(30_010));
        assert_eq!(
            schedule.next_tick_in(t0 + Duration::from_secs(31)),
            Duration::from_secs(29)
        );
    }

    #[test]
    fn a_process_that_slept_through_windows_skips_them() {
        let t0 = Instant::now();
        let mut schedule = FlushSchedule::new(Duration::from_secs(30), t0);
        schedule.advance(t0 + Duration::from_secs(95));
        assert_eq!(
            schedule.next_tick_in(t0 + Duration::from_secs(95)),
            Duration::from_secs(25)
        );
    }

    // -- write-back (deterministic) ----------------------------------------

    #[test]
    fn changes_before_a_flush_land_together_in_one_write() {
        // 连续 N 次变更只写一次盘: one write covers every change made since
        // the last one, and a clean cache writes nothing.
        let (cache, store, dir) = scratch("merge");
        let shared = Shared::new(cache.clone(), store.clone());
        cache
            .lock()
            .unwrap()
            .update_watching(vec![Watching::default()]);
        cache
            .lock()
            .unwrap()
            .update_calendar(vec![Calendar::default()]);
        cache.lock().unwrap().update_progress(
            Progress {
                subject_id: 7,
                ..Default::default()
            },
            0,
        );

        assert!(flush_once(&shared));
        assert!(!flush_once(&shared), "a clean cache writes nothing");
        assert_eq!(shared.flushes.load(Ordering::Relaxed), 1);
        let on_disk = store.load_cache();
        assert_eq!(on_disk.watching.len(), 1);
        assert_eq!(on_disk.calendar.len(), 1);
        assert_eq!(
            on_disk.progress.len(),
            1,
            "all three changes share the write"
        );
        assert!(no_cache_temps(&store), "the atomic write leaves no temp");
        assert!(!on_disk.is_dirty(), "a loaded cache starts clean");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_write_stays_pending_for_the_next_tick() {
        let (cache, store, dir) = scratch("failed");
        let shared = Shared::new(cache.clone(), store.clone());
        // A directory at the file path makes the write fail.
        std::fs::create_dir_all(store.path("cache/user.json")).unwrap();
        cache
            .lock()
            .unwrap()
            .update_watching(vec![Watching::default()]);
        assert!(!flush_once(&shared));
        assert!(cache.lock().unwrap().is_dirty(), "the retry stays owed");
        let _ = std::fs::remove_dir_all(dir);
    }

    // -- the worker thread --------------------------------------------------

    #[test]
    fn a_burst_of_changes_lands_in_one_write() {
        // The end-to-end shape of 「静默期后落盘」: eight changes inside one
        // window merge into the single write at the tick.
        let (cache, store, dir) = scratch("burst");
        let flusher = CacheFlusher::spawn(cache.clone(), store.clone(), Duration::from_millis(150));
        for subject_id in 0..8 {
            cache.lock().unwrap().update_progress(
                Progress {
                    subject_id,
                    ..Default::default()
                },
                0,
            );
        }
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(flusher.flush_count(), 1, "8 changes, one write");
        let on_disk = store.load_cache();
        assert_eq!(on_disk.progress.len(), 8, "the write carries every change");
        // Later ticks find a clean cache and write nothing.
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(flusher.flush_count(), 1);
        drop(flusher);
        assert!(no_cache_temps(&store), "no temp left behind");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_change_before_the_tick_rides_the_same_write() {
        // Coalesce updates within one interval without postponing the scheduled write.
        let (cache, store, dir) = scratch("ride");
        let flusher = CacheFlusher::spawn(cache.clone(), store.clone(), Duration::from_millis(600));
        cache
            .lock()
            .unwrap()
            .update_watching(vec![Watching::default()]);
        std::thread::sleep(Duration::from_millis(350));
        cache
            .lock()
            .unwrap()
            .update_calendar(vec![Calendar::default()]);
        std::thread::sleep(Duration::from_millis(600)); // past the 600 ms tick
        assert_eq!(
            flusher.flush_count(),
            1,
            "both changes share the tick write"
        );
        let on_disk = store.load_cache();
        assert_eq!(on_disk.watching.len(), 1);
        assert_eq!(
            on_disk.calendar.len(),
            1,
            "the late change is in the same write"
        );
        drop(flusher);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dropping_the_flusher_writes_the_pending_changes() {
        // 退出强制 flush (Drop 兜底): nothing is lost even when the timer
        // never got a chance (CLI one-shots, MCP sessions, app teardown).
        let (cache, store, dir) = scratch("stop");
        {
            let flusher =
                CacheFlusher::spawn(cache.clone(), store.clone(), Duration::from_secs(3600));
            cache
                .lock()
                .unwrap()
                .update_watching(vec![Watching::default()]);
            assert_eq!(flusher.flush_count(), 0, "the hourly timer has not ticked");
        }
        let on_disk = store.load_cache();
        assert_eq!(
            on_disk.watching.len(),
            1,
            "the pending change lands at exit"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_clear_paths_serialize_against_in_flight_writes() {
        // An in-flight write must not restore cleared data.
        let (cache, store, dir) = scratch("clear");
        let flusher = CacheFlusher::spawn(cache.clone(), store.clone(), Duration::from_millis(50));
        cache
            .lock()
            .unwrap()
            .update_watching(vec![Watching::default()]);
        flusher.run_exclusive(|| {
            *cache.lock().unwrap() = Cache::new();
            store.delete_cache_file();
        });
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(store.cache_file_len(), 0, "no resurrection");
        drop(flusher);
        assert_eq!(store.cache_file_len(), 0, "not even at exit");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn no_cache_temps(store: &Store) -> bool {
        std::fs::read_dir(store.path("cache")).unwrap().all(|item| {
            !item
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp")
        })
    }

    /// Measure the number of writes under sustained progress updates.
    #[test]
    #[ignore = "manual smoke: waits out the real flush interval"]
    fn smoke_write_counts_over_a_burst_of_changes() {
        const CHANGES: i64 = 40;
        let change = |i: i64| Progress {
            subject_id: i,
            ..Default::default()
        };

        // Compare immediate writes to batched writes.
        let (cache, store, dir) = scratch("smoke-before");
        let shared = Shared::new(cache.clone(), store.clone());
        for i in 0..CHANGES {
            cache.lock().unwrap().update_progress(change(i), 0);
            flush_once(&shared);
        }
        let before = shared.flushes.load(Ordering::Relaxed);
        let size = store.cache_file_len();
        println!("immediate {CHANGES} changes -> {before} writes, {size} bytes at end");
        let _ = std::fs::remove_dir_all(dir);

        // Space out the changes within a single flush interval.
        let (cache, store, dir) = scratch("smoke-after");
        let flusher = CacheFlusher::spawn(cache.clone(), store.clone(), CACHE_FLUSH_INTERVAL);
        let started = Instant::now();
        for i in 0..CHANGES {
            cache.lock().unwrap().update_progress(change(i), 0);
            std::thread::sleep(Duration::from_millis(75));
        }
        // Wait past the first tick (30 s after spawn).
        std::thread::sleep(
            (CACHE_FLUSH_INTERVAL + Duration::from_secs(5)).saturating_sub(started.elapsed()),
        );
        let after = flusher.flush_count();
        let on_disk = store.load_cache();
        println!(
            "batched ({:?}) {CHANGES} changes over {:?} -> {after} writes, carried {} progress rows",
            CACHE_FLUSH_INTERVAL,
            started.elapsed(),
            on_disk.progress.len()
        );
        assert_eq!(after, 1, "one window, one write");
        assert_eq!(on_disk.progress.len() as i64, CHANGES, "nothing lost");
        drop(flusher);
        let _ = std::fs::remove_dir_all(dir);
    }
}
