use std::sync::{OnceLock, RwLock};

use regex::Regex;
use serde_json::{Map, Value};

use super::constants::{LAYOUT_FILLER, MONTH_NAME_ALIASES, month_names};

const TRANSLATIONS_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/translations.json"
));

fn translations() -> &'static Map<String, Value> {
    static MAP: OnceLock<Map<String, Value>> = OnceLock::new();
    MAP.get_or_init(|| {
        serde_json::from_str::<Value>(TRANSLATIONS_JSON)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    })
}

fn current_language_cell() -> &'static RwLock<String> {
    static LANG: OnceLock<RwLock<String>> = OnceLock::new();
    LANG.get_or_init(|| RwLock::new("ru".to_string()))
}

pub fn current_language() -> String {
    current_language_cell()
        .read()
        .map(|s| s.clone())
        .unwrap_or_else(|_| "ru".to_string())
}

pub fn normalize_language(language: Option<&str>) -> String {
    let Some(language) = language else {
        return "ru".to_string();
    };
    if language.is_empty() {
        return "ru".to_string();
    }
    let normalized = language.to_lowercase().replace('-', "_");
    let map = translations();
    if map.contains_key(&normalized) {
        return normalized;
    }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
    for key in keys {
        if normalized.starts_with(key.as_str()) {
            return key.clone();
        }
    }
    if map.contains_key("en") {
        "en".to_string()
    } else {
        map.keys().next().cloned().unwrap_or_else(|| "ru".into())
    }
}

pub fn get_supported_languages() -> Vec<(String, String)> {
    let map = translations();
    map.iter()
        .map(|(code, bundle)| {
            let name = bundle
                .get("language_name")
                .and_then(|v| v.as_str())
                .unwrap_or(code)
                .to_string();
            (code.clone(), name)
        })
        .collect()
}

pub fn detect_system_language() -> String {
    normalize_language(sys_locale::get_locale().as_deref())
}

pub fn set_current_language(language: Option<&str>) -> String {
    let normalized = normalize_language(language);
    if let Ok(mut guard) = current_language_cell().write() {
        *guard = normalized.clone();
    }
    normalized
}

fn lookup(key: &str, lang: &str) -> String {
    let map = translations();
    let bundle = map.get(lang).or_else(|| map.get("ru"));
    let ru = map.get("ru");
    let value = bundle
        .and_then(|b| b.get(key))
        .and_then(|v| v.as_str())
        .or_else(|| ru.and_then(|b| b.get(key)).and_then(|v| v.as_str()))
        .unwrap_or(key);
    value.to_string()
}

pub fn tr_lang(key: &str, lang: Option<&str>, args: &[(&str, &str)]) -> String {
    let lang = normalize_language(lang.or(Some(&current_language())));
    let mut template = lookup(key, &lang);
    for (name, value) in args {
        template = template.replace(&format!("{{{name}}}"), value);
    }
    template
}

pub fn tr(key: &str) -> String {
    tr_lang(key, None, &[])
}

pub fn tr_args(key: &str, args: &[(&str, &str)]) -> String {
    tr_lang(key, None, args)
}

pub fn clean_message_line(text: &str) -> String {
    text.replace(LAYOUT_FILLER, "").trim().to_string()
}

fn month_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let mut names: Vec<&str> = MONTH_NAME_ALIASES.iter().map(|(n, _)| *n).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        let alternation = names
            .iter()
            .map(|n| regex::escape(n))
            .collect::<Vec<_>>()
            .join("|");
        Regex::new(&format!(r"(?i)\b({alternation})\b"))
            .unwrap_or_else(|_| Regex::new("$^").unwrap())
    })
}

pub fn localize_update_date(date_text: &str) -> String {
    localize_update_date_lang(date_text, None)
}

pub fn localize_update_date_lang(date_text: &str, language: Option<&str>) -> String {
    let target = normalize_language(language.or(Some(&current_language())));
    let names = month_names(&target);
    month_regex()
        .replace_all(date_text, |caps: &regex::Captures| {
            let matched = caps
                .get(0)
                .map(|m| m.as_str().to_lowercase())
                .unwrap_or_default();
            MONTH_NAME_ALIASES
                .iter()
                .find(|(alias, _)| *alias == matched)
                .map(|(_, idx)| names[*idx].to_string())
                .unwrap_or_else(|| {
                    caps.get(0)
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_default()
                })
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_locales_include_the_same_messages() {
        let bundles = translations();
        assert_eq!(bundles.len(), 18);
        let keys = bundles["ru"].as_object().unwrap();
        assert_eq!(keys.len(), 131);
        for (lang, messages) in bundles {
            for key in keys.keys() {
                assert!(messages[key].is_string(), "{lang}: {key}");
            }
        }
    }

    #[test]
    fn locale_and_date_are_localized() {
        assert_eq!(normalize_language(Some("en-US")), "en");
        assert_eq!(normalize_language(Some("ru_RU")), "ru");
        assert_eq!(
            localize_update_date_lang("10 January 2026", Some("ru")),
            "10 января 2026"
        );
        assert_eq!(
            tr_lang(
                "hosts_editor_issue_line",
                Some("ru"),
                &[("n", "8"), ("issue", "x")]
            ),
            "строка 8: x"
        );
    }
}
