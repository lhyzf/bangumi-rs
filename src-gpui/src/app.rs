//! Application shell: window creation, the background-job bridge and the
//! root render tree wiring.

use crate::state::App;
use gpui_kit::*;
use gpui_kit::{Bounds, WindowBounds, point, px, size};
use std::time::Duration;

#[cfg(target_os = "macos")]
pub(crate) mod content_zoom;

#[cfg(target_os = "macos")]
pub(crate) fn traffic_light_position(zoom: f32) -> Point<Pixels> {
    let height = crate::theme::dimension("toolbarHeight").as_f32();
    let (x, y) = bangumi_view_logic::nav_layout::mac_caption(height, zoom).traffic_light_origin;
    point(px(x), px(y))
}

/// GPUI captures the interval at creation. Use the same startup choice for
/// every window, including tool windows opened after editing preferences.
#[derive(Clone, Copy)]
pub struct FramePolicy {
    pub background_low_power: bool,
}

impl Global for FramePolicy {}

impl FramePolicy {
    pub fn window_options(self) -> WindowOptions {
        WindowOptions {
            inactive_frame_interval: self
                .background_low_power
                .then_some(Duration::from_micros(33_333)),
            // The platform's battery saver and thermal policies are independent.
            ..Default::default()
        }
    }
}

