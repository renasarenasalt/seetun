//! macOS window finish: Liquid Glass behind the interface and the traffic
//! lights centered on the top bar.

use objc2_app_kit::{NSView, NSWindow, NSWindowButton};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::WinitWindowAccessor;
use window_vibrancy::{
    apply_liquid_glass, apply_vibrancy, LiquidGlassOptions, NSGlassEffectViewStyle, NSVisualEffectMaterial,
    NSVisualEffectState,
};

/// Puts glass behind the window: Liquid Glass on macOS 26 and later, the
/// translucent sidebar material before that. Returns false when neither works.
pub fn glass(window: &slint::Window) -> bool {
    window
        .with_winit_window(|w| {
            let liquid = apply_liquid_glass(w, LiquidGlassOptions::new(NSGlassEffectViewStyle::Regular));
            liquid.is_ok()
                || apply_vibrancy(
                    w,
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
