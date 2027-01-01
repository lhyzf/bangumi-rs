//! GPUI 0.3's macOS backend inherits the no-op PlatformWindow::set_content_zoom.
//! Keep AppKit and its Metal drawable in native units. Only the GPUI side of
//! the window sees a different density and the corresponding smaller viewport.

use gpui_kit::*;
use raw_window_handle as rwh;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

// Forward unchanged platform services, keeping their signatures checked by Rust.
macro_rules! forward {
    ($($(#[$attr:meta])* fn $method:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {
        $(
            $(#[$attr])*
            fn $method(&self, $($arg: $ty),*) $(-> $ret)? {
                self.inner.$method($($arg),*)
            }
        )*
    };
}

mod ime;
mod platform;

pub(crate) use ime::text_input;
pub use platform::application;

pub(crate) struct ZoomWindow {
    inner: Box<dyn PlatformWindow>,
    // Callbacks are installed once, before the user can change the setting.
    zoom: Rc<Cell<f32>>,
}

impl ZoomWindow {
    pub(crate) fn new(inner: Box<dyn PlatformWindow>) -> Self {
        Self {
            inner,
            zoom: Rc::new(Cell::new(1.)),
        }
    }
}

impl rwh::HasWindowHandle for ZoomWindow {
    fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> {
        self.inner.window_handle()
    }
}

impl rwh::HasDisplayHandle for ZoomWindow {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        self.inner.display_handle()
    }
}

impl PlatformWindow for ZoomWindow {
    fn set_content_zoom(&self, zoom: f32) {
        // Window::set_content_zoom re-reads the geometry and invalidates layout.
        // Do not re-enter its resize handler or compound the previous multiplier.
        self.zoom.set(if zoom.is_finite() && zoom > 0. {
            zoom
        } else {
            1.
        });
    }

    fn scale_factor(&self) -> f32 {
        self.inner.scale_factor() * self.zoom.get()
    }

    fn content_size(&self) -> Size<Pixels> {
        self.inner.content_size() / self.zoom.get()
    }

    fn bounds(&self) -> Bounds<Pixels> {
        // Only local distances change. The screen origin and the restore
        // rectangle returned by window_bounds stay in AppKit points.
        let mut bounds = self.inner.bounds();
        bounds.size = bounds.size / self.zoom.get();
        bounds
    }

    fn resize(&mut self, size: Size<Pixels>) {
        self.inner.resize(size.map(|v| v * self.zoom.get()));
    }

    fn on_resize(&self, mut callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        let zoom = self.zoom.clone();
        self.inner.on_resize(Box::new(move |size, scale| {
            let z = zoom.get();
            callback(size / z, scale * z);
        }));
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.inner.mouse_position() / self.zoom.get()
    }

    fn on_input(&self, mut callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        let zoom = self.zoom.clone();
        self.inner.on_input(Box::new(move |mut event| {
            if zoom.get() != 1. {
                to_content(&mut event, zoom.get());
            }
            callback(event)
        }));
    }

    fn on_hit_test_native_view(
        &self,
        mut callback: Box<dyn FnMut(Point<Pixels>) -> Option<NativeViewId>>,
    ) {
        let zoom = self.zoom.clone();
        self.inner
            .on_hit_test_native_view(Box::new(move |point| callback(point / zoom.get())));
    }

    unsafe fn attach_native_view(
        &self,
        id: NativeViewId,
        view: std::ptr::NonNull<std::ffi::c_void>,
    ) -> Option<Box<dyn std::any::Any>> {
        // SAFETY: the caller's native view and its lifetime are unchanged.
        unsafe { self.inner.attach_native_view(id, view) }
    }

    fn set_input_handler(&mut self, handler: PlatformInputHandler) {
        self.inner.set_input_handler(handler);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.inner.take_input_handler()
    }

    fn set_title(&mut self, title: &str) {
        self.inner.set_title(title);
    }

    fn set_edited(&mut self, edited: bool) {
        self.inner.set_edited(edited);
    }

    forward! {
        fn window_bounds() -> WindowBounds;
        fn is_maximized() -> bool;
        fn appearance() -> WindowAppearance;
        fn display() -> Option<Rc<dyn PlatformDisplay>>;
        fn modifiers() -> Modifiers;
        fn capslock() -> Capslock;
        fn prompt(level: PromptLevel, msg: &str, detail: Option<&str>, answers: &[PromptButton]) -> Option<futures::channel::oneshot::Receiver<usize>>;
        fn activate();
        fn request_attention();
        fn is_active() -> bool;
        fn visibility() -> WindowVisibility;
        fn is_hovered() -> bool;
        fn background_appearance() -> WindowBackgroundAppearance;
        fn set_background_appearance(appearance: WindowBackgroundAppearance);
        fn minimize();
        fn zoom();
        fn toggle_fullscreen();
        fn is_fullscreen() -> bool;
        fn debug_state() -> serde_json::Value;
        fn frame_waker() -> Option<Rc<dyn Fn()>>;
        fn on_request_frame(callback: Box<dyn FnMut(RequestFrameOptions)>);
        fn on_active_status_change(callback: Box<dyn FnMut(bool)>);
        fn on_visibility_change(callback: Box<dyn FnMut(WindowVisibility)>);
        fn on_hover_status_change(callback: Box<dyn FnMut(bool)>);
        fn on_moved(callback: Box<dyn FnMut()>);
        fn on_display_changed(callback: Box<dyn FnMut()>);
        fn on_should_close(callback: Box<dyn FnMut() -> bool>);
        fn on_hit_test_window_control(callback: Box<dyn FnMut() -> Option<WindowControlArea>>);
        fn on_close(callback: Box<dyn FnOnce()>);
        fn set_focused_native_view(id: Option<NativeViewId>);
        fn on_native_view_focused(callback: Box<dyn FnMut(NativeViewId)>);
        fn on_key_down_before_native_view(callback: Box<dyn FnMut(KeyDownEvent) -> bool>);
        fn on_appearance_changed(callback: Box<dyn FnMut()>);
        fn draw(scene: &Scene);
        fn schedule_frame();
        fn sprite_atlas() -> Arc<dyn PlatformAtlas>;
        fn is_subpixel_rendering_supported() -> bool;
        fn get_title() -> String;
        fn tabbed_windows() -> Option<Vec<SystemWindowTab>>;
        fn tab_bar_visible() -> bool;
        fn set_document_path(path: Option<&std::path::Path>);
        fn can_preview_files() -> bool;
        fn preview_file(path: &std::path::Path, keys: Vec<KeybindingKeystroke>);
        fn toggle_simple_fullscreen();
        fn is_simple_fullscreen() -> bool;
        #[cfg(target_os = "macos")]
        fn set_traffic_light_position(position: Point<Pixels>);
        #[cfg(target_os = "macos")]
        fn set_native_titlebar_visibility(visible: bool);
        fn show_character_palette();
        fn titlebar_double_click(resizable: bool, minimizable: bool);
        fn on_move_tab_to_new_window(callback: Box<dyn FnMut()>);
        fn on_merge_all_windows(callback: Box<dyn FnMut()>);
        fn on_select_previous_tab(callback: Box<dyn FnMut()>);
        fn on_select_next_tab(callback: Box<dyn FnMut()>);
        fn on_toggle_tab_bar(callback: Box<dyn FnMut()>);
        fn merge_all_windows();
        fn move_tab_to_new_window();
        fn toggle_window_tab_overview();
        fn set_tabbing_identifier(identifier: Option<String>);
        fn native_window_state() -> Option<Vec<u8>>;
        fn restore_native_window_state(state: &[u8]);
        fn start_window_move();
        fn can_start_external_drag() -> bool;
        fn start_external_drag(payload: &ExternalDragPayload) -> bool;
        fn gpu_specs() -> Option<GpuSpecs>;
        fn update_ime_position(bounds: Bounds<Pixels>);
        fn play_system_bell();
        fn a11y_init(callbacks: A11yCallbacks);
        fn a11y_tree_update(update: accesskit::TreeUpdate);
        fn a11y_update_window_bounds();
        #[cfg(target_os = "windows")]
        fn get_raw_handle() -> windows::Win32::Foundation::HWND;
    }
}

fn to_content(event: &mut PlatformInput, zoom: f32) {
    use PlatformInput::*;
    let position = match event {
        MouseDown(e) => &mut e.position,
        MouseUp(e) => &mut e.position,
        MouseMove(e) => &mut e.position,
        MouseExited(e) => &mut e.position,
        MousePressure(e) => &mut e.position,
        Pinch(e) => &mut e.position,
        Scroll(e) => {
            // Trackpad distances are in points. Wheel detents are in lines.
            if let ScrollDelta::Pixels(delta) = &mut e.delta {
                *delta = *delta / zoom;
            }
            &mut e.position
        }
        FileDrop(
            FileDropEvent::Entered { position, .. }
            | FileDropEvent::Pending { position }
            | FileDropEvent::Submit { position },
        ) => position,
        Touch(e) => {
            e.predicted_position = e.predicted_position.map(|p| p / zoom);
            &mut e.position
        }
        LongPress(e) => {
            e.start_position = e.start_position / zoom;
            &mut e.position
        }
        TouchDrag(e) => {
            e.start_position = e.start_position / zoom;
            &mut e.position
        }
        BackGesture(e) => &mut e.start_position,
        FileDrop(FileDropEvent::Exited | FileDropEvent::Ended)
        | KeyDown(_)
        | KeyUp(_)
        | ModifiersChanged(_) => return,
    };
    *position = *position / zoom;
}
