//! Gives the window the icon that `build.rs` embeds in the executable.
//!
//! casement registers its window class without an icon, so the taskbar and
//! Alt-Tab only show the app logo when the window sets one itself.
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXICON, SM_CXSMICON, SYSTEM_METRICS_INDEX,
};
use winit::dpi::PhysicalSize;
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::window::{BadIcon, Icon, WindowAttributes};

/// Resource id that `build.rs` stores the icon under.
const APP_ICON_ID: u16 = 1;

/// Sets the small (title / window list) and large (taskbar / Alt-Tab) icons.
pub(crate) fn with_app_icon(attrs: WindowAttributes) -> WindowAttributes {
    attrs
        .with_window_icon(load_or_warn(SM_CXSMICON))
        .with_taskbar_icon(load_or_warn(SM_CXICON))
}

/// A missing icon is cosmetic, so it must not stop the window from opening.
fn load_or_warn(size_metric: SYSTEM_METRICS_INDEX) -> Option<Icon> {
    load(size_metric)
        .inspect_err(|err| tracing::warn!("could not load the app icon: {err}"))
        .ok()
}

/// Loads the embedded icon at the size Windows uses for `size_metric`.
fn load(size_metric: SYSTEM_METRICS_INDEX) -> Result<Icon, BadIcon> {
    // SAFETY: GetSystemMetrics takes no pointers and has no preconditions.
    let side = unsafe { GetSystemMetrics(size_metric) };
    let size = u32::try_from(side)
        .ok()
        .filter(|side| *side > 0)
        .map(|side| PhysicalSize::new(side, side));
    Icon::from_resource(APP_ICON_ID, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build-script link arguments also reach the test binary, so this fails
    /// when the icon stops being embedded.
    #[test]
    fn executable_embeds_the_app_icon() {
        for size_metric in [SM_CXSMICON, SM_CXICON] {
            load(size_metric).expect("the app icon resource is embedded");
        }
    }
}
