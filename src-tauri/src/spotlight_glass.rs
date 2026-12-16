//! Shaped macOS vibrancy for Spotlight: glass only under the search capsule
//! and expanded body — not a full-window frosted rectangle.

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
    /// Logical window height (CSS px); used to flip Y into AppKit coords.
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
        // bottom of capsule at CSS y=52 → NS y = 72-52 = 20
        assert!((y - 20.0).abs() < 1e-9);
    }

    #[test]
    fn body_margin_shape() {
        // 680×300 window, body margin 8px, radius 16.
        let r = GlassRect {
            x: 8.0,
            y: 60.0,
            width: 664.0,
            height: 232.0,
            radius: 16.0,
        };
        let (x, y, w, h) = css_rect_to_ns_origin(300.0, &r);
        assert!((x - 8.0).abs() < 1e-9);
        assert!((y - 8.0).abs() < 1e-9); // 300 - 60 - 232 = 8
        assert!((w - 664.0).abs() < 1e-9);
        assert!((h - 232.0).abs() < 1e-9);
        assert_eq!(r.radius, 16.0);
    }
}

#[cfg(target_os = "macos")]
mod macos_impl {
    use super::*;
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSWindowOrderingMode,
    };
    use objc2_foundation::{MainThreadMarker, NSInteger, NSPoint, NSRect, NSSize};
    use parking_lot::Mutex;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use tauri::WebviewWindow;
    use window_vibrancy::NSVisualEffectViewTagged;

    const TAG_CAPSULE: NSInteger = 0x515F_4753; // 'Q_GS'
    const TAG_BODY: NSInteger = 0x515F_4754; // 'Q_GT'
    /// window-vibrancy full-window tag — clear so we never leave a whole-window frosted rect.
    const TAG_FULL_WINDOW: NSInteger = 91376254;

    static LAST_ARGS: Mutex<Option<SpotlightGlassArgs>> = Mutex::new(None);

    fn material_for_theme(theme: &str) -> NSVisualEffectMaterial {
        if theme.eq_ignore_ascii_case("light") {
            NSVisualEffectMaterial::Popover
        } else {
            NSVisualEffectMaterial::HUDWindow
        }
    }

    unsafe fn remove_tagged(view: &NSView, tag: NSInteger) {
        if let Some(sub) = view.viewWithTag(tag) {
            sub.removeFromSuperview();
        }
    }

    unsafe fn upsert_effect(
        parent: &NSView,
        mtm: MainThreadMarker,
        tag: NSInteger,
        frame: NSRect,
        radius: f64,
        material: NSVisualEffectMaterial,
    ) {
        remove_tagged(parent, tag);
        if frame.size.width < 1.0 || frame.size.height < 1.0 {
            return;
        }
        let effect = NSVisualEffectViewTagged::initWithFrame(mtm.alloc(), frame, tag);
        effect.setMaterial(material);
        effect.setCornerRadius(radius.max(0.0));
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        // Fixed frames — frontend resyncs on resize / mode change.
        effect.setAutoresizingMask(NSAutoresizingMaskOptions::ViewNotSizable);
        parent.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, None);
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

    pub fn apply_shaped_glass(win: &WebviewWindow, args: &SpotlightGlassArgs) -> Result<(), String> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| "set_spotlight_glass must run on the main thread".to_string())?;
        let ns_view = ns_view_ptr(win)?;
        let material = material_for_theme(&args.theme);

        unsafe {
            let view: &NSView = ns_view.cast().as_ref();
            // Drop any legacy full-window vibrancy from window-vibrancy.
            remove_tagged(view, TAG_FULL_WINDOW);

            if let Some(cap) = &args.capsule {
                let (x, y, w, h) = css_rect_to_ns_origin(args.window_height, cap);
                let frame = NSRect {
                    origin: NSPoint { x, y },
                    size: NSSize {
                        width: w,
                        height: h,
                    },
                };
                upsert_effect(view, mtm, TAG_CAPSULE, frame, cap.radius, material);
            } else {
                remove_tagged(view, TAG_CAPSULE);
            }

            if let Some(body) = &args.body {
                let (x, y, w, h) = css_rect_to_ns_origin(args.window_height, body);
                let frame = NSRect {
                    origin: NSPoint { x, y },
                    size: NSSize {
                        width: w,
                        height: h,
                    },
                };
                upsert_effect(view, mtm, TAG_BODY, frame, body.radius, material);
            } else {
                remove_tagged(view, TAG_BODY);
            }
        }

        *LAST_ARGS.lock() = Some(args.clone());
        Ok(())
    }

    pub fn clear_shaped_glass(win: &WebviewWindow) {
        if let Ok(ns_view) = ns_view_ptr(win) {
            unsafe {
                let view: &NSView = ns_view.cast().as_ref();
                remove_tagged(view, TAG_FULL_WINDOW);
                remove_tagged(view, TAG_CAPSULE);
                remove_tagged(view, TAG_BODY);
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
