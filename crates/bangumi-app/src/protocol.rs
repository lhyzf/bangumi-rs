//! OAuth handoff for bangumi-rs://authorize. Windows forwards the URI to the
//! pending instance via loopback. macOS delivers openURLs to the app bundle.
//! Never log callback URLs because they contain a one-time code.

use bangumi_core::models::{CollectionStatusType, EpStatusType, SubjectType};
use serde::{Deserialize, Serialize};
use std::fs::{File, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::store::Store;

/// The scheme of the registered redirect (`bangumi-rs://authorize`).
pub const SCHEME: &str = "bangumi-rs";
/// The per-user data file naming the live handoff endpoint.
pub const ENDPOINT_FILE: &str = "redirect-endpoint.json";
const INSTANCE_LOCK: &str = "gui.lock";
const ACTIVATE: &str = "activate";
const CHANGE: &str = "change ";
const MAX_MESSAGE: u64 = 64 * 1024;
/// The per-user data file naming the login attempt waiting for its redirect.
///
/// Windows starts the scheme handler as a fresh process, so the process that
/// receives the redirect is not the one whose `LoginFlow` holds the CSRF
/// `state`. The attempt is parked here when the browser is opened and read
/// back by the callback process, so the echoed state is checked against the
/// attempt that actually asked for it instead of being skipped.
pub const PENDING_LOGIN_FILE: &str = "login-pending.json";
/// The bundle identifier claiming the scheme on macOS (a synthesized dev
/// bundle uses the same id, so registration stays idempotent).
#[cfg(target_os = "macos")]
const HANDLER_BUNDLE_ID: &str = "rs.bangumi.desktop";

/// The login attempt waiting for its redirect. `state` is the per-attempt
/// CSRF nonce the browser is expected to echo back. It is a capability for
/// this one attempt, not a credential: nothing here is logged.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingLogin {
    pub state: String,
    /// When the attempt began (Unix seconds), for diagnostics.
    pub since: i64,
}

/// Park the CSRF `state` of a login attempt so a callback delivered to a
/// fresh process (Windows) can still validate it. Errors are ignored: a
/// read-only data directory must not stop the browser from opening, and the
/// in-process flow still carries its own state.
pub fn remember_pending_login(dir: &Path, state: &str, now: i64) {
    let pending = PendingLogin {
        state: state.to_owned(),
        since: now,
    };
    if let Ok(store) = Store::open(dir.to_path_buf()) {
        let _ = store.save_json(PENDING_LOGIN_FILE, &pending);
    }
}

/// The login attempt waiting for its redirect, if one was parked.
pub fn pending_login(dir: &Path) -> Option<PendingLogin> {
    Store::open(dir.to_path_buf())
        .ok()?
        .load_json::<PendingLogin>(PENDING_LOGIN_FILE)
}

/// Drop the parked attempt: it was spent, refused, cancelled or superseded.
pub fn forget_pending_login(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(PENDING_LOGIN_FILE));
}

/// Confirmed local writes only. Never send credentials, comments or user profiles.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountChange {
    pub user_id: i64,
    pub subject_id: i64,
    pub change: Change,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Collection {
        kind: SubjectType,
        status: CollectionStatusType,
        rating: i64,
        chapters: i64,
        volumes: i64,
    },
    Episode {
        id: i64,
        status: EpStatusType,
    },
}

impl AccountChange {
    pub fn send(&self, dir: &Path) -> bool {
        serde_json::to_string(self)
            .is_ok_and(|json| forward_to_running(dir, &format!("{CHANGE}{json}")))
    }
}

/// Where a freshly launched process hands its redirect: the UI drains this on
/// its quarter-second clock and reduces each URL into the login flow.
#[derive(Clone, Default)]
pub struct RedirectInbox {
    queue: Arc<Mutex<Vec<String>>>,
    changes: Arc<Mutex<Vec<AccountChange>>>,
    activate: Arc<AtomicBool>,
    /// Set on an instance that does **not** own the callback endpoint: a
    /// redirect reaching it is handed to the owning instance instead of being
    /// consumed here (a scheme launch of the handler while the user's window
    /// is a different process — the macOS dev-build case).
    handoff: Arc<Mutex<Option<PathBuf>>>,
}

