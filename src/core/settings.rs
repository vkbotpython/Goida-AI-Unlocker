use std::fs;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use serde_json::{Map, Value};

use super::{constants, logging};

static CACHE: OnceLock<Mutex<Option<Map<String, Value>>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<Map<String, Value>>> {
    CACHE.get_or_init(|| Mutex::new(None))
}

fn load_locked(cache: &mut Option<Map<String, Value>>) -> Map<String, Value> {
    if cache.is_none() {
        let mut data = Map::new();
        let path = constants::settings_path();
        if let Ok(text) = fs::read_to_string(&path) {
            match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => data = map,
                Ok(_) => logging::warn("Settings file is not a dict, using defaults"),
                Err(e) => logging::warn(format!("Failed to load settings: {e}")),
            }
        }
        *cache = Some(data);
    }
    cache.clone().unwrap_or_default()
}

pub fn load_settings() -> Map<String, Value> {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    load_locked(&mut guard)
}

fn save_locked(path: &std::path::Path, settings: &Map<String, Value>) -> std::io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("Missing settings directory"))?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    settings.serialize(&mut serde_json::Serializer::with_formatter(
        &mut file, formatter,
    ))?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub fn get_setting(key: &str) -> Option<Value> {
    load_settings().get(key).cloned()
}

pub fn set_setting(key: &str, value: Value) {
    if let Err(e) = try_set_setting(key, value) {
        logging::error(format!("Error saving settings: {e}"));
    }
}

pub fn try_set_setting(key: &str, value: Value) -> Result<(), String> {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    let mut settings = load_locked(&mut guard);
    settings.insert(key.to_string(), value);
    save_locked(&constants::settings_path(), &settings).map_err(|e| e.to_string())?;
    *guard = Some(settings);
    Ok(())
}

pub fn get_bool(key: &str, default: bool) -> bool {
    match get_setting(key) {
        Some(Value::Bool(v)) => v,
        Some(Value::Null) | None => default,
        Some(v) => truthy(&v),
    }
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn get_string(key: &str, default: &str) -> String {
    match get_setting(key) {
        Some(Value::String(s)) => s,
        _ => default.to_string(),
    }
}

#[test]
fn updating_settings_preserves_dns_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut settings = Map::new();
    settings.insert(
        "original_dns_servers".into(),
        serde_json::json!({"Сеть": {"source":"dhcp", "servers": []}}),
    );
    save_locked(&path, &settings).unwrap();
    settings.insert("theme".into(), Value::String("dark".into()));
    save_locked(&path, &settings).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
        Value::Object(settings)
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
