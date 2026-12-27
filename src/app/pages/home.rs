use gpui::prelude::*;
use gpui::{
    Anchor, AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Pixels, SharedString, Size, Stateful, Window, anchored, deferred, div, point,
    px, size,
};

use crate::app::{AppView, ComboKind, PageKind, PopupCloseAction, PopupKind, StatusKind};
use crate::core::constants::{APP_VERSION, COLOR_ERROR, COLOR_SUCCESS};
use crate::core::localization::{current_language, localize_update_date, tr, tr_args};
use crate::services::dns::{DNS_PROVIDER_ID, get_dns_providers};
use crate::ui::scaling::{get_ui_scale, ui_scaled};
use crate::ui::{ButtonKind, button, font_family, rich_text, theme, tint_color};

fn home_resize_target(
    current: Size<Pixels>,
    pending_width: Option<f32>,
    measured_height: f32,
) -> Option<Size<Pixels>> {
    // The viewport can still have the old width until the OS processes a resize.
    // Preserve it only for content changes, e.g. a wrapped status label.
    let target = size(
        pending_width.map(px).unwrap_or(current.width),
        px(measured_height),
    );
    ((current.width - target.width).abs() >= px(1.0)
        || (current.height - target.height).abs() >= px(1.0))
    .then_some(target)
}

#[test]
fn scale_change_and_content_reflow_use_different_widths() {
    let initial = size(px(832.0), px(1230.0));
    let smaller = size(px(640.0), px(947.0));
    assert_eq!(
        home_resize_target(initial, Some(640.0), 947.0),
        Some(smaller)
    );
    assert_eq!(
        home_resize_target(smaller, Some(832.0), 1230.0),
        Some(initial)
    );
    assert_eq!(
        home_resize_target(smaller, None, 968.0),
        Some(size(px(640.0), px(968.0)))
    );
    assert_eq!(home_resize_target(smaller, None, 947.5), None);
}