impl RedirectInbox {
    fn receive_change(&self, message: &str) -> bool {
        let Some(change) = message
            .strip_prefix(CHANGE)
            .and_then(|json| serde_json::from_str::<AccountChange>(json).ok())
        else {
            return false;
        };
        if change.user_id <= 0
            || change.subject_id <= 0
            || matches!(change.change, Change::Episode { id, .. } if id <= 0)
        {
            return false;
        }
        let mut queue = self.changes.lock().unwrap();
        if queue.len() >= 1024 {
            return false;
        }
        queue.push(change);
        true
    }

    pub fn take_changes(&self) -> Vec<AccountChange> {
        std::mem::take(&mut *self.changes.lock().unwrap())
    }

    pub fn request_activation(&self) {
        self.activate.store(true, Ordering::Release);
    }

    pub fn take_activation(&self) -> bool {
        self.activate.swap(false, Ordering::AcqRel)
    }

    /// The process-wide inbox (the URL callbacks and the handoff listener
    /// both feed it). Tests build their own with [`Default`].
    pub fn shared() -> &'static RedirectInbox {
        static SHARED: OnceLock<RedirectInbox> = OnceLock::new();
        SHARED.get_or_init(RedirectInbox::default)
    }

    /// Mark this instance secondary: redirects arriving here go to the
    /// instance owning the endpoint under `dir`.
    pub fn hand_off_to(&self, dir: PathBuf) {
        *self.handoff.lock().expect("redirect inbox lock") = Some(dir);
    }

    /// Queue one redirect URL, or — from a secondary instance — hand it to the
    /// owning one. Reports whether this instance should handle it. Never
    /// logged: the URL carries the authorization code (see the module note).
    pub fn push(&self, url: String) -> bool {
        let handoff = self.handoff.lock().expect("redirect inbox lock").clone();
        if let Some(dir) = handoff
            && forward_to_running(&dir, &url)
        {
            return false;
        }
        self.queue.lock().expect("redirect inbox lock").push(url);
        true
    }

    /// Take everything queued so far.
    pub fn drain(&self) -> Vec<String> {
        std::mem::take(&mut *self.queue.lock().expect("redirect inbox lock"))
    }
}

/// The handoff endpoint of one running instance, as saved in
/// `redirect-endpoint.json`. `nonce` is the per-process capability token the
/// listener checks before accepting anything.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Endpoint {
    pub port: u16,
    pub nonce: String,
}

fn endpoint_path(dir: &Path) -> PathBuf {
    dir.join(ENDPOINT_FILE)
}

fn load_endpoint(dir: &Path) -> Option<Endpoint> {
    Store::open(dir.to_path_buf())
        .ok()?
        .load_json::<Endpoint>(ENDPOINT_FILE)
}

/// The loopback listener of the primary instance. A process started fresh by
/// the scheme redirect forwards its URL here (and exits); the listener feeds
/// the [`RedirectInbox`] the UI drains.
pub struct RedirectServer {
    // Ownership follows the open handle, including after a crash. Do not
    // unlink the lock file on exit: a racing launch could lock a new inode.
    _lock: File,
    endpoint: Endpoint,
    endpoint_file: PathBuf,
    running: Arc<AtomicBool>,
    address: std::net::SocketAddr,
}

impl RedirectServer {
    /// Serialize GUI startup per OS-visible profile. The primary may be writing
    /// its endpoint or exiting when another process is launched.
    pub fn start_or_forward(
        dir: &Path,
        inbox: RedirectInbox,
        redirect: Option<&str>,
    ) -> io::Result<Option<Self>> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(owner) = Self::start(dir, inbox.clone())? {
                return Ok(Some(owner));
            }
            if forward_to_running(dir, redirect.unwrap_or(ACTIVATE)) {
                return Ok(None);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// Claim the handoff endpoint and start listening. `Ok(None)` means
    /// another instance is already alive and owns it — a second window must
    /// not steal a callback headed for the first one.
    pub fn start(dir: &Path, inbox: RedirectInbox) -> std::io::Result<Option<Self>> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join(INSTANCE_LOCK))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let address = listener.local_addr()?;
        let endpoint = Endpoint {
            port: address.port(),
            nonce: new_state_nonce(),
        };
        let endpoint_file = endpoint_path(dir);
        let store = Store::open(dir.to_path_buf())?;
        store.save_json(ENDPOINT_FILE, &endpoint)?;
        let running = Arc::new(AtomicBool::new(true));
        let thread_running = running.clone();
        let thread_endpoint = endpoint.clone();
        std::thread::Builder::new()
            .name("gui-handoff".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if !thread_running.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        handle_connection(stream, &thread_endpoint, &inbox);
                    }
                }
            })?;
        Ok(Some(Self {
            _lock: lock,
            endpoint,
            endpoint_file,
            running,
            address,
        }))
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// The address the listener answers on (tests and diagnostics; the port
    /// alone is what the endpoint file exposes).
    pub fn address(&self) -> std::net::SocketAddr {
        self.address
    }
}