/// A dev handler bundle can receive a URL just after launch instead of via
/// argv. Briefly serve Apple events without creating another window.
#[cfg(any(target_os = "macos", test))]
pub fn forward_launch_urls(data_dir: std::path::PathBuf) {
    let inbox = bangumi_app::protocol::RedirectInbox::default();
    inbox.hand_off_to(data_dir);
    let app = gpui_kit::application().with_quit_mode(gpui_kit::QuitMode::Explicit);
    app.on_open_urls(move |urls| {
        for url in urls {
            if bangumi_view_logic::login::is_redirect_url(&url) {
                inbox.push(url);
            }
        }
    });
    app.run(|cx| {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

/// Only offer system sharing where a native panel exists.
pub fn share_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        // AppKit calls must land on the main thread (keep_on_top's rule).
        objc2::MainThreadMarker::new().is_some()
    }
    #[cfg(target_os = "windows")]
    {
        // The WinRT share pane (`IDataTransferManagerInterop`) ships with
        // the Windows 10 baseline the app already assumes.
        true
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

/// Return whether the system share panel opened for this URL.
pub fn share_url(url: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::share(url)
    }
    #[cfg(target_os = "windows")]
    {
        windows_share::share(url)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = url;
        false
    }
}

/// Bind the WinRT share pane to the window's HWND. Keep the DataRequested handler
/// subscribed because the pane reads the package asynchronously.
#[cfg(target_os = "windows")]
mod windows_share {
    use windows::ApplicationModel::DataTransfer::{
        DataPackage, DataRequestedEventArgs, DataTransferManager,
    };
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::RoGetActivationFactory;
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows::core::HSTRING;

    pub(super) fn share(url: &str) -> bool {
        let Some(raw_hwnd) = bangumi_app::platform::main_window_hwnd() else {
            return false;
        };
        raise(HWND(raw_hwnd as *mut std::ffi::c_void), url).is_ok()
    }

    /// The one live `DataRequested` registration's token: each share swaps
    /// its handler for a fresh one, so the pane always carries the link the
    /// latest click asked for (an accumulating handler would eventually
    /// offer the first URL again).
    static HANDLER_TOKEN: std::sync::Mutex<Option<i64>> = std::sync::Mutex::new(None);

    fn raise(hwnd: HWND, link: &str) -> windows::core::Result<()> {
        let link = link.to_string();
        // SAFETY: the activation factory is queried for the window interop
        // the C++ desktop samples use; the HWND comes from the platform walk
        // and only scopes which window the pane belongs to. The event
        // registration holds the handler for the pane's lifetime and every
        // call is checked.
        unsafe {
            let interop: IDataTransferManagerInterop = RoGetActivationFactory(&HSTRING::from(
                "Windows.ApplicationModel.DataTransfer.DataTransferManager",
            ))?;
            let manager: DataTransferManager = interop.GetForWindow(hwnd)?;
            // Swap this window's handler for the new link (a removed token
            // is dropped; a stale one is the pane's own problem, not ours).
            if let Some(previous) = HANDLER_TOKEN.lock().unwrap().take() {
                let _ = manager.RemoveDataRequested(previous);
            }
            let handler = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(
                move |_sender, args| {
                    let Some(args) = args.as_ref() else {
                        return Ok(());
                    };
                    // Set both the URI and application link. Windows requires a title to
                    // display the payload.
                    let package = DataPackage::new()?;
                    let uri = Uri::CreateUri(&HSTRING::from(link.as_str()))?;
                    package.SetUri(&uri)?;
                    package.SetWebLink(&uri)?;
                    package
                        .Properties()?
                        .SetTitle(&HSTRING::from(link.as_str()))?;
                    args.Request()?.SetData(&package)?;
                    Ok(())
                },
            );
            let token = manager.DataRequested(&handler)?;
            *HANDLER_TOKEN.lock().unwrap() = Some(token);
            interop.ShowShareUIForWindow(hwnd)
        }
    }
}

/// The macOS share panel (`NSSharingServicePicker`), driven through objc2 the
/// way `shell::keep_on_top` drives `NSWindow.level`: the shared base exposes
/// no share sheet. The picker is anchored near the window's bottom edge,
/// where the episode command bar's share button sits; the delegate is
/// optional and left out (its callbacks only report completion).
#[cfg(target_os = "macos")]
mod macos {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, class, msg_send};
    use std::cell::RefCell;

    /// NSPoint/NSSize/NSRect as AppKit declares them: nested f64 pairs
    /// (64-bit `CGFloat`; the runtime's type codes are `{CGRect={CGPoint=dd}
    /// {CGSize=dd}}`, which the encoding below must spell exactly).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRect {
        origin: NSPoint,
        size: NSSize,
    }

    // SAFETY: each struct matches its CoreGraphics counterpart field for
    // field, and the type codes spell the nested layout the runtime checks.
    unsafe impl objc2::Encode for NSPoint {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGPoint", &[<f64 as objc2::Encode>::ENCODING; 2]);
    }
    unsafe impl objc2::Encode for NSSize {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGSize", &[<f64 as objc2::Encode>::ENCODING; 2]);
    }
    unsafe impl objc2::Encode for NSRect {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGRect", &[NSPoint::ENCODING, NSSize::ENCODING]);
    }

    /// NSRectEdgeMinY: the picker opens above the anchor.
    const NS_RECT_EDGE_MIN_Y: usize = 1;

    thread_local! {
        /// The picker of the panel showing now: `alloc`/`init` hands it over
        /// to us, and AppKit does not keep it alive while the panel is up.
        static PICKER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    }

    pub(super) fn share(url: &str) -> bool {
        // `msg_send` to AppKit off the main thread is undefined behaviour;
        // the marker is the proof we are on it (keep_on_top's note).
        let Some(_main) = MainThreadMarker::new() else {
            return false;
        };
        let Ok(c_string) = std::ffi::CString::new(url) else {
            return false;
        };
        // A message the runtime rejects would otherwise abort the process
        // from the event trampoline (the selector panic cannot unwind): any
        // failure in here degrades to "no panel", never a crash.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| share_panel(&c_string)))
            .is_ok_and(|opened| opened)
    }

    fn share_panel(c_string: &std::ffi::CString) -> bool {
        // SAFETY: all messages target well-known AppKit/Foundation selectors;
        // every pointer is null-checked before use, and the picker outlives
        // the panel through the thread-local above.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return false;
            }
            let mut window: *mut AnyObject = msg_send![app, mainWindow];
            if window.is_null() {
                // Not active yet: the app's single window (keep_on_top's
                // fallback).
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
            let view: *mut AnyObject = msg_send![window, contentView];
            if view.is_null() {
                return false;
            }
            let text: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: c_string.as_ptr()];
            if text.is_null() {
                return false;
            }
            let link: *mut AnyObject = msg_send![class!(NSURL), URLWithString: text];
            if link.is_null() {
                return false;
            }
            let items: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: link];
            if items.is_null() {
                return false;
            }
            let allocated: *mut AnyObject = msg_send![class!(NSSharingServicePicker), alloc];
            if allocated.is_null() {
                return false;
            }
            // Use the Objective-C initializer declared in NSSharingService.h.
            let picker: *mut AnyObject = msg_send![allocated, initWithItems: items];
            if picker.is_null() {
                let _: () = msg_send![allocated, release];
                return false;
            }
            PICKER.with(|slot| {
                *slot.borrow_mut() = Retained::from_raw(picker);
            });
            let bounds: NSRect = msg_send![view, bounds];
            // The panel opens above the window's bottom edge, where the
            // command bar is; a corner of the anchor is enough.
            let anchor = NSRect {
                origin: NSPoint {
                    x: (bounds.size.width / 2.).max(0.),
                    y: 16.,
                },
                size: NSSize {
                    width: 1.,
                    height: 1.,
                },
            };
            let _: () = msg_send![
                picker,
                showRelativeToRect: anchor,
                ofView: view,
                preferredEdge: NS_RECT_EDGE_MIN_Y
            ];
            true
        }
    }
}

