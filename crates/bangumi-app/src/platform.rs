//! Platform detection: whether the OS is in dark mode and which display
//! language it runs.

/// The language tag the operating system asks for, narrowed to the locales
/// the catalogs carry ("zh-CN" / "en-US"): an explicit `BANGUMI_LOCALE`
/// injection first, then the OS display language (macOS `AppleLanguages`,
/// Windows `GetUserDefaultUILanguage`), then the POSIX locale, then English
/// (Argus `argus-core/src/i18n.rs:148-197` `system` ends on English the same
/// way). This is what the "follow the system" language setting resolves.
pub fn system_language() -> String {
    let resolved = std::env::var(bangumi_core::i18n::ENV)
        .ok()
        .or_else(os_language)
        .or_else(|| {
            ["LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .find_map(|name| std::env::var(name).ok())
        });
    resolved
        .as_deref()
        .and_then(bangumi_core::i18n::Locale::from_tag)
        .map(|locale| locale.tag().to_string())
        .unwrap_or_else(|| "en-US".to_string())
}

/// The locale a saved `language` setting resolves to: the tag it names, or
/// the system language for the "follow the system" value (and for anything
/// a hand-edited file put there).
pub fn resolve_language(language: &str) -> bangumi_core::i18n::Locale {
    let tag = if language == bangumi_view_logic::prefs::LANGUAGE_SYSTEM {
        system_language()
    } else {
        language.to_string()
    };
    bangumi_core::i18n::Locale::from_tag(&tag)
        .or_else(|| bangumi_core::i18n::Locale::from_tag(&system_language()))
        .unwrap_or(bangumi_core::i18n::Locale::EnUs)
}

/// The display language tag the OS reports, if it has a preference.
#[cfg(target_os = "macos")]
fn os_language() -> Option<String> {
    use system_configuration::core_foundation::base::{CFType, CFTypeRef, TCFType};
    use system_configuration::core_foundation::string::{CFString, CFStringRef};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFPreferencesCopyAppValue(key: CFTypeRef, application_id: CFTypeRef) -> CFTypeRef;
        static kCFPreferencesAnyApplication: CFTypeRef;
        fn CFArrayGetCount(array: CFTypeRef) -> usize;
        fn CFArrayGetValueAtIndex(array: CFTypeRef, index: usize) -> *const std::ffi::c_void;
    }

    // `AppleLanguages` is the preference list behind `NSLocale`'s preferred
    // languages: the first entry is the display language ("zh-Hans-CN").
    unsafe {
        let key = CFString::new("AppleLanguages");
        let value = CFPreferencesCopyAppValue(
            key.as_concrete_TypeRef() as *const _,
            kCFPreferencesAnyApplication,
        );
        if value.is_null() {
            return None;
        }
        let value = CFType::wrap_under_create_rule(value);
        if CFArrayGetCount(value.as_CFTypeRef()) == 0 {
            return None;
        }
        let first = CFArrayGetValueAtIndex(value.as_CFTypeRef(), 0);
        if first.is_null() {
            return None;
        }
        let first = CFString::wrap_under_get_rule(first as CFStringRef);
        Some(first.to_string())
    }
}

/// The display language identifier (`GetUserDefaultUILanguage`), narrowed to
/// the primary language: every Chinese variety reads as the Simplified
/// catalog and the rest of the mapping falls through to English below.
#[cfg(target_os = "windows")]
fn os_language() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }

    let langid = unsafe { GetUserDefaultUILanguage() };
    match langid & 0x3ff {
        0x04 => Some("zh-CN".to_string()),
        0x09 => Some("en-US".to_string()),
        _ => None,
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn os_language() -> Option<String> {
    None
}

/// Whether the operating system currently runs a dark appearance
/// (macOS `AppleInterfaceStyle`, Windows `AppsUseLightTheme`).
#[cfg(target_os = "macos")]
pub fn system_dark() -> bool {
    use system_configuration::core_foundation::base::{CFType, CFTypeRef, TCFType};
    use system_configuration::core_foundation::string::CFString;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFPreferencesCopyAppValue(key: CFTypeRef, application_id: CFTypeRef) -> CFTypeRef;
        static kCFPreferencesAnyApplication: CFTypeRef;
    }

    unsafe {
        let key = CFString::new("AppleInterfaceStyle");
        let value = CFPreferencesCopyAppValue(
            key.as_concrete_TypeRef() as *const _,
            kCFPreferencesAnyApplication,
        );
        if value.is_null() {
            // No key means the system runs the light appearance.
            return false;
        }
        // The copy is ours to release; `CFType` drops it.
        let value = CFType::wrap_under_create_rule(value);
        value
            .downcast::<CFString>()
            .map(|s| s == "Dark")
            .unwrap_or(false)
    }
}

/// The Windows app-mode preference (`AppsUseLightTheme`: 0 = dark).
#[cfg(target_os = "windows")]
pub fn system_dark() -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| {
            let light: u32 = key.get_value("AppsUseLightTheme")?;
            Ok(light == 0)
        })
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn system_dark() -> bool {
    false
}