impl Drop for RedirectServer {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        // Wake the accept loop so the thread can see the flag and exit.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(100));
        let _ = std::fs::remove_file(&self.endpoint_file);
    }
}

/// One authenticated line carries a ping, activation, callback or confirmed change.
fn handle_connection(mut stream: TcpStream, endpoint: &Endpoint, inbox: &RedirectInbox) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(clone) => clone,
        Err(_) => return,
    });
    if reader
        .by_ref()
        .take(MAX_MESSAGE)
        .read_line(&mut line)
        .is_err()
        || !line.ends_with('\n')
    {
        return;
    }
    let answer = match line.trim_end_matches(['\n', '\r']).split_once('\t') {
        Some((nonce, message)) if nonce == endpoint.nonce => match message {
            "" => "ok",
            ACTIVATE => {
                inbox.request_activation();
                "ok"
            }
            message if inbox.receive_change(message) => "ok",
            url if bangumi_view_logic::login::is_redirect_url(url) => {
                inbox.push(url.to_string());
                "ok"
            }
            _ => "err",
        },
        _ => "err",
    };
    let _ = writeln!(stream, "{answer}");
}

/// Hand `url` to the instance that owns the endpoint; `false` when none is
/// listening (a stale file, or no instance at all) — the caller then handles
/// the redirect itself.
pub fn forward_to_running(dir: &Path, url: &str) -> bool {
    load_endpoint(dir).is_some_and(|endpoint| forward_line(&endpoint, url))
}

#[cfg(test)]
fn ping(endpoint: &Endpoint) -> bool {
    forward_line(endpoint, "")
}

fn forward_line(endpoint: &Endpoint, url: &str) -> bool {
    if url.contains(['\r', '\n', '\t'])
        || endpoint.nonce.len() + url.len() + 2 > MAX_MESSAGE as usize
    {
        return false;
    }
    let Ok(mut stream) = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], endpoint.port)),
        Duration::from_millis(500),
    ) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    if writeln!(stream, "{}\t{url}", endpoint.nonce).is_err() {
        return false;
    }
    let mut answer = String::new();
    let mut reader = BufReader::new(stream).take(8);
    reader.read_line(&mut answer).is_ok() && answer.trim() == "ok"
}

/// The per-attempt `state` nonce of the authorization URL (the CSRF check of
/// `How-to-Auth.md` §1) and the per-process handoff capability token. Built
/// from the standard library's per-process random hash keys — no extra
/// dependency, and never logged.
pub fn new_state_nonce() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut first = RandomState::new().build_hasher();
    let mut second = RandomState::new().build_hasher();
    for hasher in [&mut first, &mut second] {
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        hasher.write_usize(std::process::id() as usize);
    }
    format!("{:016x}{:016x}", first.finish(), second.finish())
}

/// Claim `bangumi-rs://` for this install so the browser's redirect reaches
/// the app (Windows: a per-user `Software\Classes` protocol entry; macOS: a
/// LaunchServices bundle claim). Idempotent — rerun at every start, harmless
/// when already in place.
pub fn register_scheme(dir: &Path) -> Result<(), String> {
    if bangumi_core::MICROSOFT_STORE {
        // Windows owns registration and cleanup for the MSIX declaration.
        return Ok(());
    }
    register_scheme_for(dir)
}

