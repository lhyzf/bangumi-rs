//! GPUI creates platform windows inside Platform::open_window. Keep Kit's
//! current platform for every service and wrap only windows opened through it.

use super::ZoomWindow;
use futures::channel::oneshot::Receiver;
use gpui_kit::*;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

pub fn application() -> Application {
    Application::with_platform(Rc::new(ZoomPlatform {
        inner: gpui_kit::platform::current_platform(false),
    }))
}

struct ZoomPlatform {
    inner: Rc<dyn Platform>,
}

impl Platform for ZoomPlatform {
    fn open_window(
        &self,
        handle: AnyWindowHandle,
        options: WindowParams,
    ) -> Result<Box<dyn PlatformWindow>> {
        let window = self.inner.open_window(handle, options)?;
        Ok(Box::new(ZoomWindow::new(window)))
    }

    forward! {
        fn platform_info() -> PlatformInfo;
        fn background_executor() -> BackgroundExecutor;
        fn foreground_executor() -> ForegroundExecutor;
        fn text_system() -> Arc<dyn PlatformTextSystem>;
        fn run(launch: Box<dyn FnOnce()>);
        fn quit();
        fn set_initial_windowing(request: WindowingRequest);
        fn request_windowing(request: WindowingRequest) -> Task<Result<()>>;
        fn restart(binary: Option<PathBuf>, arguments: Vec<OsString>);
        fn activate(ignoring_other_apps: bool);
        fn set_activation_policy(policy: ActivationPolicy);
        fn hide();
        fn hide_other_apps();
        fn unhide_other_apps();
        fn displays() -> Vec<Rc<dyn PlatformDisplay>>;
        fn primary_display() -> Option<Rc<dyn PlatformDisplay>>;
        fn on_displays_changed(callback: Box<dyn FnMut()>);
        fn active_window() -> Option<AnyWindowHandle>;
        fn window_stack() -> Option<Vec<AnyWindowHandle>>;
        fn is_screen_capture_supported() -> bool;
        fn screen_capture_sources() -> Receiver<Result<Vec<Rc<dyn ScreenCaptureSource>>>>;
        fn window_appearance() -> WindowAppearance;
        fn set_window_appearance(appearance: Option<WindowAppearance>);
        fn open_url(url: &str);
        fn on_open_urls(callback: Box<dyn FnMut(Vec<String>)>);
        fn register_url_scheme(url: &str) -> Task<Result<()>>;
        fn prompt_for_paths(options: PathPromptOptions) -> Receiver<Result<Option<Vec<PathBuf>>>>;
        fn prompt_for_new_path(directory: &Path, name: Option<&str>) -> Receiver<Result<Option<PathBuf>>>;
        fn can_select_mixed_files_and_dirs() -> bool;
        fn reveal_path(path: &Path);
        fn open_with_system(path: &Path);
        fn on_quit(callback: Box<dyn FnMut() -> bool>);
        fn on_reopen(callback: Box<dyn FnMut()>);
        fn on_system_sleep(callback: Box<dyn FnMut()>);
        fn on_system_wake(callback: Box<dyn FnMut()>);
        fn set_menus(menus: Vec<Menu>, keymap: &Keymap);
        fn get_menus() -> Option<Vec<OwnedMenu>>;
        fn set_dock_menu(menu: Vec<MenuItem>, keymap: &Keymap);
        fn add_recent_document(path: &Path);
        fn on_app_menu_action(callback: Box<dyn FnMut(&dyn Action)>);
        fn on_will_open_app_menu(callback: Box<dyn FnMut()>);
        fn on_validate_app_menu_command(callback: Box<dyn FnMut(&dyn Action) -> bool>);
        fn debug_state() -> serde_json::Value;
        fn thermal_state() -> ThermalState;
        fn on_thermal_state_change(callback: Box<dyn FnMut()>);
        fn prevent_idle_sleep(reason: &str) -> Task<Result<ActivityGuard>>;
        fn power_mode() -> PowerMode;
        fn on_power_mode_change(callback: Box<dyn FnMut()>);
        fn show_system_notification(notification: SystemNotification);
        fn dismiss_system_notification(tag: &str) -> Task<()>;
        fn on_system_notification_response(callback: Box<dyn FnMut(SystemNotificationResponse)>);
        fn graphical_environment() -> Option<GraphicalEnvironment>;
        fn app_path() -> Result<PathBuf>;
        fn path_for_auxiliary_executable(name: &str) -> Result<PathBuf>;
        fn set_cursor_style(style: CursorStyle);
        fn hide_cursor_until_mouse_moves();
        fn is_cursor_visible() -> bool;
        fn should_auto_hide_scrollbars() -> bool;
        fn read_from_clipboard() -> Option<ClipboardItem>;
        fn write_to_clipboard(item: ClipboardItem);
        #[cfg(target_os = "macos")]
        fn read_from_find_pasteboard() -> Option<ClipboardItem>;
        #[cfg(target_os = "macos")]
        fn write_to_find_pasteboard(item: ClipboardItem);
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        fn read_from_primary() -> Option<ClipboardItem>;
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        fn write_to_primary(item: ClipboardItem);
        fn write_credentials(url: &str, username: &str, password: &[u8]) -> Task<Result<()>>;
        #[cfg(target_os = "macos")]
        fn write_credentials_if_not_exists(url: &str, username: &str, password: &[u8]) -> Task<Result<bool>>;
        fn read_credentials(url: &str) -> Task<Result<Option<(String, Vec<u8>)>>>;
        fn delete_credentials(url: &str) -> Task<Result<()>>;
        fn keyboard_layout() -> Box<dyn PlatformKeyboardLayout>;
        fn keyboard_mapper() -> Rc<dyn PlatformKeyboardMapper>;
        fn on_keyboard_layout_change(callback: Box<dyn FnMut()>);
    }
}