/// Report whether the OS has a reachable network path. Hide the indicator when the probe is
/// unavailable.
#[cfg(target_os = "macos")]
pub fn internet_available() -> Option<bool> {
    use system_configuration::network_reachability::{ReachabilityFlags, SCNetworkReachability};
    let host = std::ffi::CString::new("api.bgm.tv").ok()?;
    let flags = SCNetworkReachability::from_host(&host)?
        .reachability()
        .ok()?;
    Some(
        flags.contains(ReachabilityFlags::REACHABLE)
            && !flags.contains(ReachabilityFlags::CONNECTION_REQUIRED),
    )
}

/// Only an InternetAccess profile counts as online. WinRT initialization is per thread. A
/// thread already initialized in a different apartment can still query the profile.
#[cfg(target_os = "windows")]
pub fn internet_available() -> Option<bool> {
    use std::sync::Once;
    use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};

    static WINRT: Once = Once::new();
    WINRT.call_once(|| {
        // SAFETY: process-lifetime one-time init; a mismatched apartment
        // mode is reported as an error and left alone.
        unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        }
    });
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let level = profile.GetNetworkConnectivityLevel().ok()?;
    Some(level == NetworkConnectivityLevel::InternetAccess)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn internet_available() -> Option<bool> {
    None
}

/// Windows 11 build 22621 introduced `DWMWA_SYSTEMBACKDROP_TYPE`.
/// Match Argus `shell.rs::supports_system_backdrop` so older systems
/// keep an opaque surface. macOS also uses an opaque window.
#[cfg(target_os = "windows")]
pub fn supports_backdrop() -> bool {
    // `RtlGetVersion` reports the real build whatever the compatibility
    // settings claim (Argus `shell.rs:271-287 os_build`). The call cannot
    // fail meaningfully; a failed probe reads `None` and takes the opaque
    // fallback rather than leaving a hole.
    #[repr(C)]
    struct OsVersionInfoW {
        os_version_info_size: u32,
        major_version: u32,
        minor_version: u32,
        build_number: u32,
        platform_id: u32,
        csd_version: [u16; 128],
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    }

    static BUILD: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    let build = *BUILD.get_or_init(|| {
        let mut info = OsVersionInfoW {
            os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
            major_version: 0,
            minor_version: 0,
            build_number: 0,
            platform_id: 0,
            csd_version: [0; 128],
        };
        // SAFETY: `info` is a valid, fully initialized OSVERSIONINFOW of the
        // documented layout and does not outlive the call.
        (unsafe { RtlGetVersion(&mut info) } == 0).then_some(info.build_number)
    });
    build.is_some_and(|build| build >= 22621)
}

#[cfg(not(target_os = "windows"))]
pub fn supports_backdrop() -> bool {
    false
}

