//! Page routing and the simple, stateless pages of the main window.

mod backup_viewer;
mod home;
mod hosts_editor;

pub(super) use backup_viewer::{BackupViewerEvent, BackupViewerPage};
pub(super) use hosts_editor::{HostsEditorEvent, HostsEditorPage};

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, SharedString, Window, canvas, div, point, px,
};

use super::{AppView, PageKind};
use crate::core::constants::{APP_VERSION, GITLAB_PROJECT};
use crate::core::localization::{clean_message_line, tr, tr_args};
use crate::core::logging;
use crate::platform::open_target;
use crate::services::hosts::RestoreMode;
use crate::ui::scaling::{get_ui_scale, ui_scaled};
use crate::ui::{ButtonKind, button, font_family, icon, mono_family, rich_text, theme, tint_color};

fn page_root(dark: bool) -> gpui::Div {
    let p = theme::palette(dark);
    let s = get_ui_scale() as f32;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(20.0 * s))
        .font_family(font_family())
        .text_color(p.text)
}

fn card_box(dark: bool, max_width: f32, min_width: f32) -> gpui::Div {
    let p = theme::palette(dark);
    let s = get_ui_scale() as f32;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.0 * s))
        .w_full()
        .min_w(px(min_width * s))
        .max_w(px(max_width * s))
        .bg(p.card_bg)
        .border(px(2.5 * s))
        .border_color(p.card_border)
        .rounded(px(12.0 * s))
        .px(px(32.0 * s))
        .py(px(24.0 * s))
}

fn page_icon(name: &'static str, size: f32, dark: bool) -> gpui::Div {
    div().flex().items_center().justify_center().child(icon(
        name,
        ui_scaled(size),
        tint_color(dark, false, false),
    ))
}

fn message_line(text: &str, block: bool, dark: bool) -> AnyElement {
    let p = theme::palette(dark);
    let s = get_ui_scale() as f32;
    if block {
        div()
            .w_full()
            .flex()
            .justify_center()
            .text_align(gpui::TextAlign::Center)
            .font_family(font_family())
            .text_size(px(18.0 * s))
            .font_weight(FontWeight(500.0))
            .text_color(p.text)
            .bg(p.field_bg)
            .rounded(px(8.0 * s))
            .px(px(12.0 * s))
            .py(px(10.0 * s))
            .child(div().w_full().child(text.to_string()))
            .into_any_element()
    } else {
        div()
            .w_full()
            .flex()
            .justify_center()
            .text_align(gpui::TextAlign::Center)
            .font_family(font_family())
            .text_size(px(18.0 * s))
            .font_weight(FontWeight(500.0))
            .text_color(p.text)
            .pt(px(8.0 * s))
            .pb(px(4.0 * s))
            .child(div().w_full().child(text.to_string()))
            .into_any_element()
    }
}

