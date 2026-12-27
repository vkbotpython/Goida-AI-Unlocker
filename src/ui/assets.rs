//! Embedded application assets and SVG color handling for GPUI.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets/icons"]
#[prefix = "icons/"]
pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let key = path.strip_prefix("assets/").unwrap_or(path);
        Ok(EmbeddedAssets::get(key).map(|file| {
            if key.ends_with(".svg") {
                let text = String::from_utf8_lossy(&file.data);
                let replaced = replace_svg_colors(&text);
                Cow::Owned(replaced.into_bytes())
            } else {
                file.data
            }
        }))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let prefix = path.trim_start_matches("assets/").trim_end_matches('/');
        let prefix = if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}/")
        };
        Ok(EmbeddedAssets::iter()
            .filter(|name| name.starts_with(&prefix))
            .map(SharedString::from)
            .collect())
    }
}

pub fn icon_path(name: &str) -> SharedString {
    SharedString::from(format!("assets/icons/{name}"))
}

fn replace_svg_colors(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 32);
    let mut rest = src;
    loop {
        let Some(start) = rest.find("\"#") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let after_quote = &rest[start + 1..];
        let Some(end) = after_quote.find('"') else {
            out.push_str(&rest[start..]);
            break;
        };
        out.push_str("\"currentColor\"");
        rest = &after_quote[end + 1..];
    }
    out
}

#[test]
fn ui_assets_only_embed_icons_and_keep_their_paths() {
    assert!(EmbeddedAssets::iter().all(|path| path.starts_with("icons/")));
    let icon = EmbeddedAssets.load(&icon_path("settings.svg")).unwrap();
    assert!(icon.is_some());
}
