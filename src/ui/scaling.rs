use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

use serde_json::Value;

use crate::core::settings::{get_setting, set_setting};

pub const BASE_LOGICAL_HEIGHT: f64 = 1080.0;
pub const MIN_WINDOW_WIDTH: f32 = 480.0;
pub const MIN_SCALE: f64 = 1.0;
pub const MAX_SCALE: f64 = 2.0;
pub const SCALE_STEP: f64 = 0.05;
pub const SCALE_SETTINGS_KEY: &str = "ui_scale";
pub const SCALE_AUTO: &str = "auto";
const SCALE_ENV_VAR: &str = "GOIDA_UI_SCALE";

struct UiScale {
    preferred: f64,
    effective: f64,
}

static SCALE: Mutex<UiScale> = Mutex::new(UiScale {
    preferred: MIN_SCALE,
    effective: MIN_SCALE,
});
static SCREEN_HEIGHT: AtomicI32 = AtomicI32::new(0);

impl UiScale {
    fn fit_width(&mut self, width: f32) -> bool {
        let limit = (width / MIN_WINDOW_WIDTH) as f64;
        let effective = self.preferred.min(limit.max(MIN_SCALE));
        let changed = self.effective != effective;
        self.effective = effective;
        changed
    }
}

pub fn set_screen_available_height(height: f64) {
    SCREEN_HEIGHT.store(height.max(0.0) as i32, Ordering::Relaxed);
}

pub fn available_screen_height() -> f64 {
    SCREEN_HEIGHT.load(Ordering::Relaxed) as f64
}

fn parse_env_override() -> Option<f64> {
    let raw = std::env::var(SCALE_ENV_VAR).ok()?;
    if raw.is_empty() {
        return None;
    }
    let value: f64 = raw.replace(',', ".").parse().ok()?;
    value.is_finite().then(|| value.clamp(MIN_SCALE, MAX_SCALE))
}

pub fn get_ui_scale_setting() -> String {
    match get_setting(SCALE_SETTINGS_KEY) {
        Some(Value::String(s)) => s,
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Null) | None => SCALE_AUTO.to_string(),
        Some(other) => other.to_string(),
    }
}

pub fn save_ui_scale_setting(value: &str) {
    let normalized = if value != SCALE_AUTO {
        match value.replace(',', ".").parse::<f64>() {
            Ok(numeric) if (MIN_SCALE..=MAX_SCALE).contains(&numeric) => {
                let rounded = (numeric * 100.0).round() / 100.0;
                format!("{rounded}")
            }
            _ => SCALE_AUTO.to_string(),
        }
    } else {
        SCALE_AUTO.to_string()
    };
    set_setting(SCALE_SETTINGS_KEY, Value::String(normalized));
}

fn auto_screen_scale() -> f64 {
    let height = available_screen_height();
    if height <= 0.0 {
        return MIN_SCALE;
    }
    let raw = height / BASE_LOGICAL_HEIGHT;
    let stepped = (raw / SCALE_STEP).round() * SCALE_STEP;
    stepped.clamp(MIN_SCALE, MAX_SCALE)
}

fn compute_scale() -> f64 {
    let override_value = parse_env_override();
    let saved = get_ui_scale_setting();
    let mut manual = None;
    if override_value.is_none()
        && saved != SCALE_AUTO
        && let Ok(candidate) = saved.replace(',', ".").parse::<f64>()
        && (MIN_SCALE..=MAX_SCALE).contains(&candidate)
    {
        manual = Some(candidate);
    }
    if let Some(v) = override_value {
        v
    } else if let Some(v) = manual {
        v
    } else {
        auto_screen_scale()
    }
}

pub fn fit_to_window_width(width: f32) -> bool {
    SCALE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .fit_width(width)
}

pub fn get_ui_scale() -> f64 {
    SCALE.lock().unwrap_or_else(|e| e.into_inner()).effective
}

pub fn ui_scaled(value: f32) -> f32 {
    if value == 0.0 {
        return 0.0;
    }
    let factor = get_ui_scale() as f32;
    (value * factor).round().max(1.0)
}

// Initial size before GPUI measures wrapped status labels.
pub fn home_height(dns: bool) -> f64 {
    if dns { 779.0 } else { 947.0 }
}

pub fn home_window_size(dns: bool) -> (f32, f32) {
    let available = available_screen_height();
    let base = home_height(dns);
    let mut scale = compute_scale();
    if available > 0.0 {
        let limit = (available / base / SCALE_STEP).floor() * SCALE_STEP;
        scale = scale.min(limit.max(MIN_SCALE));
    }
    *SCALE.lock().unwrap_or_else(|e| e.into_inner()) = UiScale {
        preferred: scale,
        effective: scale,
    };
    let mut height = (base * scale).round();
    if available > 0.0 {
        height = height.min(available);
    }
    ((640.0 * scale).round() as f32, height as f32)
}

#[test]
fn narrowing_window_temporarily_limits_scale() {
    let mut scale = UiScale {
        preferred: 1.75,
        effective: 1.75,
    };
    assert!(scale.fit_width(480.0));
    assert_eq!(scale.effective, 1.0);
    assert!(scale.fit_width(600.0));
    assert_eq!(scale.effective, 1.25);
    assert!(scale.fit_width(1120.0));
    assert_eq!(scale.effective, 1.75);
    assert!(!scale.fit_width(1400.0));
}