fn lines_from_message(msg: &str) -> Vec<String> {
    msg.lines()
        .map(clean_message_line)
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn spinner_canvas(dark: bool, diameter: f32, angle_deg: f32) -> AnyElement {
    let color = theme::palette(dark).accent_start;
    let s = get_ui_scale() as f32;
    let d = diameter * s;
    let margin = 4.0 * s;
    let pen = 4.0 * s;
    canvas(
        move |_, _, _| {},
        move |bounds, _, window, _| {
            let center = point(
                bounds.origin.x + bounds.size.width / 2.0,
                bounds.origin.y + bounds.size.height / 2.0,
            );
            let r = d / 2.0 - margin;
            let r_out = r + pen / 2.0;
            let r_in = (r - pen / 2.0).max(0.5);
            let start = -angle_deg.to_radians();
            let sweep = 90.0_f32.to_radians();
            let steps = 18;
            let mut pts = Vec::new();
            for i in 0..=steps {
                let t = start + sweep * (i as f32 / steps as f32);
                pts.push(point(
                    center.x + px(r_out * t.cos()),
                    center.y + px(r_out * t.sin()),
                ));
            }
            for i in (0..=steps).rev() {
                let t = start + sweep * (i as f32 / steps as f32);
                pts.push(point(
                    center.x + px(r_in * t.cos()),
                    center.y + px(r_in * t.sin()),
                ));
            }
            let mut builder = PathBuilder::fill();
            builder.add_polygon(&pts, true);
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(d))
    .into_any_element()
}

impl AppView {
    pub fn render_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let dark = self.dark_theme;
        match self.page {
            PageKind::Home => div().into_any_element(),
            PageKind::Message => self.render_message_page(dark, cx),
            PageKind::UninstallChoice => self.render_uninstall_choice_page(dark, cx),
            PageKind::Processing => self.render_processing_page(dark),
            PageKind::UpdateAvailable => self.render_update_available_page(dark, cx),
            PageKind::NoUpdate => self.render_no_update_page(dark, cx),
            PageKind::Donate => self.render_donate_page(dark, cx),
            PageKind::About => self.render_about_page(dark, cx),
            PageKind::HostsEditor => {
                if let Some(page) = self.editor_page.clone() {
                    div().size_full().child(page).into_any_element()
                } else {
                    div().into_any_element()
                }
            }
            PageKind::BackupViewer => {
                if let Some(page) = self.backup_page.clone() {
                    div().size_full().child(page).into_any_element()
                } else {
                    div().into_any_element()
                }
            }
        }
    }

    fn render_message_page(&mut self, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(msg_state) = self.message.clone() else {
            return div().into_any_element();
        };
        let icon_name = if msg_state.success {
            "check-circle.svg"
        } else {
            "x-circle.svg"
        };
        let mut card = card_box(dark, 420.0, 240.0).child(page_icon(icon_name, 48.0, dark));
        for line in lines_from_message(&msg_state.msg) {
            card = card.child(message_line(&line, msg_state.word_wrap, dark));
        }
        let retry_action = if !msg_state.success && !msg_state.retry_action.is_empty() {
            Some(msg_state.retry_action.clone())
        } else {
            None
        };
        if let Some(action) = retry_action.clone() {
            let retry_btn = button(
                "message-retry",
                tr("retry"),
                ButtonKind::Primary,
                dark,
                true,
                None,
                cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.retry_action(&action, cx);
                }),
            );
            card = card.child(retry_btn);
        }
        let ok_kind = if retry_action.is_some() {
            ButtonKind::Theme
        } else {
            ButtonKind::Primary
        };
        let ok_btn = button(
            "message-ok",
            tr("back_to_main_menu"),
            ok_kind,
            dark,
            true,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.go_home(cx)),
        );
        card = card.child(ok_btn);
        page_root(dark).child(card).into_any_element()
    }

    fn render_uninstall_choice_page(&mut self, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let title = clean_message_line(&tr("uninstall_choice_title"));
        let info = clean_message_line(&tr("uninstall_choice_info"));
        let title_block = div()
            .w_full()
            .flex()
            .justify_center()
            .text_align(gpui::TextAlign::Center)
            .font_family(font_family())
            .text_size(px(18.0 * s))
            .font_weight(FontWeight::BOLD)
            .text_color(p.text)
            .bg(p.field_bg)
            .rounded(px(8.0 * s))
            .px(px(12.0 * s))
            .py(px(10.0 * s))
            .child(div().w_full().child(title));
        let info_block = message_line(&info, true, dark);
        let card = card_box(dark, 420.0, 240.0)
            .child(page_icon("trash.svg", 48.0, dark))
            .child(title_block)
            .child(info_block)
            .child(button(
                "uninstall-backup",
                tr("uninstall_choice_backup"),
                ButtonKind::Primary,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.begin_uninstall(RestoreMode::Backup, cx);
                }),
            ))
            .child(button(
                "uninstall-clean",
                tr("uninstall_choice_clean"),
                ButtonKind::Danger,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.begin_uninstall(RestoreMode::Clean, cx);
                }),
            ))
            .child(button(
                "uninstall-cancel",
                tr("cancel"),
                ButtonKind::Theme,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| this.go_home(cx)),
            ));
        page_root(dark).child(card).into_any_element()
    }

    fn render_processing_page(&mut self, dark: bool) -> AnyElement {
        let action = self
            .processing_action
            .clone()
            .unwrap_or_else(|| "install".into());
        let key = match action.as_str() {
            "install" => "processing_install",
            "update" => "processing_update",
            "uninstall" => "processing_uninstall",
            "save" => "processing_save",
            "open" => "processing_open",
            "check_updates" => "processing_check_updates",
            other => {
                logging::warn(format!("Unknown processing action: {other:?}"));
                "processing_install"
            }
        };
        let msg = tr(key);
        let elapsed = self.page_started_at.elapsed().as_secs_f32();
        let angle = (elapsed / 0.07).floor() * 30.0;
        let card = card_box(dark, 420.0, 240.0).child(spinner_canvas(dark, 40.0, angle));
        let mut card = card;
        for line in lines_from_message(&msg) {
            card = card.child(message_line(&line, true, dark));
        }
        page_root(dark).child(card).into_any_element()
    }

    fn render_update_available_page(&mut self, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some((local, latest, url)) = self.update_available.clone() else {
            return div().into_any_element();
        };
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let texts = [
            tr_args("installed_version", &[("version", &local)]),
            tr_args("latest_version", &[("version", &latest)]),
            tr("new_version_available"),
        ];
        let mut card = card_box(dark, 460.0, 420.0).child(page_icon("alert.svg", 48.0, dark));
        for text in texts {
            let cleaned = clean_message_line(&text);
            if cleaned.contains("<b>") || cleaned.contains("<span") {
                let st = rich_text(&cleaned);
                card = card.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .text_align(gpui::TextAlign::Center)
                        .font_family(font_family())
                        .text_size(px(18.0 * s))
                        .font_weight(FontWeight(500.0))
                        .text_color(p.text)
                        .bg(p.field_bg)
                        .rounded(px(8.0 * s))
                        .px(px(12.0 * s))
                        .py(px(10.0 * s))
                        .child(st),
                );
            } else {
                card = card.child(message_line(&cleaned, true, dark));
            }
        }
        let url_clone = url.clone();
        card = card
            .child(button(
                "update-download",
                tr("download"),
                ButtonKind::Primary,
                dark,
                true,
                None,
                cx.listener(move |_this, _: &ClickEvent, _window, _cx| {
                    open_target(&url_clone);
                }),
            ))
            .child(button(
                "update-back",
                tr("back_to_main_menu"),
                ButtonKind::Primary,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| this.go_home(cx)),
            ));
        page_root(dark).child(card).into_any_element()
    }

    fn render_no_update_page(&mut self, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some((local, latest)) = self.no_update.clone() else {
            return div().into_any_element();
        };
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let texts = [
            tr_args("installed_version", &[("version", &local)]),
            tr_args("latest_version_padded", &[("version", &latest)]),
            tr("latest_version_installed"),
        ];
        let mut card =
            card_box(dark, 460.0, 420.0).child(page_icon("check-circle.svg", 48.0, dark));
        for text in texts {
            let cleaned = clean_message_line(&text);
            if cleaned.contains("<b>") || cleaned.contains("<span") {
                let st = rich_text(&cleaned);
                card = card.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .text_align(gpui::TextAlign::Center)
                        .font_family(font_family())
                        .text_size(px(18.0 * s))
                        .font_weight(FontWeight(500.0))
                        .text_color(p.text)
                        .bg(p.field_bg)
                        .rounded(px(8.0 * s))
                        .px(px(12.0 * s))
                        .py(px(10.0 * s))
                        .child(st),
                );
            } else {
                card = card.child(message_line(&cleaned, true, dark));
            }
        }
        card = card.child(button(
            "no-update-back",
            tr("back_to_main_menu"),
            ButtonKind::Primary,
            dark,
            true,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.go_home(cx)),
        ));
        page_root(dark).child(card).into_any_element()
    }

    fn render_donate_page(&mut self, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let title = div()
            .font_family(font_family())
            .text_size(px(22.0 * s))
            .font_weight(FontWeight(600.0))
            .text_color(p.text)
            .child(tr("donate_title"));
        let number_block = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .font_family(mono_family())
            .text_size(px(16.0 * s))
            .text_color(p.text)
            .bg(p.field_bg)
            .border(px(1.0 * s))
            .border_color(p.card_border)
            .rounded(px(8.0 * s))
            .px(px(14.0 * s))
            .py(px(10.0 * s))
            .child("SBER: ")
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child("2202 2050 1464 4675"),
            );
        let copy_label = if self.donate_copied {
            tr("copied")
        } else {
            tr("copy_card")
        };
        let card = card_box(dark, 440.0, 240.0)
            .child(title)
            .child(page_icon("sber.svg", 48.0, dark))
            .child(number_block)
            .child(button(
                "donate-copy",
                copy_label,
                ButtonKind::Primary,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| this.copy_card_number(cx)),
            ))
            .child(div().h(px(4.0 * s)))
            .child(button(
                "donate-back",
                format!("  {}  ", tr("back_to_menu")),
                ButtonKind::Theme,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| this.go_home(cx)),
            ));
        page_root(dark).child(card).into_any_element()
    }

    fn render_about_page(&mut self, dark: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let grid_width = 276.0 * s;
        let social_width = 84.0 * s;
        let socials: Vec<(&str, &str, &str)> = vec![
            ("GitHub", "https://github.com/AvenCores", "github.svg"),
            ("Telegram", "https://t.me/avencoresyt", "send.svg"),
            ("YouTube", "https://youtube.com/@avencores", "play.svg"),
            ("RuTube", "https://rutube.ru/channel/34072414", "video.svg"),
            ("Dzen", "https://dzen.ru/avencores", "book-open.svg"),
            ("VK", "https://vk.com/avencoresreuploads", "users.svg"),
        ];

        let title_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.0 * s))
            .child(
                div()
                    .font_family(font_family())
                    .text_size(px(25.0 * s))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text)
                    .child("Goida AI Unlocker"),
            )
            .child(
                div()
                    .font_family(font_family())
                    .text_size(px(15.0 * s))
                    .text_color(p.text_dim)
                    .child(format!("(v{APP_VERSION})")),
            );
        let info = div()
            .font_family(font_family())
            .text_size(px(11.0 * s))
            .text_color(p.author_color)
            .child(tr("author_label"));

        let mut grid = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_center()
            .gap_x(px(12.0 * s))
            .gap_y(px(10.0 * s))
            .w(px(grid_width));
        let mut row = div()
            .flex()
            .flex_row()
            .gap_x(px(12.0 * s))
            .w(px(grid_width));
        let mut count = 0;
        for (label, url, icon_name) in socials.into_iter() {
            let url_owned = url.to_string();
            let btn = div()
                .id(SharedString::from(format!("about-social-{label}")))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.0 * s))
                .w(px(social_width))
                .px(px(6.0 * s))
                .py(px(6.0 * s))
                .rounded(px(8.0 * s))
                .border(px(1.5 * s))
                .border_color(p.btn_border)
                .bg(p.btn_bg)
                .text_color(p.btn_text)
                .cursor_pointer()
                .hover(move |style| style.bg(p.btn_hover))
                .child(icon(icon_name, ui_scaled(24.0), rgb_1a()))
                .child(
                    div()
                        .font_family(font_family())
                        .text_size(px(13.0 * s))
                        .font_weight(FontWeight(500.0))
                        .child(label),
                )
                .on_click(cx.listener(move |_this, _: &ClickEvent, _window, _cx| {
                    open_target(&url_owned);
                }));
            row = row.child(btn);
            count += 1;
            if count % 3 == 0 {
                grid = grid.child(row);
                row = div()
                    .flex()
                    .flex_row()
                    .gap_x(px(12.0 * s))
                    .w(px(grid_width));
            }
        }
        if count % 3 != 0 {
            grid = grid.child(row);
        }

        let repo_button = button(
            "about-repo",
            tr("repository"),
            ButtonKind::Tool,
            dark,
            true,
            Some(("github.svg", 24.0, rgb_1a())),
            cx.listener(move |_this, _: &ClickEvent, _window, _cx| {
                open_target(GITLAB_PROJECT);
            }),
        )
        .w(px(grid_width));

        let card = card_box(dark, 500.0, 240.0)
            .px(px(24.0 * s))
            .py(px(24.0 * s))
            .child(page_icon("bulb.svg", 40.0, dark))
            .child(title_row)
            .child(info)
            .child(div().h(px(4.0 * s)))
            .child(grid)
            .child(div().h(px(4.0 * s)))
            .child(repo_button)
            .child(div().h(px(4.0 * s)))
            .child(button(
                "about-back",
                format!("  {}  ", tr("back_to_menu")),
                ButtonKind::Theme,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, _window, cx| this.go_home(cx)),
            ));
        page_root(dark).child(card).into_any_element()
    }
}

fn rgb_1a() -> Hsla {
    gpui::rgb(0x1a1a1a).into()
}