/// The process's own top-level window as an `HWND` (`None` before it is
/// created). The shared base keeps its window handle to itself
/// (`PlatformWindow` is `pub(crate)`), so the window is found through the
/// process's own windows — bangumi has exactly one, and a visible one wins
/// (the `keep_on_top` route; Argus `activation.rs:207-225` walks the same
/// way).
#[cfg(target_os = "windows")]
pub fn main_window_hwnd() -> Option<isize> {
    use std::ffi::c_void;

    type Hwnd = *mut c_void;

    const GW_OWNER: u32 = 4;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            callback: unsafe extern "system" fn(Hwnd, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    /// What the walk collects: this process's window. A visible one wins;
    /// the fallback keeps the route alive while the window is created but
    /// not shown yet.
    struct Find {
        pid: u32,
        hwnd: Hwnd,
        visible: Hwnd,
    }

    unsafe extern "system" fn on_window(hwnd: Hwnd, lparam: isize) -> i32 {
        let found = unsafe { &mut *(lparam as *mut Find) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        // The main window: ours and not owned by another one.
        if pid == found.pid && unsafe { GetWindow(hwnd, GW_OWNER) }.is_null() {
            if unsafe { IsWindowVisible(hwnd) } != 0 {
                found.visible = hwnd;
                return 0;
            }
            if found.hwnd.is_null() {
                found.hwnd = hwnd;
            }
        }
        1
    }

    let mut found = Find {
        pid: unsafe { GetCurrentProcessId() },
        hwnd: std::ptr::null_mut(),
        visible: std::ptr::null_mut(),
    };
    // SAFETY: `on_window` only touches the stack-local `Find` behind
    // `lparam` and stops at the first visible match; `found` outlives the
    // walk.
    unsafe { EnumWindows(on_window, &mut found as *mut Find as isize) };
    let hwnd = if found.visible.is_null() {
        found.hwnd
    } else {
        found.visible
    };
    (!hwnd.is_null()).then_some(hwnd as isize)
}

/// Sets the DWM dark-mode attribute of the app's own window, which tints
/// the system backdrop material (Mica) and the non-client area behind a
/// translucent window. The material's light/dark does not follow anything
/// else: it must be told on every theme change, explicit or system (Argus
/// `src-gpui/src/shell.rs:318-338 apply_theme` sets it before emitting
/// `ThemeChanged`; gpui_platform_windows only configures it at window creation
/// and on the OS's own `WM_SETTINGCHANGE`). Returns whether the window was
/// found and the call ran; a failure degrades to "unchanged", never a panic.
#[cfg(target_os = "windows")]
pub fn set_dwm_dark_mode(dark: bool) -> bool {
    use std::ffi::c_void;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

    let Some(hwnd) = main_window_hwnd() else {
        return false;
    };
    let enabled = i32::from(dark);
    // SAFETY: the HWND comes from the walk above and `enabled` outlives the
    // call; the attribute reads a 4-byte BOOL.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd as *mut c_void,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&enabled as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    result == 0
}

#[cfg(not(target_os = "windows"))]
pub fn set_dwm_dark_mode(dark: bool) -> bool {
    let _ = dark;
    false
}

// -- collation ------------------------------------------------------------

/// Installs the platform collation provider for the font list's ordering
/// (Argus `src-gpui/src/platform/mod.rs:16` registers its own at startup):
/// on Windows the NLS sort keys below, elsewhere the pure fallback of
/// `bangumi_view_logic::collation`. Safe to call once, before the first
/// sort; a second call keeps the first provider.
pub fn install_collation() {
    #[cfg(target_os = "windows")]
    bangumi_view_logic::collation::set_provider(Win32CollationProvider);
    #[cfg(not(target_os = "windows"))]
    {
        // The fallback is the active provider without registration; the
        // call exists so every platform takes the same startup step.
    }
}

/// Windows NLS collation provider (`LCMapStringEx` sort keys), copied from
/// Argus `src-gpui/src/platform/collation.rs`: it matches Task Manager and
/// File Explorer ordering — digit runs by value, Latin letters before CJK
/// ideographs, Chinese ideographs in pinyin order under zh-CN. The locale
/// arrives as the interface language's tag (`Locale::tag`) — the catalogs
/// here carry two languages where Argus carries fourteen.
#[cfg(target_os = "windows")]
struct Win32CollationProvider;

#[cfg(target_os = "windows")]
impl bangumi_view_logic::collation::CollationProvider for Win32CollationProvider {
    fn sort_key(
        &self,
        locale: &bangumi_core::i18n::Locale,
        text: &str,
    ) -> Option<std::sync::Arc<[u8]>> {
        use std::sync::Arc;

        const LCMAP_SORTKEY: u32 = 0x0000_0400;
        const NORM_IGNORESONSPACE: u32 = 0x0000_0002;
        const LINGUISTIC_IGNORECASE: u32 = 0x0000_0010;
        const NORM_LINGUISTIC_CASING: u32 = 0x0800_0000;
        const SORT_DIGITSASNUMBERS: u32 = 0x0000_0008;

        const SORT_FLAGS: u32 = LCMAP_SORTKEY
            | NORM_IGNORESONSPACE
            | LINGUISTIC_IGNORECASE
            | NORM_LINGUISTIC_CASING
            | SORT_DIGITSASNUMBERS;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LCMapStringEx(
                locale_name: *const u16,
                map_flags: u32,
                src_str: *const u16,
                cch_src: i32,
                dest_str: *mut u8,
                cch_dest: i32,
                version_information: *const std::ffi::c_void,
                reserved: *const std::ffi::c_void,
                sort_handle: isize,
            ) -> i32;
        }

        if text.is_empty() {
            return Some(Arc::default());
        }
        // The tag is a compile-time literal ("zh-CN" / "en-US"), kept as a
        // NUL-terminated wide string for `LCMapStringEx`.
        let mut name: Vec<u16> = locale.tag().encode_utf16().collect();
        name.push(0);
        let src: Vec<u16> = text.encode_utf16().collect();
        let src_len = i32::try_from(src.len()).ok()?;
        let call = |dest: *mut u8, len: i32| {
            // SAFETY: `name` and `src` are NUL-terminated/length-counted
            // UTF-16 buffers that outlive the call; the destination buffer
            // is `len` bytes as documented.
            unsafe {
                LCMapStringEx(
                    name.as_ptr(),
                    SORT_FLAGS,
                    src.as_ptr(),
                    src_len,
                    dest,
                    len,
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                )
            }
        };
        let mut stack_out = [0u8; 512];
        let written = call(stack_out.as_mut_ptr(), stack_out.len() as i32);
        if let Ok(written) = usize::try_from(written)
            && written > 0
        {
            // The key ends with a terminating zero byte, which orders nothing.
            return Some(stack_out[..written - 1].into());
        }
        let needed = call(std::ptr::null_mut(), 0);
        let needed = usize::try_from(needed).ok()?;
        if needed <= 1 {
            return None;
        }
        let mut heap_out = vec![0u8; needed];
        let written = call(heap_out.as_mut_ptr(), needed as i32);
        let written = usize::try_from(written).ok()?;
        if written <= 1 {
            return None;
        }
        heap_out.truncate(written - 1);
        Some(heap_out.into())
    }
}