impl AppView {
    pub fn render_home_wrapper(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        fitting_width: bool,
    ) -> AnyElement {
        let dark = self.dark_theme;
        let s = get_ui_scale() as f32;
        let page_alpha = self
            .transition_start
            .map(|start| (start.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0))
            .unwrap_or(1.0);

        let home_content = self.render_home(window, cx);
        let view = cx.weak_entity();
        let measured = self.measured_height;
        let pending_width = self.pending_home_width;
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .on_children_prepainted(move |children, window, cx| {
                let Some(column) = children.first() else {
                    return;
                };
                let height = f32::from(column.size.height)
                    + ui_scaled(32.0)
                    + ui_scaled(20.0)
                    + ui_scaled(44.0)
                    + 4.0;
                if (pending_width.is_none() && (measured - height).abs() < 1.0)
                    || window.is_maximized()
                    || window.is_fullscreen()
                {
                    return;
                }
                let view = view.clone();
                window.defer(cx, move |window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this.page != PageKind::Home || this.pending_home_width != pending_width {
                            return;
                        }
                        this.pending_home_width = None;
                        this.measured_height = height;
                        // Don't counter a manual resize with an automatic height change.
                        if !fitting_width
                            && let Some(target) =
                                home_resize_target(window.viewport_size(), pending_width, height)
                        {
                            crate::platform::resize_window(window, target, cx);
                        }
                    });
                });
            })
            .id("home-scroll")
            .overflow_y_scroll()
            .child(home_content);

        let settings_click = cx.listener(|this, _: &ClickEvent, _window, cx| {
            if this.popup.is_some() {
                this.close_popup(PopupCloseAction::Close, cx);
            } else {
                this.open_popup(PopupKind::Settings, cx);
            }
        });
        let settings_btn = button(
            "settings-button",
            "",
            ButtonKind::Footer,
            dark,
            true,
            Some(("settings.svg", 20.0, tint_color(dark, true, false))),
            settings_click,
        );
        let popup_el = if self.popup.is_some() {
            Some(self.render_popup(window, cx))
        } else {
            None
        };
        let mut settings_wrapper = div().relative().child(settings_btn);
        if let Some(popup) = popup_el {
            settings_wrapper = settings_wrapper.child(popup);
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .opacity(page_alpha)
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .flex_shrink_0()
                    .justify_start()
                    .w_full()
                    .px(px(20.0 * s))
                    .pb(px(20.0 * s))
                    .child(settings_wrapper),
            )
            .into_any_element()
    }

    fn render_home(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let dark = self.dark_theme;
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let is_dns = self.is_dns_mechanism();
        let installed = if is_dns {
            self.dns_manager
                .get_cached_install_state(&self.current_dns_provider)
        } else {
            self.hosts_manager.is_installed(&self.current_provider)
        };

        // DNS / Hosts status texts
        let (version_text, update_date_text, install_mode) = if is_dns {
            let (servers, key, color) = match &self.status {
                Some(StatusKind::Dns(d)) if !d.date.is_empty() => {
                    (d.date.clone(), d.key.clone(), d.color.as_str())
                }
                _ => (
                    self.dns_provider_servers_text(),
                    if installed {
                        "installed".to_string()
                    } else {
                        "not_installed".to_string()
                    },
                    if installed {
                        COLOR_SUCCESS
                    } else {
                        COLOR_ERROR
                    },
                ),
            };
            let status_word = tr(if key == "installed" {
                "status_installed"
            } else {
                "status_not_installed"
            });
            let text = tr_args(
                "dns_servers_status_label",
                &[
                    ("servers", &servers),
                    ("color", color),
                    ("status", &status_word),
                ],
            );
            (None, text, "install".to_string())
        } else {
            let (version, date, mode) = match &self.status {
                Some(StatusKind::Hosts(st)) => {
                    let status_word = tr(&format!("hosts_status_{}", st.key));
                    let version = tr_args(
                        "hosts_version_status",
                        &[("color", &st.color), ("status", &status_word)],
                    );
                    let date = if !st.date.is_empty() {
                        tr_args(
                            "hosts_update_date",
                            &[("date", &localize_update_date(&st.date))],
                        )
                    } else {
                        tr("hosts_update_date_unknown")
                    };
                    let mode = if st.key == "outdated" {
                        "update".to_string()
                    } else {
                        "install".to_string()
                    };
                    (version, date, mode)
                }
                _ => (
                    tr("version_checking"),
                    tr("update_date_checking"),
                    "install".to_string(),
                ),
            };
            (Some(version), date, mode)
        };

        let status_color = if installed {
            COLOR_SUCCESS
        } else {
            COLOR_ERROR
        };
        let caption_text = format!("{} - ", tr("unlock_status_caption"));
        let state_word = tr(if installed {
            "status_installed"
        } else {
            "status_not_installed"
        });
        let state_html =
            format!("<span style='color:{status_color}; font-weight:bold;'>{state_word}</span>");

        let lang = current_language();
        let wide_status = matches!(
            lang.as_str(),
            "ru" | "de" | "uk" | "be" | "pl" | "pt" | "it" | "nl" | "sv"
        );
        let card_width = if wide_status && s > 1.0 { 348.0 } else { 325.0 };
        let provider_width = card_width - 70.0;

        // mechanism combo
        let mechanism_label = if is_dns {
            tr("mechanism_dns")
        } else {
            tr("mechanism_hosts")
        };
        let mechanism_button = self.render_combo_button(
            "combo-mechanism",
            mechanism_label,
            None,
            ComboKind::Mechanism,
            dark,
            cx,
        );
        let mut mechanism_dropdown: Option<AnyElement> = None;
        if self.open_combo == Some(ComboKind::Mechanism) {
            mechanism_dropdown = Some(self.render_combo_dropdown(
                ComboKind::Mechanism,
                vec![
                    (tr("mechanism_hosts"), "hosts".to_string()),
                    (tr("mechanism_dns"), DNS_PROVIDER_ID.to_string()),
                ],
                if is_dns { 1 } else { 0 },
                Some(card_width - 32.0),
                dark,
                cx,
            ));
        }
        let mut mechanism_wrap = div().w_full().relative().child(mechanism_button);
        if let Some(dd) = mechanism_dropdown {
            mechanism_wrap = mechanism_wrap.child(dd);
        }
        let mut status_card = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(ui_scaled(8.0)))
            .w_full()
            .bg(p.card_bg)
            .border(px(2.0))
            .border_color(p.card_border)
            .rounded(px(12.0 * s))
            .px(px(ui_scaled(16.0) - 2.0))
            .py(px(ui_scaled(12.0) - 2.0))
            .child(mechanism_wrap);

        if !is_dns {
            let provider_label = if self.current_provider == "geohide" {
                tr("provider_geohide")
            } else {
                tr("provider_malw")
            };
            let provider_combo = self.render_combo_button(
                "combo-provider",
                provider_label,
                Some(provider_width),
                ComboKind::Provider,
                dark,
                cx,
            );
            let mut provider_dropdown: Option<AnyElement> = None;
            if self.open_combo == Some(ComboKind::Provider) {
                provider_dropdown = Some(self.render_combo_dropdown(
                    ComboKind::Provider,
                    vec![
                        (tr("provider_malw"), "dns.malw.link".to_string()),
                        (tr("provider_geohide"), "geohide".to_string()),
                    ],
                    if self.current_provider == "geohide" {
                        1
                    } else {
                        0
                    },
                    Some(provider_width),
                    dark,
                    cx,
                ));
            }
            let mut provider_wrap = div()
                .relative()
                .w(px(provider_width * s))
                .child(provider_combo);
            if let Some(dd) = provider_dropdown {
                provider_wrap = provider_wrap.child(dd);
            }
            let site_button = button(
                "provider-site",
                "",
                ButtonKind::Icon,
                dark,
                true,
                Some(("globe.svg", 18.0, tint_color(dark, false, false))),
                cx.listener(|this, _: &ClickEvent, _window, _cx| {
                    this.open_current_provider_site();
                }),
            )
            .size(px(32.0 * s));
            status_card = status_card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0 * s))
                    .w_full()
                    .child(provider_wrap)
                    .child(site_button),
            );
        } else {
            let dns_choices = get_dns_providers();
            let selected_idx = dns_choices
                .iter()
                .position(|(_, id)| *id == self.current_dns_provider)
                .unwrap_or(0);
            let dns_label = dns_choices
                .get(selected_idx)
                .map(|(n, _)| n.clone())
                .unwrap_or_else(|| tr("provider_xbox_dns"));
            let dns_combo = self.render_combo_button(
                "combo-dns",
                dns_label,
                Some(provider_width),
                ComboKind::DnsProvider,
                dark,
                cx,
            );
            let mut dns_dropdown: Option<AnyElement> = None;
            if self.open_combo == Some(ComboKind::DnsProvider) {
                dns_dropdown = Some(self.render_combo_dropdown(
                    ComboKind::DnsProvider,
                    dns_choices.clone(),
                    selected_idx,
                    Some(provider_width),
                    dark,
                    cx,
                ));
            }
            let mut dns_wrap = div().relative().w(px(provider_width * s)).child(dns_combo);
            if let Some(dd) = dns_dropdown {
                dns_wrap = dns_wrap.child(dd);
            }
            let site_button = button(
                "dns-site",
                "",
                ButtonKind::Icon,
                dark,
                true,
                Some(("globe.svg", 18.0, tint_color(dark, false, false))),
                cx.listener(|this, _: &ClickEvent, _window, _cx| {
                    this.open_current_provider_site();
                }),
            )
            .size(px(32.0 * s));
            status_card = status_card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0 * s))
                    .w_full()
                    .child(dns_wrap)
                    .child(site_button),
            );
        }

        // status row
        let line_height = (ui_scaled(16.0) * 4.0 / 3.0).round();
        let status_lines = if wide_status || s > 1.0 { 2.0 } else { 1.0 };
        let status_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .w_full()
            .bg(p.card_bg)
            .border(px(2.0))
            .border_color(p.card_border)
            .rounded(px(12.0 * s))
            .min_h(px(2.0 * ui_scaled(8.0) + status_lines * line_height))
            .line_height(px(line_height))
            .px(px(6.0 * s))
            .py(px(5.0 * s))
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(font_family())
                    .text_size(px(16.0 * s))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.text)
                    .whitespace_nowrap()
                    .child(caption_text),
            )
            .child(
                div()
                    .font_family(font_family())
                    .text_size(px(16.0 * s))
                    .min_w_0()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.text)
                    .child(rich_text(&state_html)),
            );
        status_card = status_card.child(status_row);

        if !is_dns && let Some(version) = version_text {
            status_card = status_card.child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .min_h(px(ui_scaled(43.0)))
                    .line_height(px(ui_scaled(21.0)))
                    .border(px(2.0))
                    .border_color(p.card_border)
                    .rounded(px(12.0 * s))
                    .text_align(gpui::TextAlign::Center)
                    .font_family(font_family())
                    .text_size(px(16.0 * s))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.text)
                    .pt(px(10.0 * s))
                    .px(px(8.0 * s))
                    .pb(px(4.0 * s))
                    .child(div().w_full().child(rich_text(&version))),
            );
        }
        status_card = status_card.child(
            div()
                .w(px(ui_scaled(card_width - 36.0)))
                .flex()
                .justify_center()
                .items_center()
                .my(px(ui_scaled(2.0)))
                .min_h(px(ui_scaled(31.0)))
                .line_height(px(ui_scaled(19.0)))
                .border(px(2.0))
                .border_color(p.card_border)
                .text_align(gpui::TextAlign::Center)
                .font_family(font_family())
                .text_size(px(14.0 * s))
                .text_color(p.text)
                .rounded(px(8.0 * s))
                .px(px(8.0 * s))
                .py(px(4.0 * s))
                .child(div().w_full().child(rich_text(&update_date_text))),
        );

        // app title
        let title = div()
            .flex()
            .flex_row()
            .items_start()
            .h(px(ui_scaled(37.0)))
            .line_height(px(ui_scaled(33.0)))
            .justify_center()
            .gap(px(8.0 * s))
            .child(
                div()
                    .font_family(font_family())
                    .text_size(px((25.0 * s).round_ties_even()))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text)
                    .child("Goida AI Unlocker"),
            )
            .child(
                div()
                    .font_family(font_family())
                    .pt(px(ui_scaled(4.0)))
                    .text_size(px(ui_scaled(15.0)))
                    .text_color(p.text_dim)
                    .child(format!("(v{APP_VERSION})")),
            );

        let install_label = tr(if install_mode == "update" {
            "install_button_update"
        } else {
            "install_button_install"
        });
        let mode_for_install = install_mode.clone();
        let install_button = button(
            "home-install",
            install_label,
            ButtonKind::Primary,
            dark,
            true,
            Some(("settings.svg", 18.0, gpui::rgb(0xffffff).into())),
            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.start_installation(&mode_for_install, cx);
            }),
        )
        .w_full();
        let uninstall_button = button(
            "home-uninstall",
            tr("uninstall_button"),
            ButtonKind::Danger,
            dark,
            true,
            Some(("trash.svg", 18.0, gpui::rgb(0xffffff).into())),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.start_installation("uninstall", cx);
            }),
        )
        .w_full();

        let open_hosts_button = button(
            "home-open-hosts",
            tr("open_hosts_button"),
            ButtonKind::Tool,
            dark,
            true,
            Some(("book-open.svg", 18.0, gpui::rgb(0x1a1a1a).into())),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.show_hosts_editor(window, cx);
            }),
        )
        .w_full();
        let backup_hosts_button = button(
            "home-backup-hosts",
            tr("backup_hosts_button"),
            ButtonKind::Tool,
            dark,
            true,
            Some(("clock.svg", 18.0, gpui::rgb(0x1a1a1a).into())),
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.show_hosts_backup_viewer(window, cx);
            }),
        )
        .w_full();

        let donate_button = button(
            "home-donate",
            tr("donate_button"),
            ButtonKind::Tool,
            dark,
            true,
            Some(("heart.svg", 18.0, gpui::rgb(0x1a1a1a).into())),
            cx.listener(|this, _: &ClickEvent, _window, cx| this.show_donate(cx)),
        )
        .w_full();
        let update_button = button(
            "home-update",
            tr("update_button"),
            ButtonKind::Tool,
            dark,
            true,
            Some(("refresh.svg", 18.0, gpui::rgb(0x1a1a1a).into())),
            cx.listener(|this, _: &ClickEvent, _window, cx| this.check_for_updates(cx)),
        )
        .w_full();
        let about_button = button(
            "home-about",
            tr("about_button"),
            ButtonKind::Tool,
            dark,
            true,
            Some(("info.svg", 18.0, gpui::rgb(0x1a1a1a).into())),
            cx.listener(|this, _: &ClickEvent, _window, cx| this.show_about(cx)),
        )
        .w_full();

        let action_height = px(2.0 * ui_scaled(12.0) + line_height);
        let mut column = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .my_auto()
            .gap(px(ui_scaled(24.0)))
            .w(px(ui_scaled(card_width) + 2.0 * ui_scaled(20.0)))
            .p(px(ui_scaled(20.0)))
            .child(title)
            .child(status_card)
            .child(install_button.h(action_height).py_0())
            .child(uninstall_button.h(action_height).py_0());
        if !is_dns {
            column = column
                .child(open_hosts_button.h(px(ui_scaled(44.0))))
                .child(backup_hosts_button.h(px(ui_scaled(44.0))));
        }
        column = column
            .child(donate_button.h(px(ui_scaled(44.0))))
            .child(update_button.h(px(ui_scaled(44.0))))
            .child(about_button.h(px(ui_scaled(44.0))));

        column.into_any_element()
    }

    fn render_combo_button(
        &self,
        id: &'static str,
        label: String,
        width: Option<f32>,
        kind: ComboKind,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let mut el = div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(ui_scaled(38.0)))
            .px(px(12.0 * s))
            .rounded(px(8.0 * s))
            .border(px(2.0))
            .border_color(p.card_border)
            .bg(p.card_bg)
            .text_color(p.text)
            .text_size(px(15.0 * s))
            .font_weight(FontWeight::NORMAL)
            .font_family(font_family())
            .cursor_pointer()
            .hover(move |style| style.bg(p.field_bg))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(label),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                if this.open_combo == Some(kind) {
                    this.open_combo = None;
                } else {
                    this.popup = None;
                    this.open_combo = Some(kind);
                }
                cx.notify();
            }));
        if let Some(w) = width {
            el = el.w(px(w * s));
        } else {
            el = el.w_full();
        }
        el
    }

    fn render_combo_dropdown(
        &mut self,
        kind: ComboKind,
        items: Vec<(String, String)>,
        selected: usize,
        width: Option<f32>,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let mut list = div()
            .occlude()
            .flex()
            .flex_col()
            .p(px(4.0 * s))
            .rounded(px(8.0 * s))
            .border(px(1.5 * s))
            .border_color(p.card_border)
            .bg(p.card_bg)
            .text_color(p.text)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(4.0 * s), gpui::hsla(0.0, 0.0, 0.0, 0.25))
                    .blur_radius(px(10.0 * s)),
            ])
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.open_combo = None;
                cx.notify();
            }));
        if let Some(w) = width {
            list = list.w(px(w * s));
        }
        for (idx, (label, data)) in items.into_iter().enumerate() {
            let is_selected = idx == selected;
            let row = div()
                .id(SharedString::from(format!("combo-item-{kind:?}-{idx}")))
                .flex()
                .flex_row()
                .items_center()
                .h(px(30.0 * s))
                .px(px(10.0 * s))
                .rounded(px(6.0 * s))
                .text_size(px(15.0 * s))
                .font_family(font_family())
                .cursor_pointer()
                .when(is_selected, |el| {
                    el.bg(p.combo_sel).text_color(gpui::white())
                })
                .when(!is_selected, |el| {
                    el.hover(move |style| style.bg(p.field_bg))
                })
                .child(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.select_combo_item(kind, &data, cx);
                }));
            list = list.child(row);
        }
        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .offset(point(px(0.0), px(2.0 * s)))
                .snap_to_window_with_margin(px(4.0))
                .child(list),
        )
        .priority(20)
        .into_any_element()
    }

    fn select_combo_item(&mut self, kind: ComboKind, data: &str, cx: &mut Context<Self>) {
        match kind {
            ComboKind::Mechanism => self.on_mechanism_changed(data.to_string(), cx),
            ComboKind::Provider => self.on_provider_changed(data.to_string(), cx),
            ComboKind::DnsProvider => self.on_dns_provider_changed(data.to_string(), cx),
        }
    }

    pub fn render_update_badge(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dark = self.dark_theme;
        let remote = self
            .update_badge_version
            .clone()
            .or_else(|| self.pending_update.as_ref().map(|(_, r, _)| r.clone()))
            .unwrap_or_default();
        button(
            "update-badge",
            tr_args("update_badge_text", &[("version", &remote)]),
            ButtonKind::UpdateBadge,
            dark,
            true,
            Some(("alert.svg", 14.0, gpui::rgb(0x1a1a1a).into())),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.show_pending_update(cx);
            }),
        )
        .into_any_element()
    }
}