/// Optional startup navigation used by the screenshot workflow.
#[derive(Default)]
pub struct Startup {
    #[cfg(debug_assertions)]
    pub network_debug: bool,
    pub page: Option<bangumi_view_logic::page::Page>,
    pub modal: Option<String>,
    pub subject_id: i64,
    /// A `bangumi-rs://authorize?…` redirect this process was launched with
    /// (the scheme callback): reduced once the window is up.
    pub redirect: Option<String>,
}

/// GPUI applies the minimum to content on macOS and to the full frame on Windows.
pub const MIN_WINDOW_WIDTH: f32 = 320.;
pub const MIN_WINDOW_HEIGHT: f32 = 200.;

/// Start the GPUI application with one desktop window. An explicit `size`
/// (`--width`/`--height`, the screenshot workflow's pose) wins over the last
/// saved geometry; with none given the saved geometry returns, or a modest
/// centered default opens. A saved maximized state opens the window
/// maximized over its normal placement (Argus `window_state.rs`:
/// `SW_SHOWMAXIMIZED` + `rcNormalPosition` — GPUI's
/// `WindowBounds::Maximized` carries the same restore size), except for a
/// posed start, which opens as posed. Every route lands on the minimum
/// floor.
pub fn run(
    app_state: App,
    posed_size: Option<(f32, f32)>,
    startup: Startup,
) -> anyhow_like::Result<()> {
    let saved = (
        app_state.prefs.window_x,
        app_state.prefs.window_y,
        app_state.prefs.window_width,
        app_state.prefs.window_height,
        app_state.prefs.window_maximized,
    );
    // Argus `preferences::WindowPlacement::valid`: the saved geometry is
    // restored only when it is a plausible placement at all (an unset or
    // degenerate one opens centered).
    let placement = bangumi_view_logic::prefs::WindowPlacement {
        rect: [
            saved.0.round() as i32,
            saved.1.round() as i32,
            (saved.0 + saved.2).round() as i32,
            (saved.1 + saved.3).round() as i32,
        ],
        maximized: saved.4,
    };
    let restored = placement.valid();
    let (width, height) = match posed_size {
        Some((width, height)) => (width, height),
        None if restored => (saved.2, saved.3),
        None => (1180., 780.),
    };
    // Apply the window minimum to both launch arguments and saved geometry.
    let (width, height) = (width.max(MIN_WINDOW_WIDTH), height.max(MIN_WINDOW_HEIGHT));
    let frames = FramePolicy {
        background_low_power: app_state.prefs.background_low_power,
    };
    // 硬件加速 / 渲染 GPU (设置-动画): the renderer request is placed before
    // the first window decides its device (Argus `settings.rs` applies it at
    // settings load; `graphics::apply_graphics_settings` is the same map).
    crate::graphics::apply_graphics_settings(&app_state.settings);
    // Remote covers load through this client; it routes via the same proxy
    // settings as the API transport (GPUI's default client loads nothing).
    // A disk cache under the local data root keeps covers/avatars warm across
    // runs (设置「用户缓存/清除缓存」计入并可清).
    let image_cache = bangumi_app::image_cache::ImageCache::new(
        app_state.service.read(|svc| svc.store().image_cache_dir()),
    );
    let http = crate::http::ProxyHttpClient::new(
        &app_state.settings.proxy_mode,
        &app_state.settings.proxy_url,
        image_cache,
    );
    #[cfg(target_os = "macos")]
    let application = content_zoom::application();
    #[cfg(not(target_os = "macos"))]
    let application = gpui_kit::application();
    let application = application
        .with_assets(crate::assets::Assets)
        .with_http_client(http)
        // Closing the window quits the whole app (the Windows behaviour;
        // macOS would otherwise keep the process in the Dock).
        .with_quit_mode(gpui_kit::QuitMode::LastWindowClosed);
    application.on_reopen(|_| bangumi_app::protocol::RedirectInbox::shared().request_activation());
    application.on_open_urls(|urls| {
        let inbox = bangumi_app::protocol::RedirectInbox::shared();
        for url in urls {
            if bangumi_view_logic::login::is_redirect_url(&url) {
                inbox.push(url);
            }
        }
    });
    application.run(move |cx| {
        gpui_kit::init(cx);
        cx.set_global(frames);
        // Flush pending partitions before the process exits.
        let service = app_state.service.clone();
        cx.on_app_quit(move |_| {
            service.read(|s| s.persist());
            std::future::ready(())
        })
        .detach();
        // Typography the interface inherits (line height, tabular figures,
        // font fallbacks, rem = layout unit). Register before opening the
        // window: `base::Root` captures the plugin factories at creation
        // (Argus `frontend.rs:914` → `theme.rs:317`).
        crate::theme::install_surface(cx);
        let bounds = if !restored {
            WindowBounds::centered(None, size(px(width), px(height)), cx)
        } else {
            let normal = Bounds::new(point(px(saved.0), px(saved.1)), size(px(width), px(height)));
            // Argus `window_state.rs`: the maximized show state over the
            // normal placement (GPUI keeps these bounds as the restore
            // size); a posed start opens as posed.
            if saved.4 && posed_size.is_none() {
                WindowBounds::Maximized(normal)
            } else {
                WindowBounds::Windowed(normal)
            }
        };
        let options = WindowOptions {
            window_bounds: Some(bounds),
            window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
            // Own the title row and its gestures to avoid duplicate AppKit drag
            // and double-click handling.
            titlebar: Some(TitlebarOptions {
                title: None,
                appears_transparent: true,
                #[cfg(target_os = "macos")]
                traffic_light_position: Some(traffic_light_position(
                    app_state.settings.ui_scale as f32 / 100.,
                )),
                #[cfg(not(target_os = "macos"))]
                traffic_light_position: None,
            }),
            app_owns_titlebar_drag: true,
            // Set the backdrop before the first frame, as in Argus frontend.rs. Use an
            // opaque window when Mica is unavailable.
            window_background: if crate::theme::supports_backdrop() {
                WindowBackgroundAppearance::MicaBackdrop
            } else {
                WindowBackgroundAppearance::Opaque
            },
            ..frames.window_options()
        };
        // GPUI 0.3 opens windows asynchronously: keep the task alive until
        // the window exists, and log a creation failure.
        gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title(&crate::theme::label("common.appTitle"));
            #[cfg(debug_assertions)]
            {
                let main = window.window_handle().window_id();
                cx.on_window_closed(move |cx, id| {
                    if id == main {
                        crate::network_debug::close(cx);
                    }
                })
                .detach();
                // Subscribe before spawning any startup requests.
                if startup.network_debug {
                    crate::network_debug::open(cx);
                }
            }
            let view = cx.new(|cx| crate::frontend::View::new(app_state, window, cx));
            view.update(cx, |v, _| {
                v.expected_content = (width, height);
            });
            view.update(cx, |this, cx| {
                crate::frontend::View::start_ticker(cx);
                // The dataset parse warms in the background, so the first
                // subject page's sites row paints on its first frame.
                this.prime_dataset_cache(cx);
                if this.app.is_login() {
                    this.spawn_job(crate::actions::Job::Session, cx);
                }
                // The silent bangumi-data auto pass behind the 自动下载更新
                // switch; the job itself no-ops when off, in demo, or not
                // due yet.
                this.spawn_job(crate::actions::Job::AutoUpdateBangumiData, cx);
                if let Some(page) = startup.page {
                    use bangumi_view_logic::page::Page;
                    match page {
                        Page::Episode => this
                            .dispatch(crate::actions::Action::OpenSubject(startup.subject_id), cx),
                        Page::Detail => {
                            this.dispatch(
                                crate::actions::Action::OpenSubject(startup.subject_id),
                                cx,
                            );
                            this.dispatch(crate::actions::Action::OpenDetail, cx);
                        }
                        // The guide always arrives through its own action:
                        // it is the one writer of the first-launch ledger.
                        Page::Login => this.dispatch(crate::actions::Action::OpenLoginGuide, cx),
                        other => this.dispatch(crate::actions::Action::Navigate(other), cx),
                    }
                } else {
                    // An explicit start page takes precedence. Otherwise show the guide on
                    // first launch, then select progress or calendar based on login state.
                    match bangumi_view_logic::startup::startup_route(
                        &this.app.prefs.start_page,
                        this.app.settings.login_guide_seen,
                        this.app.is_login(),
                    ) {
                        bangumi_view_logic::startup::StartRoute::Guide => {
                            this.dispatch(crate::actions::Action::OpenLoginGuide, cx)
                        }
                        bangumi_view_logic::startup::StartRoute::Page(page) => {
                            this.dispatch(crate::actions::Action::Navigate(page), cx)
                        }
                    }
                }
                if let Some(url) = startup.redirect.clone() {
                    this.dispatch(crate::actions::Action::LoginRedirect(url), cx);
                }
                if let Some(modal) = startup.modal.as_deref() {
                    if let Some(keyword) = modal.strip_prefix("search:") {
                        this.dispatch(crate::actions::Action::SearchText(keyword.to_string()), cx);
                        this.dispatch(crate::actions::Action::SearchSubmit, cx);
                        return;
                    }
                    // The episode panel, posed for the screenshot workflow
                    // (`--modal ep:7` = the tile labelled 7). The episode
                    // data has not landed yet at startup, so the request
                    // parks on `EpisodeState::pending_panel` until the tile
                    // model first carries it (`reduce::open_episode_panel_preset`,
                    // hooked at `episode_tiles_refresh`'s tail).
                    if let Some(sort) = modal.strip_prefix("ep:") {
                        if let Ok(sort) = sort.parse::<f64>() {
                            this.app.episode.pending_panel = Some(sort);
                        }
                        return;
                    }
                    match modal {
                        "edit" => {
                            this.dispatch(
                                crate::actions::Action::OpenSubject(startup.subject_id),
                                cx,
                            );
                            this.dispatch(
                                crate::actions::Action::EditCollectionOpen(startup.subject_id),
                                cx,
                            );
                        }
                        "sites" => this.dispatch(crate::actions::Action::SitesOpen, cx),
                        "logout" => this.dispatch(crate::actions::Action::LogoutConfirm, cx),
                        "login" => {
                            // The web login's waiting surface, posed for the
                            // screenshot workflow: no browser is
                            // opened for it.
                            this.app.login.begin(
                                bangumi_app::protocol::new_state_nonce(),
                                bangumi_app::service::now_seconds(),
                            );
                            this.app.set_modal(crate::state::ModalKind::Login);
                        }
                        "expired" => {
                            // The expired-session guide variant (err_401
                            // 换图), posed for the screenshot workflow.
                            this.dispatch(crate::actions::Action::OpenLoginGuide, cx);
                            this.app.login_guide_image = crate::state::GuideImage::Unauthorized;
                        }
                        "offline" => {
                            // The network indicator, posed for the
                            // screenshot workflow (no real outage; the
                            // probe is muted while posed).
                            this.pose_offline = true;
                            this.dispatch(crate::actions::Action::NetworkStatus(true), cx);
                        }
                        "fonts" => this.dispatch(
                            crate::actions::Action::ChooseFont(
                                bangumi_view_logic::fonts::FontRole::Interface,
                            ),
                            cx,
                        ),
                        "fonts-mono" => this.dispatch(
                            crate::actions::Action::ChooseFont(
                                bangumi_view_logic::fonts::FontRole::Mono,
                            ),
                            cx,
                        ),
                        _ => {}
                    }
                }
            });
            if startup.redirect.is_some() {
                // The browser's scheme redirect started this process (no
                // instance was running): raise the window it opened, since
                // Windows may otherwise leave it under the browser.
                window.activate_window();
            }
            view
        })
        .detach_and_log_err(cx);
    });
    Ok(())
}

/// Local stand-in so the shell does not need the `anyhow` dependency.
pub mod anyhow_like {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
}
