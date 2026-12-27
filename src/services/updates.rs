use serde_json::Value;

use super::http_client;
use crate::core::constants::{
    APP_VERSION, GITHUB_RELEASES_API_URL, GITHUB_RELEASES_PAGE_URL, GITLAB_PROJECT,
    GITLAB_TAGS_API_URL,
};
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

fn release_version(tag: &str) -> Option<&str> {
    parse_version(tag)?;
    Some(tag.trim().trim_start_matches(['V', 'v']))
}

fn latest_release(fetch: impl Fn(&str) -> String) -> Option<(String, String)> {
    if let Ok(release) = serde_json::from_str::<Value>(&fetch(GITHUB_RELEASES_API_URL))
        && let Some(version) = release["tag_name"].as_str().and_then(release_version)
    {
        return Some((version.to_owned(), GITHUB_RELEASES_PAGE_URL.to_owned()));
    }
    // GitLab also publishes version tags without a corresponding release object.
    let tags = serde_json::from_str::<Vec<Value>>(&fetch(GITLAB_TAGS_API_URL)).ok()?;
    tags.iter()
        .filter_map(|tag| {
            let name = tag["name"].as_str()?;
            let version = release_version(name)?;
            Some((
                version.to_owned(),
                format!("{GITLAB_PROJECT}/-/tags/{name}"),
            ))
        })
        .max_by_key(|(version, _)| parse_version(version))
}

pub fn perform_update_check() -> UpdateCheckResult {
    let local = APP_VERSION.to_string();
    let Some((remote, url)) = latest_release(http_client::fetch_api) else {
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
    fn update_check_prefers_releases_and_falls_back_to_stable_tags() {
        let github = latest_release(|url| {
            assert_eq!(url, GITHUB_RELEASES_API_URL);
            r#"{"tag_name":"v1.4.2"}"#.into()
        });
        assert_eq!(
            github,
            Some(("1.4.2".into(), GITHUB_RELEASES_PAGE_URL.into()))
        );
        let gitlab = latest_release(|url| match url {
            GITLAB_TAGS_API_URL => {
                r#"[{"name":"v2.0.0-rc1"},{"name":"V1.9.0"},{"name":"V1.10.0"}]"#.into()
            }
            _ => String::new(),
        });
        assert_eq!(
            gitlab,
            Some(("1.10.0".into(), format!("{GITLAB_PROJECT}/-/tags/V1.10.0")))
        );
        assert!(latest_release(|_| "[]".into()).is_none());
    }
}
