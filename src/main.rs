#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod platform;
mod services;
mod ui;

use gpui::prelude::*;
use gpui::{
    App, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};

use crate::core::localization::{detect_system_language, set_current_language};
use crate::core::{constants, logging, settings};
use app::AppView;
use platform::acquire_instance_lock;
use services::dns::DNS_PROVIDER_ID;
use ui::{EmbeddedAssets, scaling};

fn main() {
    logging::setup_logging();

    let _lock = match acquire_instance_lock(&constants::app_data_dir()) {
        Ok(lock) => lock,
        Err(std::fs::TryLockError::WouldBlock) => {
            logging::warn("Another instance is already running");
            println!("Another instance is already running.");
            return;
        }
        Err(std::fs::TryLockError::Error(error)) => {
            logging::error(format!("Cannot open application lock: {error}"));
            return;
        }
    };

    let saved_lang =
        settings::get_setting("language").and_then(|v| v.as_str().map(|s| s.to_string()));
    set_current_language(saved_lang.as_deref().or(Some(&detect_system_language())));

    gpui_platform::application()
        .with_assets(EmbeddedAssets)
        .run(|cx: &mut App| {
            let available_height = cx
                .primary_display()
                .map(|d| f32::from(d.visible_bounds().size.height) as f64)
                .unwrap_or(1080.0);
            scaling::set_screen_available_height(available_height);

            let dns = settings::get_string("mechanism", "hosts") == DNS_PROVIDER_ID;
            let (width, height) = scaling::home_window_size(dns);
            // GPUI keeps this minimum for the window's lifetime, including scale decreases.
            let min_width = scaling::MIN_WINDOW_WIDTH;
            let min_height = 560.0_f32.min(height);
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);

            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(constants::WINDOW_TITLE.into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_background: if cfg!(windows) {
                        WindowBackgroundAppearance::Opaque
                    } else {
                        WindowBackgroundAppearance::Transparent
                    },
                    window_min_size: Some(size(px(min_width), px(min_height))),
                    is_resizable: true,
                    app_id: Some("com.avencores.goida-ai-unlocker".into()),
                    window_decorations: Some(WindowDecorations::Client),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(|cx| AppView::new(window, cx));
                    view.update(cx, |view, cx| view.start_background_checks(cx));
                    view
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });

    drop(_lock);
}
