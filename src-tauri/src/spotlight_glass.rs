//! Shaped macOS vibrancy for Spotlight: real desktop blur under the search
//! capsule and expanded body only — never a full-window frosted rectangle.
//!
//! Strategy: one full-bounds `NSVisualEffectView` (same insertion path as
//! window-vibrancy) placed **behind** the WKWebView in the content view, then
//! clipped with a `CAShapeLayer` mask of the capsule (+ body) rounded rects.

use serde::{Deserialize, Serialize};

/// CSS-space rounded rect (origin top-left), matching DOM getBoundingClientRect.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GlassRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotlightGlassArgs {
    /// `light` | `dark` | anything else → Hud (dark-leaning).
    pub theme: String,
    /// Logical window height from JS (fallback if NSView bounds unavailable).
    pub window_height: f64,
    pub capsule: Option<GlassRect>,
    pub body: Option<GlassRect>,
}

/// Convert a CSS top-left rect into AppKit bottom-left frame origin.
pub fn css_rect_to_ns_origin(
    window_height: f64,
    rect: &GlassRect,
) -> (f64, f64, f64, f64) {
    let w = rect.width.max(0.0);
    let h = rect.height.max(0.0);
    let x = rect.x;
    let y = window_height - rect.y - h;
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_to_ns_flips_y() {
        let r = GlassRect {
            x: 12.0,
            y: 8.0,
            width: 656.0,
            height: 44.0,
            radius: 14.0,
        };
        let (x, y, w, h) = css_rect_to_ns_origin(72.0, &r);
        assert!((x - 12.0).abs() < 1e-9);
        assert!((w - 656.0).abs() < 1e-9);
        assert!((h - 44.0).abs() < 1e-9);
        assert!((y - 20.0).abs() < 1e-9);
    }

    #[test]
    fn body_margin_shape() {
        let r = GlassRect {
            x: 8.0,
            y: 60.0,
            width: 664.0,
            height: 232.0,
            radius: 16.0,
        };
        let (x, y, w, h) = css_rect_to_ns_origin(300.0, &r);
        assert!((x - 8.0).abs() < 1e-9);
        assert!((y - 8.0).abs() < 1e-9);
        assert!((w - 664.0).abs() < 1e-9);
        assert!((h - 232.0).abs() < 1e-9);
        assert_eq!(r.radius, 16.0);
    }

    #[test]
    fn prefers_ns_bounds_height_over_js() {
        let r = GlassRect {
            x: 8.0,
            y: 60.0,
            width: 100.0,
            height: 40.0,
            radius: 16.0,
        };
        let (_x, y_js, _, _) = css_rect_to_ns_origin(288.0, &r);
        let (_x, y_ns, _, _) = css_rect_to_ns_origin(300.0, &r);
        assert!((y_ns - y_js).abs() > 1.0);
        assert!((y_ns - 200.0).abs() < 1e-9);
    }
}