#[cfg(target_os = "windows")]
fn register_scheme_for(_dir: &Path) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // `%1` carries the whole redirect URL; the quotes keep spaces in the
    // install path from splitting the command.
    let command = format!("\"{}\" \"%1\"", exe.to_string_lossy());
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(format!(r"Software\Classes\{SCHEME}"))
        .map_err(|e| e.to_string())?;
    key.set_value("", &format!("URL:{SCHEME} Protocol"))
        .map_err(|e| e.to_string())?;
    // The presence of an empty "URL Protocol" value is what marks the key a
    // URL scheme handler.
    key.set_value("URL Protocol", &"")
        .map_err(|e| e.to_string())?;
    let (shell, _) = key
        .create_subkey(r"shell\open\command")
        .map_err(|e| e.to_string())?;
    shell.set_value("", &command).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn register_scheme_for(dir: &Path) -> Result<(), String> {
    macos::register_scheme(dir)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn register_scheme_for(_dir: &Path) -> Result<(), String> {
    Err(format!(
        "no URL scheme registration for the {SCHEME}:// scheme on this platform"
    ))
}

/// macOS: the scheme claim runs through LaunchServices against a `.app`
/// bundle — that is the only shape LaunchServices binds a scheme to.
///
/// Running from a proper app bundle (the packaged build) registers that
/// bundle; a bare development executable gets a tiny handler bundle next to
/// the data, whose executable is a symlink to the running binary (verified on
/// macOS 27.3: the OS then delivers the redirect as an `openURLs` event to
/// the launched process — the URL is *not* an argument there).
#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    const BUNDLE_NAME: &str = "BangumiRs.app";
    const INFO_PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>rs.bangumi.desktop</string>
  <key>CFBundleName</key>
  <string>Bangumi</string>
  <key>CFBundleExecutable</key>
  <string>bangumi</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key>
      <string>Bangumi web login</string>
      <key>CFBundleURLSchemes</key>
      <array>
        <string>bangumi-rs</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
"#;

    pub(super) fn register_scheme(dir: &Path) -> Result<(), String> {
        let bundle = handler_bundle(dir)?;
        // LaunchServices only picks up a bundle claim through a registration
        // call; both calls are idempotent.
        with_cfurl(&bundle, |url| {
            let status = unsafe { LSRegisterURL(url, true) };
            if status != 0 {
                return Err(format!("LSRegisterURL failed ({status})"));
            }
            Ok(())
        })?;
        with_cfstring(SCHEME, |scheme| {
            with_cfstring(HANDLER_BUNDLE_ID, |bundle_id| {
                let status = unsafe { LSSetDefaultHandlerForURLScheme(scheme, bundle_id) };
                if status != 0 {
                    return Err(format!("LSSetDefaultHandlerForURLScheme failed ({status})"));
                }
                Ok(())
            })
        })
    }

    /// The `.app` bundle claiming the scheme: the one the executable already
    /// lives in, or a synthesized handler bundle in the data directory.
    fn handler_bundle(dir: &Path) -> Result<PathBuf, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("current_exe: {e}"))?
            .canonicalize()
            .map_err(|e| format!("canonicalize: {e}"))?;
        let exe_text = exe.to_string_lossy().to_string();
        if let Some(index) = exe_text.find(".app/Contents/MacOS/") {
            let end = index + ".app".len();
            return Ok(PathBuf::from(&exe_text[..end]));
        }
        let bundle = dir.join(BUNDLE_NAME);
        let macos_dir = bundle.join("Contents/MacOS");
        std::fs::create_dir_all(&macos_dir).map_err(|e| format!("create bundle: {e}"))?;
        let plist = bundle.join("Contents/Info.plist");
        if !plist.exists() {
            std::fs::write(&plist, INFO_PLIST).map_err(|e| format!("write Info.plist: {e}"))?;
        }
        // A symlink, not a copy: every rebuild of the dev executable is the
        // handler again without touching the registration.
        let link = macos_dir.join("bangumi");
        if link.exists() || link.symlink_metadata().is_ok() {
            let _ = std::fs::remove_file(&link);
        }
        std::os::unix::fs::symlink(&exe, &link).map_err(|e| format!("link executable: {e}"))?;
        Ok(bundle)
    }

    fn with_cfurl<T>(
        path: &Path,
        f: impl FnOnce(*const std::ffi::c_void) -> Result<T, String>,
    ) -> Result<T, String> {
        let bytes = std::ffi::CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| "bundle path contains NUL".to_string())?;
        let url = unsafe {
            CFURLCreateFromFileSystemRepresentation(
                std::ptr::null(),
                bytes.as_ptr() as *const u8,
                bytes.as_bytes().len() as isize,
                true,
            )
        };
        if url.is_null() {
            return Err("CFURLCreateFromFileSystemRepresentation failed".to_string());
        }
        let result = f(url);
        unsafe { CFRelease(url.cast()) };
        result
    }

    fn with_cfstring<T>(
        text: &str,
        f: impl FnOnce(*const std::ffi::c_void) -> Result<T, String>,
    ) -> Result<T, String> {
        let c_string = std::ffi::CString::new(text).map_err(|_| "text contains NUL".to_string())?;
        let string = unsafe {
            CFStringCreateWithCString(std::ptr::null(), c_string.as_ptr(), CF_STRING_ENCODING_UTF8)
        };
        if string.is_null() {
            return Err("CFStringCreateWithCString failed".to_string());
        }
        let result = f(string);
        unsafe { CFRelease(string.cast()) };
        result
    }

    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    // LaunchServices and CoreFoundation entry points, declared the way
    // `platform.rs` declares its CoreFoundation calls (the objc2 route needs
    // a main-thread marker these startup calls do not have).
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSRegisterURL(url: *const std::ffi::c_void, update: bool) -> i32;
        fn LSSetDefaultHandlerForURLScheme(
            scheme: *const std::ffi::c_void,
            handler_bundle_id: *const std::ffi::c_void,
        ) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const std::ffi::c_void,
            c_string: *const std::ffi::c_char,
            encoding: u32,
        ) -> *const std::ffi::c_void;
        fn CFURLCreateFromFileSystemRepresentation(
            alloc: *const std::ffi::c_void,
            buffer: *const u8,
            buffer_len: isize,
            is_directory: bool,
        ) -> *const std::ffi::c_void;
        fn CFRelease(value: *const std::ffi::c_void);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_view_logic::login::{LoginFlow, RedirectOutcome};
    use std::sync::atomic::AtomicUsize;

    fn temp_dir() -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bangumi-protocol-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("test dir");
        dir
    }

    #[test]
    fn endpoint_round_trips() {
        let dir = temp_dir();
        let endpoint = Endpoint {
            port: 43210,
            nonce: "abc".into(),
        };
        Store::open(dir.clone())
            .unwrap()
            .save_json(ENDPOINT_FILE, &endpoint)
            .unwrap();
        assert_eq!(load_endpoint(&dir), Some(endpoint));
    }

    #[test]
    fn pending_login_round_trips_and_is_forgotten() {
        let dir = temp_dir();
        assert_eq!(pending_login(&dir), None);
        remember_pending_login(&dir, "nonce-1", 100);
        assert_eq!(
            pending_login(&dir),
            Some(PendingLogin {
                state: "nonce-1".into(),
                since: 100
            })
        );
        // A new attempt replaces the parked one.
        remember_pending_login(&dir, "nonce-2", 200);
        assert_eq!(
            pending_login(&dir).as_ref().map(|p| p.state.as_str()),
            Some("nonce-2")
        );
        forget_pending_login(&dir);
        assert_eq!(pending_login(&dir), None);
    }

    #[test]
    fn server_delivers_a_redirect_and_the_flow_takes_it() {
        // The whole callback chain on one machine: a simulated scheme
        // redirect goes through the real listener, lands in the inbox, and
        // the login flow turns it into a code for the exchange.
        let dir = temp_dir();
        let inbox = RedirectInbox::default();
        let server = RedirectServer::start(&dir, inbox.clone())
            .unwrap()
            .expect("primary");
        assert!(ping(server.endpoint()));

        let url = format!("{SCHEME}://authorize?code=fictional-code&state=n1");
        assert!(forward_to_running(&dir, &url));
        let delivered = inbox.drain();
        assert_eq!(delivered, vec![url.to_string()]);

        let mut flow = LoginFlow::default();
        flow.begin("n1".into(), 0);
        assert_eq!(
            flow.on_redirect(&delivered[0]),
            RedirectOutcome::Exchange("fictional-code".into())
        );
    }

    #[test]
    fn a_ping_delivers_nothing() {
        let dir = temp_dir();
        let inbox = RedirectInbox::default();
        let server = RedirectServer::start(&dir, inbox.clone())
            .unwrap()
            .expect("primary");
        assert!(ping(server.endpoint()));
        assert!(inbox.drain().is_empty());
    }

    #[test]
    fn a_wrong_nonce_is_rejected() {
        let dir = temp_dir();
        let inbox = RedirectInbox::default();
        let server = RedirectServer::start(&dir, inbox.clone())
            .unwrap()
            .expect("primary");
        let mut endpoint = server.endpoint().clone();
        endpoint.nonce = "wrong".into();
        assert!(!forward_line(&endpoint, "bangumi-rs://authorize?code=x"));
        assert!(inbox.drain().is_empty());
    }

    #[test]
    fn a_stale_endpoint_is_not_followed() {
        let dir = temp_dir();
        // A file left by a dead instance: nothing answers on its port, so
        // the redirect must fall through to local handling.
        Store::open(dir.clone())
            .unwrap()
            .save_json(
                ENDPOINT_FILE,
                &Endpoint {
                    port: 1,
                    nonce: "dead".into(),
                },
            )
            .unwrap();
        assert!(!forward_to_running(&dir, "bangumi-rs://authorize?code=x"));
    }

    #[test]
    fn free_lock_replaces_an_endpoint_from_another_profile() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let inbox = RedirectInbox::default();
        let server = RedirectServer::start(first.path(), inbox.clone())
            .unwrap()
            .expect("first profile");
        Store::open(second.path().to_owned())
            .unwrap()
            .save_json(ENDPOINT_FILE, server.endpoint())
            .unwrap();

        let owner = RedirectServer::start_or_forward(second.path(), RedirectInbox::default(), None)
            .unwrap()
            .expect("second profile owns its lock");
        assert_eq!(
            load_endpoint(second.path()).as_ref(),
            Some(owner.endpoint())
        );
        assert_ne!(owner.endpoint(), server.endpoint());
        assert!(inbox.drain().is_empty());
    }

    #[test]
    fn concurrent_launches_have_one_owner_and_coalesce_activation() {
        let dir = tempfile::tempdir().unwrap();
        let barrier = Arc::new(std::sync::Barrier::new(8));
        let inbox = RedirectInbox::default();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let barrier = barrier.clone();
                let path = dir.path().to_owned();
                let inbox = inbox.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    RedirectServer::start_or_forward(&path, inbox, None).unwrap()
                })
            })
            .collect();
        let owners: Vec<_> = threads
            .into_iter()
            .filter_map(|t| t.join().unwrap())
            .collect();
        assert_eq!(owners.len(), 1);
        assert!(inbox.take_activation());
        assert!(!inbox.take_activation());
        assert!(inbox.drain().is_empty());
        let url = "bangumi-rs://authorize?code=example";
        assert!(
            RedirectServer::start_or_forward(dir.path(), RedirectInbox::default(), Some(url))
                .unwrap()
                .is_none()
        );
        assert_eq!(inbox.drain(), [url]);
        assert!(!forward_to_running(dir.path(), "unknown"));
        assert!(!forward_to_running(dir.path(), "activate\n"));
        assert!(!inbox.take_activation());
        drop(owners);
        assert!(RedirectServer::start(dir.path(), inbox).unwrap().is_some());
    }

    #[test]
    fn a_second_instance_yields_the_endpoint() {
        let dir = temp_dir();
        let first = RedirectServer::start(&dir, RedirectInbox::default())
            .unwrap()
            .expect("primary");
        let second = RedirectServer::start(&dir, RedirectInbox::default()).unwrap();
        assert!(
            second.is_none(),
            "second instance must not steal the endpoint"
        );
        assert!(ping(first.endpoint()));
    }

    #[test]
    fn dropping_the_server_releases_the_endpoint() {
        let dir = temp_dir();
        let server = RedirectServer::start(&dir, RedirectInbox::default())
            .unwrap()
            .expect("primary");
        let port = server.endpoint().port;
        drop(server);
        assert!(!endpoint_path(&dir).exists());
        let revived = RedirectServer::start(&dir, RedirectInbox::default())
            .unwrap()
            .expect("a fresh instance becomes primary");
        assert!(ping(revived.endpoint()));
        assert_ne!(revived.endpoint().port, port);
    }

    #[test]
    fn a_secondary_instance_hands_redirects_to_the_owner() {
        // The macOS scheme launch case: the handler process is fresh while
        // the user's window is another instance — its redirect belongs there.
        let dir = temp_dir();
        let primary_inbox = RedirectInbox::default();
        let _primary = RedirectServer::start(&dir, primary_inbox.clone())
            .unwrap()
            .expect("primary");
        let secondary_inbox = RedirectInbox::default();
        secondary_inbox.hand_off_to(dir.clone());
        assert!(
            !secondary_inbox.push("bangumi-rs://authorize?code=x".into()),
            "a handed-over redirect is not consumed locally"
        );
        assert!(secondary_inbox.drain().is_empty());
        assert_eq!(
            primary_inbox.drain(),
            vec!["bangumi-rs://authorize?code=x".to_string()]
        );
    }

    #[test]
    fn a_secondary_instance_keeps_a_redirect_it_cannot_hand_over() {
        let secondary_inbox = RedirectInbox::default();
        secondary_inbox.hand_off_to(temp_dir());
        assert!(secondary_inbox.push("bangumi-rs://authorize?code=x".into()));
        assert_eq!(secondary_inbox.drain().len(), 1);
    }

    #[test]
    fn nonces_are_long_and_hex() {
        let nonce = new_state_nonce();
        assert_eq!(nonce.len(), 32);
        assert!(nonce.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(nonce, new_state_nonce());
    }
}
