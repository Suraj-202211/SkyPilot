//! Persistent onboarding and settings for `freefall-desktop`.
//! Consent state is NOT stored here; `freefall-client-core` remains the sole
//! consent authority (`~/.freefall/client-consent.json`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopSettings {
    pub onboarding_complete: bool,
    pub brain_addr: String,
    pub default_mode: String,
    pub private_by_default: bool,
    pub minimize_to_tray_on_close: bool,
    pub overlay_enabled: bool,
    pub overlay_pos: Option<[f32; 2]>,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            onboarding_complete: false,
            brain_addr: "ws://127.0.0.1:8765/v1/session".to_string(),
            default_mode: "background".to_string(),
            private_by_default: true,
            minimize_to_tray_on_close: true,
            overlay_enabled: true,
            overlay_pos: None,
        }
    }
}

impl DesktopSettings {
    pub fn path() -> Option<PathBuf> {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|h| PathBuf::from(h).join(".freefall").join("desktop-settings.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::path() else {
            return Err("Could not resolve home directory for desktop-settings.json".into());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }
}

/// Clamps an overlay position `[x, y]` of `size [w, h]` into the first matching
/// or primary work area `[min_x, min_y, max_x, max_y]`. Recovers from NaN/inf
/// or off-screen coordinates.
pub fn clamp_overlay_pos(pos: [f32; 2], size: [f32; 2], work_areas: &[[f32; 4]]) -> [f32; 2] {
    let fallback = work_areas.first().copied().unwrap_or([0.0, 0.0, 1280.0, 720.0]);
    if !pos[0].is_finite() || !pos[1].is_finite() {
        return [fallback[0] + 24.0, fallback[1] + 24.0];
    }
    let area = work_areas
        .iter()
        .copied()
        .find(|a| pos[0] >= a[0] && pos[0] <= a[2] && pos[1] >= a[1] && pos[1] <= a[3])
        .unwrap_or(fallback);
    let max_x = (area[2] - size[0]).max(area[0]);
    let max_y = (area[3] - size[1]).max(area[1]);
    [pos[0].clamp(area[0], max_x), pos[1].clamp(area[1], max_y)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_overlay_pos_restores_valid_and_recovers_offscreen_or_nan() {
        let areas = [[0.0, 0.0, 1920.0, 1040.0], [1920.0, 0.0, 3840.0, 1040.0]];
        let size = [320.0, 110.0];
        // Valid on second monitor
        assert_eq!(clamp_overlay_pos([2000.0, 100.0], size, &areas), [2000.0, 100.0]);
        // Off-screen (e.g., monitor disconnected) -> clamped into primary
        assert_eq!(clamp_overlay_pos([5000.0, 100.0], size, &areas), [1600.0, 100.0]);
        // NaN -> safe default
        assert_eq!(clamp_overlay_pos([f32::NAN, 10.0], size, &areas), [24.0, 24.0]);
    }
}
