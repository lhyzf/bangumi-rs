//! Windows maps rendering settings to the patched D3D11 adapter API.
//! Metal uses the system device and has no equivalent selection path.

#[cfg(target_os = "windows")]
use bangumi_view_logic::graphics::GraphicsAdapter;
use bangumi_view_logic::graphics::SelectedAdapter;
use bangumi_view_logic::prefs::Settings;
use gpui_kit::gpui;
#[cfg(target_os = "windows")]
use gpui_kit::gpui::{WindowsAdapterTarget, WindowsGraphicsRequest};

/// Applies `hardware_acceleration` and `graphics_adapter` to the renderer
/// (Argus `settings.rs::apply_graphics_settings`). Called when the app starts
/// (before the first window picks its device) and after each settings change.
pub fn apply_graphics_settings(settings: &Settings) {
    #[cfg(target_os = "windows")]
    {
        let request = if !settings.hardware_acceleration {
            WindowsGraphicsRequest::Software
        } else {
            match &settings.graphics_adapter {
                GraphicsAdapter::Auto => WindowsGraphicsRequest::Auto,
                GraphicsAdapter::Adapter(adapter) => {
                    WindowsGraphicsRequest::Adapter(WindowsAdapterTarget {
                        vendor_id: adapter.vendor_id,
                        device_id: adapter.device_id,
                        sub_sys_id: adapter.sub_sys_id,
                        pci: adapter.pci,
                    })
                }
            }
        };
        gpui::set_windows_graphics_request(request);
    }
    #[cfg(not(target_os = "windows"))]
    {
        // No renderer routes the request here (module doc); the settings
        // still persist for Windows runs of the same roaming profile.
        let _ = settings;
    }
}

/// The selectable hardware adapters (Argus `settings.rs::list_graphics_adapters`):
/// DXGI on Windows, empty elsewhere. Listing runs off the interface thread
/// (`Job::ListGraphicsAdapters`), as Argus lists on its background executor.
pub fn list_graphics_adapters() -> Vec<SelectedAdapter> {
    gpui::windows_graphics_adapters()
        .into_iter()
        .map(|info| SelectedAdapter {
            vendor_id: info.target.vendor_id,
            device_id: info.target.device_id,
            sub_sys_id: info.target.sub_sys_id,
            pci: info.target.pci,
            name: info.name,
        })
        .collect()
}
