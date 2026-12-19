//! macOS window finish: Liquid Glass behind the interface and the traffic
//! lights centered on the top bar.

use objc2_app_kit::{NSView, NSWindow, NSWindowButton};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use slint::winit_030::winit::raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use slint::winit_030::WinitWindowAccessor;
use window_vibrancy::{
    apply_liquid_glass, apply_vibrancy, LiquidGlassOptions, NSGlassEffectViewStyle, NSVisualEffectMaterial,
    NSVisualEffectState,
};

/// The frame view of the window (the parent of the content view), as a window
/// handle. The glass has to be a sibling behind the content view: as a child of
/// the content view it would be drawn over the interface.
struct Host(std::ptr::NonNull<std::ffi::c_void>);

impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0));
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

/// Puts glass behind the window: Liquid Glass on macOS 26 and later, the
/// translucent sidebar material before that. Returns false when neither works.
pub fn glass(window: &slint::Window) -> bool {
    window
        .with_winit_window(|w| {
            let Some(ns_window) = ns_window(w) else {
                return false;
            };
            let Some(content) = ns_window.contentView() else {
                return false;
            };
            let Some(frame) = (unsafe { content.superview() }) else {
                return false;
            };
            let Some(pointer) = std::ptr::NonNull::new(objc2::rc::Retained::as_ptr(&frame) as *mut std::ffi::c_void)
            else {
                return false;
            };
            let host = Host(pointer);
            let liquid = apply_liquid_glass(&host, LiquidGlassOptions::new(NSGlassEffectViewStyle::Regular));
            liquid.is_ok()
                || apply_vibrancy(
                    &host,
                    NSVisualEffectMaterial::Sidebar,
                    Some(NSVisualEffectState::FollowsWindowActiveState),
                    None,
                )
                .is_ok()
        })
        .unwrap_or(false)
}

/// Centers the three traffic lights on a bar `bar` points high. Cheap enough to
/// call often: nothing is touched when everything is already in place.
pub fn lights(window: &slint::Window, bar: f64) {
    window.with_winit_window(|w| {
        let Some(ns_window) = ns_window(w) else {
            return;
        };
        place(&ns_window, bar);
    });
}

fn ns_window(window: &slint::winit_030::winit::window::Window) -> Option<objc2::rc::Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

fn place(window: &NSWindow, bar: f64) {
    let (Some(close), Some(mini), Some(zoom)) = (
        window.standardWindowButton(NSWindowButton::CloseButton),
        window.standardWindowButton(NSWindowButton::MiniaturizeButton),
        window.standardWindowButton(NSWindowButton::ZoomButton),
    ) else {
        return;
    };
    let Some(container) = (unsafe { close.superview().and_then(|view| view.superview()) }) else {
        return;
    };
    let height = window.frame().size.height;
    let current = container.frame();
    let wanted = NSRect::new(
        NSPoint::new(current.origin.x, height - bar),
        NSSize::new(current.size.width, bar),
    );
    if current != wanted {
        container.setFrame(wanted);
    }
    let y = (bar - close.frame().size.height) / 2.0;
    for button in [&close, &mini, &zoom] {
        let frame = button.frame();
        if (frame.origin.y - y).abs() > 0.5 {
            button.setFrameOrigin(NSPoint::new(frame.origin.x, y));
        }
    }
}
