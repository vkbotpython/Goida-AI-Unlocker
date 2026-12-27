use serde_json::Value;

use super::http_client;
use crate::core::constants::{APP_VERSION, SOURCEFORGE_FILES_URL, SOURCEFORGE_RELEASE_API_URL};
use crate::core::localization::tr;

pub enum UpdateCheckResult {
    Ready {
        local: String,
        remote: String,
        url: String,
    },
    NoUpdate {
        local: String,
        remote: String,
    },
    Error(String),
}

fn parse_version(tag: &str) -> Option<[u64; 3]> {
    let tag = tag.trim();
    let mut parts = tag.strip_prefix(['V', 'v']).unwrap_or(tag).split('.');
    let mut version = [0; 3];
    for number in &mut version {
        let part = parts.next()?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

fn parse_release(body: &str) -> Option<(String, String)> {
    let data: Value = serde_json::from_str(body).ok()?;
    // SourceForge picks one build, but the release folder contains all platforms.
    let path = data["release"]["filename"].as_str()?;
    let (tag, file) = path.strip_prefix('/')?.split_once('/')?;
    if file.is_empty() || tag != tag.trim() {
        return None;
    }
    parse_version(tag)?;
    let version = tag.trim_start_matches(['V', 'v']);
    Some((
        version.to_owned(),
        format!("{SOURCEFORGE_FILES_URL}/{tag}/"),
    ))
}

pub fn perform_update_check() -> UpdateCheckResult {
    let local = APP_VERSION.to_string();
    let body = http_client::fetch_api(SOURCEFORGE_RELEASE_API_URL);
    let Some((remote, url)) = parse_release(&body) else {
        return UpdateCheckResult::Error(format!(
            "{}\n{}\n{}",
            tr("updates_check_failed"),
            tr("update_info_unavailable"),
            tr("vpn_hint")
        ));
    };
    if parse_version(&remote) > parse_version(&local) {
        UpdateCheckResult::Ready { local, remote, url }
    } else {
        UpdateCheckResult::NoUpdate { local, remote }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_numerically() {
        assert!(parse_version("V1.10.0") > parse_version("v1.9.0"));
        assert_eq!(parse_version(" 1.4.1 "), Some([1, 4, 1]));
        assert_eq!(parse_version("1.5.0-beta"), None);
    }

    #[test]
    fn sourceforge_release_links_to_the_version_folder() {
        let body = r#"{"release":{"filename":"/V1.4.1/Goida_AI_Unlocker_macOS_x86_64.7z"}}"#;
        assert_eq!(
            parse_release(body),
            Some(("1.4.1".into(), format!("{SOURCEFORGE_FILES_URL}/V1.4.1/")))
        );
    }

    #[test]
    fn sourceforge_rejects_invalid_responses_and_prereleases() {
        for body in [
            "",
            r#"{"release":null}"#,
            r#"{"release":{"filename":"/app.exe"}}"#,
            r#"{"release":{"filename":"/V1.5.0/"}}"#,
            r#"{"release":{"filename":"/V1.5.0-beta/app.exe"}}"#,
        ] {
            assert!(parse_release(body).is_none(), "{body}");
        }
    }
}