#[cfg(target_os = "macos")]
mod macos_impl {
    use super::*;
    use objc2::rc::Retained;
    use objc2::{msg_send, ClassType};
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSBezierPath, NSColor, NSView, NSVisualEffectBlendingMode,
        NSVisualEffectMaterial, NSVisualEffectState, NSWindowOrderingMode,
    };
    use objc2_foundation::{MainThreadMarker, NSInteger, NSPoint, NSRect, NSSize};
    use objc2_quartz_core::{CALayer, CAShapeLayer};
    use parking_lot::Mutex;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use tauri::WebviewWindow;
    use window_vibrancy::NSVisualEffectViewTagged;

    /// Full-window (masked) glass view tag.
    const TAG_GLASS: NSInteger = 0x515F_4756; // 'Q_GV'
    /// Legacy tags from the multi-view approach — always clear.
    const TAG_CAPSULE: NSInteger = 0x515F_4753;
    const TAG_BODY: NSInteger = 0x515F_4754;
    const TAG_FULL_WINDOW_LEGACY: NSInteger = 91376254;

    static LAST_ARGS: Mutex<Option<SpotlightGlassArgs>> = Mutex::new(None);

    fn material_for_theme(theme: &str) -> NSVisualEffectMaterial {
        if theme.eq_ignore_ascii_case("light") {
            NSVisualEffectMaterial::Popover
        } else {
            NSVisualEffectMaterial::HUDWindow
        }
    }

    fn ns_view_ptr(win: &WebviewWindow) -> Result<NonNull<c_void>, String> {
        let handle = win
            .window_handle()
            .map_err(|e| format!("window handle: {e}"))?;
        match handle.as_raw() {
            RawWindowHandle::AppKit(appkit) => NonNull::new(appkit.ns_view.as_ptr())
                .ok_or_else(|| "null ns_view".into()),
            _ => Err("not an AppKit window".into()),
        }
    }

    unsafe fn remove_tagged(view: &NSView, tag: NSInteger) {
        if let Some(sub) = view.viewWithTag(tag) {
            sub.removeFromSuperview();
        }
    }

    unsafe fn clear_legacy(webview: &NSView) {
        for tag in [TAG_CAPSULE, TAG_BODY, TAG_FULL_WINDOW_LEGACY, TAG_GLASS] {
            remove_tagged(webview, tag);
        }
        if let Some(super_v) = webview.superview() {
            for tag in [TAG_CAPSULE, TAG_BODY, TAG_FULL_WINDOW_LEGACY, TAG_GLASS] {
                remove_tagged(&super_v, tag);
            }
        }
    }

    unsafe fn prepare_window(webview: &NSView) {
        if let Some(window) = webview.window() {
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
        }
    }

    unsafe fn append_rounded(path: &NSBezierPath, rect: NSRect, radius: f64) {
        if rect.size.width < 1.0 || rect.size.height < 1.0 {
            return;
        }
        let r = radius
            .max(0.0)
            .min(rect.size.width / 2.0)
            .min(rect.size.height / 2.0);
        let piece = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r);
        path.appendBezierPath(&piece);
    }

    unsafe fn ns_rect_from_css(height: f64, r: &GlassRect) -> NSRect {
        let (x, y, w, h) = css_rect_to_ns_origin(height, r);
        NSRect {
            origin: NSPoint { x, y },
            size: NSSize {
                width: w,
                height: h,
            },
        }
    }

    unsafe fn apply_mask(
        effect: &Retained<NSVisualEffectViewTagged>,
        host_h: f64,
        args: &SpotlightGlassArgs,
    ) {
        let path = NSBezierPath::bezierPath();
        if let Some(cap) = &args.capsule {
            append_rounded(&path, ns_rect_from_css(host_h, cap), cap.radius);
        }
        if let Some(body) = &args.body {
            append_rounded(&path, ns_rect_from_css(host_h, body), body.radius);
        }

        // NSVisualEffectViewTagged → NSView methods via msg_send.
        let (): () = msg_send![&**effect, setWantsLayer: true];
        let layer: Option<Retained<CALayer>> = msg_send![&**effect, layer];
        let Some(layer) = layer else {
            return;
        };

        let mask = CAShapeLayer::layer();
        mask.setFrame(layer.bounds());
        let cg = path.CGPath();
        mask.setPath(Some(&cg));
        layer.setMask(Some(ClassType::as_super(&*mask)));
    }

    unsafe fn install_effect(
        mtm: MainThreadMarker,
        host: &NSView,
        below: Option<&NSView>,
        material: NSVisualEffectMaterial,
        host_h: f64,
        args: &SpotlightGlassArgs,
    ) {
        remove_tagged(host, TAG_GLASS);
        let bounds = host.bounds();
        let effect = NSVisualEffectViewTagged::initWithFrame(mtm.alloc(), bounds, TAG_GLASS);
        effect.setMaterial(material);
        effect.setCornerRadius(0.0);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        effect.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        apply_mask(&effect, host_h, args);
        host.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, below);
    }

    pub fn apply_shaped_glass(win: &WebviewWindow, args: &SpotlightGlassArgs) -> Result<(), String> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| "set_spotlight_glass must run on the main thread".to_string())?;
        let ns_view = ns_view_ptr(win)?;
        let material = material_for_theme(&args.theme);

        unsafe {
            let webview: &NSView = ns_view.cast().as_ref();
            prepare_window(webview);
            clear_legacy(webview);

            if let Some(super_v) = webview.superview() {
                let host_h = if super_v.bounds().size.height > 1.0 {
                    super_v.bounds().size.height
                } else if webview.bounds().size.height > 1.0 {
                    webview.bounds().size.height
                } else {
                    args.window_height
                };
                install_effect(mtm, &super_v, Some(webview), material, host_h, args);
            } else {
                let host_h = if webview.bounds().size.height > 1.0 {
                    webview.bounds().size.height
                } else {
                    args.window_height
                };
                install_effect(mtm, webview, None, material, host_h, args);
            }
        }

        *LAST_ARGS.lock() = Some(args.clone());
        Ok(())
    }

    pub fn clear_shaped_glass(win: &WebviewWindow) {
        if let Ok(ns_view) = ns_view_ptr(win) {
            unsafe {
                let view: &NSView = ns_view.cast().as_ref();
                clear_legacy(view);
            }
        }
        *LAST_ARGS.lock() = None;
    }

    pub fn reapply_last(win: &WebviewWindow, theme: &str) {
        let mut guard = LAST_ARGS.lock();
        if let Some(args) = guard.as_mut() {
            args.theme = theme.to_string();
            let snapshot = args.clone();
            drop(guard);
            let _ = apply_shaped_glass(win, &snapshot);
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos_impl::{apply_shaped_glass, clear_shaped_glass, reapply_last};

#[cfg(not(target_os = "macos"))]
pub fn apply_shaped_glass(
    _win: &tauri::WebviewWindow,
    _args: &SpotlightGlassArgs,
) -> Result<(), String> {
    Err("spotlight glass is macOS-only".into())
}

#[cfg(not(target_os = "macos"))]
pub fn clear_shaped_glass(_win: &tauri::WebviewWindow) {}

#[cfg(not(target_os = "macos"))]
pub fn reapply_last(_win: &tauri::WebviewWindow, _theme: &str) {}
