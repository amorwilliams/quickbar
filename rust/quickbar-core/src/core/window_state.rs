//! Persist settings window size/position across launches.

use crate::core::paths::resolve_data_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use parking_lot::Mutex;

pub const SETTINGS_DEFAULT_WIDTH: f64 = 920.0;
pub const SETTINGS_DEFAULT_HEIGHT: f64 = 720.0;
pub const SETTINGS_MIN_WIDTH: f64 = 640.0;
pub const SETTINGS_MIN_HEIGHT: f64 = 520.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WindowStateFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<WindowGeometry>,
}

fn state_path() -> PathBuf {
    resolve_data_dir().join("window_state.json")
}

pub fn load() -> WindowStateFile {
    let path = state_path();
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => WindowStateFile::default(),
    }
}

pub fn save(state: &WindowStateFile) -> Result<(), String> {
    let dir = resolve_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = state_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    {
        let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clamp_geometry(
    mut geo: WindowGeometry,
    mon_x: f64,
    mon_y: f64,
    mon_w: f64,
    mon_h: f64,
) -> WindowGeometry {
    geo.width = geo.width.clamp(SETTINGS_MIN_WIDTH, mon_w.max(SETTINGS_MIN_WIDTH));
    geo.height = geo
        .height
        .clamp(SETTINGS_MIN_HEIGHT, mon_h.max(SETTINGS_MIN_HEIGHT));
    let max_x = mon_x + (mon_w - geo.width).max(0.0);
    let max_y = mon_y + (mon_h - geo.height).max(0.0);
    geo.x = geo.x.clamp(mon_x, max_x.max(mon_x));
    geo.y = geo.y.clamp(mon_y, max_y.max(mon_y));
    geo
}

pub fn default_centered(mon_x: f64, mon_y: f64, mon_w: f64, mon_h: f64) -> WindowGeometry {
    let width = SETTINGS_DEFAULT_WIDTH.min(mon_w.max(SETTINGS_MIN_WIDTH));
    let height = SETTINGS_DEFAULT_HEIGHT.min(mon_h.max(SETTINGS_MIN_HEIGHT));
    clamp_geometry(
        WindowGeometry {
            x: mon_x + (mon_w - width) / 2.0,
            y: mon_y + (mon_h - height) / 2.0,
            width,
            height,
        },
        mon_x,
        mon_y,
        mon_w,
        mon_h,
    )
}

static LAST_SAVE: Mutex<Option<Instant>> = Mutex::new(None);

/// Debounce disk writes (~250ms) during live resize/move.
pub fn should_save_now() -> bool {
    let mut guard = LAST_SAVE.lock();
    let now = Instant::now();
    if let Some(prev) = *guard {
        if now.duration_since(prev) < Duration::from_millis(250) {
            return false;
        }
    }
    *guard = Some(now);
    true
}

pub fn save_settings_geometry(geo: WindowGeometry) {
    if !should_save_now() {
        return;
    }
    let mut state = load();
    state.settings = Some(geo);
    let _ = save(&state);
}

pub fn force_save_settings_geometry(geo: WindowGeometry) {
    *LAST_SAVE.lock() = None;
    save_settings_geometry(geo);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_keeps_on_screen() {
        let g = clamp_geometry(
            WindowGeometry {
                x: -100.0,
                y: 5000.0,
                width: 2000.0,
                height: 50.0,
            },
            0.0,
            0.0,
            1440.0,
            900.0,
        );
        assert!(g.x >= 0.0);
        assert!(g.y >= 0.0);
        assert!(g.width <= 1440.0);
        assert!(g.height >= SETTINGS_MIN_HEIGHT);
        assert!(g.x + g.width <= 1440.0 + 0.01);
    }

    #[test]
    fn roundtrip_file() {
        let _g = crate::core::paths::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "qb-winstate-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var("QUICKBAR_DATA").ok();
        std::env::set_var("QUICKBAR_DATA", &dir);
        let geo = WindowGeometry {
            x: 12.0,
            y: 34.0,
            width: 900.0,
            height: 700.0,
        };
        force_save_settings_geometry(geo.clone());
        let loaded = load().settings.expect("settings geo");
        assert_eq!(loaded, geo);
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_DATA", v),
            None => std::env::remove_var("QUICKBAR_DATA"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
