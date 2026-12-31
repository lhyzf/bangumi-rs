//! Window pinning via `NSWindow.level` or `SetWindowPos` (Argus
//! `platform::keep_on_top`). Hide the button on unsupported platforms.

/// Whether keep-on-top can be driven on this platform and thread. Checked
/// before the caption pin is drawn.
pub(super) fn available() -> bool {
    #[cfg(target_os = "macos")]
    {
        // AppKit window calls must land on the main thread; the render path
        // is the main thread, anything else stands down.
        objc2::MainThreadMarker::new().is_some()
    }
    #[cfg(target_os = "windows")]
    {
        // `SetWindowPos` runs on any thread; the HWND is looked up per call
        // (a failure there degrades to "unchanged", not to a dead button).
        true
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

/// Raise (`on`) or restore the window level. Returns whether the level was
/// changed; a failure degrades to "unchanged", never a panic.
pub(super) fn set(on: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::set(on)
    }
    #[cfg(target_os = "windows")]
    {
        windows::set(on)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = on;
        false
    }
}

/// Fall back to the single window when `mainWindow` is unavailable.
/// Normal and floating levels are 0 and 3 (`gpui-fast-macos/window.rs`).
#[cfg(target_os = "macos")]
mod macos {
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, class, msg_send};

    const NS_NORMAL_WINDOW_LEVEL: isize = 0;
    const NS_FLOATING_WINDOW_LEVEL: isize = 3;

    pub(super) fn set(on: bool) -> bool {
        // `msg_send` to AppKit off the main thread is undefined behaviour;
        // the marker is the proof we are on it.
        let Some(_main) = MainThreadMarker::new() else {
            return false;
        };
        // SAFETY: all messages target well-known AppKit selectors on
        // `NSApplication`/`NSWindow`; every pointer is null-checked before
        // use and no reference outlives this call.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return false;
            }
            let mut window: *mut AnyObject = msg_send![app, mainWindow];
            if window.is_null() {
                // Not active yet: fall back to the first window of the app
                // (bangumi has exactly one).
                let windows: *mut AnyObject = msg_send![app, windows];
                if windows.is_null() {
                    return false;
                }
                let count: usize = msg_send![windows, count];
                if count == 0 {
                    return false;
                }
                window = msg_send![windows, objectAtIndex: 0usize];
                if window.is_null() {
                    return false;
                }
            }
            let level: isize = if on {
                NS_FLOATING_WINDOW_LEVEL
            } else {
                NS_NORMAL_WINDOW_LEVEL
            };
            let _: () = msg_send![window, setLevel: level];
            true
        }
    }
}

/// The Windows route: `SetWindowPos` with `HWND_TOPMOST` or `HWND_NOTOPMOST`
/// and `SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE`, the call Argus makes in
/// `activation.rs:207-225`. The HWND is looked up per call through
/// `bangumi_app::platform::main_window_hwnd` (the walk Argus's route takes
/// too), and a lookup that finds nothing degrades to "unchanged".
#[cfg(target_os = "windows")]
mod windows {
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowPos(
            hwnd: *mut std::ffi::c_void,
            after: *mut std::ffi::c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    pub(super) fn set(on: bool) -> bool {
        let Some(hwnd) = bangumi_app::platform::main_window_hwnd() else {
            return false;
        };
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY: the HWND comes from the walk above; the call moves no
        // window and only raises or restores its z-order.
        let changed = unsafe {
            SetWindowPos(
                hwnd as *mut std::ffi::c_void,
                after as *mut std::ffi::c_void,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
        changed != 0
    }
}
