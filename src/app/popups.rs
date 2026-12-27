use gpui::prelude::*;
use gpui::{
    Anchor, AnyElement, ClickEvent, Context, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, SharedString, Window, anchored, deferred, div, hsla, point, px,
};
use serde_json::Value;

use super::{AppView, PopupCloseAction, PopupKind, PopupState, SettingsAction};
use crate::core::localization::{current_language, get_supported_languages, tr};
use crate::core::settings::{get_bool, get_setting, set_setting};
use crate::services::{
    DOH_DEFAULT_PROVIDER, DOH_ENABLED_SETTING, DOH_PROVIDER_SETTING, DOH_RESOLVER_OPTIONS,
};
use crate::ui::scaling::{self, SCALE_AUTO, get_ui_scale, get_ui_scale_setting, ui_scaled};
use crate::ui::theme::{self, hex_color};
use crate::ui::{font_family, icon, tint_color};

fn popup_alpha(popup: &PopupState) -> f32 {
    if let Some(closing) = popup.closing_at {
        (1.0 - closing.elapsed().as_secs_f32() / 0.12).clamp(0.0, 1.0)
    } else {
        (popup.opened_at.elapsed().as_secs_f32() / 0.12).clamp(0.0, 1.0)
    }
}

fn scale_options() -> Vec<(String, String)> {
    let mut options = vec![(SCALE_AUTO.to_string(), tr("scale_auto"))];
    for percent in [100, 125, 150, 175, 200] {
        let value = (percent as f64 / 100.0).to_string();
        options.push((value, format!("{percent}%")));
    }
    options
}

fn scale_options_for_screen(dns: bool) -> Vec<(String, String)> {
    let options = scale_options();
    let available = scaling::available_screen_height();
    if available <= 0.0 {
        return options;
    }
    let base_window_h = scaling::home_height(dns);
    let margin = ui_scaled(12.0) as f64;
    let fitting: Vec<(String, String)> = options
        .iter()
        .filter(|(value, _)| {
            value == SCALE_AUTO
                || base_window_h * value.parse::<f64>().unwrap_or(1.0) <= available - margin
        })
        .cloned()
        .collect();
    if fitting.is_empty() {
        options.into_iter().take(1).collect()
    } else {
        fitting
    }
}

fn doh_options() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for value in DOH_RESOLVER_OPTIONS {
        let label = match value {
            "auto" => tr("doh_auto"),
            "cloudflare" => "Cloudflare".to_string(),
            "google" => "Google".to_string(),
            "xbox-dns" => tr("provider_xbox_dns"),
            "geohide-dns" => tr("provider_geohide_dns"),
            _ => value.to_string(),
        };
        out.push((value.to_string(), label));
    }
    out
}

#[derive(Clone, Copy)]
struct PopupMetrics {
    width: f32,
    height: f32,
    margin: f32,
    pad: f32,
    item_h: f32,
    gap: f32,
    radius: f32,
}

fn render_flag(code: &str, w: f32, h: f32, s: f32) -> gpui::Div {
    let base = div()
        .relative()
        .w(px(w))
        .h(px(h))
        .rounded(px(3.0 * s))
        .overflow_hidden()
        .border(px(0.8 * s))
        .border_color(ha(0, 0, 0, 40));
    let full = |c: u32| -> Hsla { gpui::rgb(c).into() };
    match code {
        "ru" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h / 3.0)).bg(full(0xffffff)),
            div().w_full().h(px(h / 3.0)).bg(full(0x0039a6)),
            div().w_full().h(px(h / 3.0)).bg(full(0xd52b1e)),
        ]),
        "en" => {
            let bar_w = (w * 0.2).max(2.0 * s);
            let bar_h = (h * 0.22).max(2.0 * s);
            base.bg(full(0x012169))
                .child(
                    div()
                        .absolute()
                        .left(px(w / 2.0 - bar_w * 0.75))
                        .top(px(0.0))
                        .w(px(bar_w * 1.5))
                        .h(px(h))
                        .bg(full(0xffffff)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(h / 2.0 - bar_h * 0.75))
                        .w(px(w))
                        .h(px(bar_h * 1.5))
                        .bg(full(0xffffff)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(w / 2.0 - bar_w * 0.5))
                        .top(px(0.0))
                        .w(px(bar_w))
                        .h(px(h))
                        .bg(full(0xc8102e)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(h / 2.0 - bar_h * 0.5))
                        .w(px(w))
                        .h(px(bar_h))
                        .bg(full(0xc8102e)),
                )
        }
        "de" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h / 3.0)).bg(full(0x000000)),
            div().w_full().h(px(h / 3.0)).bg(full(0xdd0000)),
            div().w_full().h(px(h / 3.0)).bg(full(0xffcc00)),
        ]),
        "uk" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h / 2.0)).bg(full(0x0057b7)),
            div().w_full().h(px(h / 2.0)).bg(full(0xffd700)),
        ]),
        "be" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h * 2.0 / 3.0)).bg(full(0xd52b1e)),
            div().w_full().h(px(h / 3.0)).bg(full(0x009639)),
        ]),
        "kk" => {
            let d = h * 0.5;
            base.bg(full(0x00afca))
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .w(px((w * 0.45).max(2.0)))
                        .h(px(h))
                        .bg(full(0xfec50c)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(w / 2.0 - d / 2.0))
                        .top(px(h / 2.0 - d / 2.0))
                        .size(px(d))
                        .rounded_full()
                        .bg(full(0xfec50c)),
                )
        }
        "fr" => base.flex().flex_row().children(vec![
            div().h_full().w(px(w / 3.0)).bg(full(0x002395)),
            div().h_full().w(px(w / 3.0)).bg(full(0xffffff)),
            div().h_full().w(px(w / 3.0)).bg(full(0xed2939)),
        ]),
        "pl" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h / 2.0)).bg(full(0xffffff)),
            div().w_full().h(px(h / 2.0)).bg(full(0xdc143c)),
        ]),
        "es" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h * 0.25)).bg(full(0xc60b1e)),
            div().w_full().h(px(h * 0.5)).bg(full(0xffc400)),
            div().w_full().h(px(h * 0.25)).bg(full(0xc60b1e)),
        ]),
        "pt" => {
            let gw = w * 0.4;
            let d = h * 0.5;
            base.flex().flex_row().children(vec![
                div().h_full().w(px(gw)).bg(full(0x046a38)).child(
                    div()
                        .absolute()
                        .left(px(gw - d / 2.0))
                        .top(px(h / 2.0 - d / 2.0))
                        .size(px(d))
                        .rounded_full()
                        .bg(full(0xffe900)),
                ),
                div().h_full().w(px(w - gw)).bg(full(0xda291c)),
            ])
        }
        "it" => base.flex().flex_row().children(vec![
            div().h_full().w(px(w / 3.0)).bg(full(0x009246)),
            div().h_full().w(px(w / 3.0)).bg(full(0xffffff)),
            div().h_full().w(px(w / 3.0)).bg(full(0xce2b37)),
        ]),
        "tr" => {
            let d = h * 0.66;
            let cx = w * 0.45;
            let cy = h * 0.5;
            base.bg(full(0xe30a17))
                .child(
                    div()
                        .absolute()
                        .left(px(cx - d / 2.0))
                        .top(px(cy - d / 2.0))
                        .size(px(d))
                        .rounded_full()
                        .bg(full(0xffffff)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(cx - d / 2.0 + d * 0.26))
                        .top(px(cy - d / 2.0 + d * 0.08))
                        .size(px(d * 0.86))
                        .rounded_full()
                        .bg(full(0xe30a17)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(cx + d * 0.45))
                        .top(px(cy - d * 0.1))
                        .size(px(d * 0.22))
                        .rounded_full()
                        .bg(full(0xffffff)),
                )
        }
        "zh" => {
            let d = h * 0.66;
            base.bg(full(0xde2910)).child(
                div()
                    .absolute()
                    .left(px(w * 0.25))
                    .top(px(h / 2.0 - d / 2.0))
                    .size(px(d))
                    .rounded_full()
                    .bg(full(0xffde00)),
            )
        }
        "ja" => {
            let d = h * 0.66;
            base.bg(full(0xffffff)).child(
                div()
                    .absolute()
                    .left(px(w / 2.0 - d / 2.0))
                    .top(px(h / 2.0 - d / 2.0))
                    .size(px(d))
                    .rounded_full()
                    .bg(full(0xbc002d)),
            )
        }
        "ko" => {
            let d = h * 0.66;
            base.bg(full(0xffffff)).child(
                div()
                    .absolute()
                    .left(px(w / 2.0 - d / 2.0))
                    .top(px(h / 2.0 - d / 2.0))
                    .size(px(d))
                    .rounded_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(div().w_full().h(px(d / 2.0)).bg(full(0xcd2e3a)))
                    .child(div().w_full().h(px(d / 2.0)).bg(full(0x0047a0))),
            )
        }
        "cs" => {
            let hh = h / 2.0;
            let tw = w / 2.0;
            base.child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .w(px(w))
                    .h(px(hh))
                    .bg(full(0xffffff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(hh))
                    .w(px(w))
                    .h(px(h - hh))
                    .bg(full(0xd7141a)),
            )
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let x = f32::from(bounds.left());
                        let y = f32::from(bounds.top());
                        let mut builder = gpui::PathBuilder::fill();
                        builder.add_polygon(
                            &[
                                point(px(x), px(y)),
                                point(px(x + tw), px(y + hh)),
                                point(px(x), px(y + h)),
                            ],
                            true,
                        );
                        if let Ok(path) = builder.build() {
                            window.paint_path(path, hex_color("#11457e"));
                        }
                    },
                )
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(w))
                .h(px(h)),
            )
        }
        "nl" => base.flex().flex_col().children(vec![
            div().w_full().h(px(h / 3.0)).bg(full(0xae1c28)),
            div().w_full().h(px(h / 3.0)).bg(full(0xffffff)),
            div().w_full().h(px(h / 3.0)).bg(full(0x21468b)),
        ]),
        "sv" => {
            let bar = (h * 0.33).max(2.0 * s);
            let vx = w * 0.35;
            base.bg(full(0x006aa7))
                .child(
                    div()
                        .absolute()
                        .left(px(vx - bar / 2.0))
                        .top(px(0.0))
                        .w(px(bar))
                        .h(px(h))
                        .bg(full(0xfecc00)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(h / 2.0 - bar / 2.0))
                        .w(px(w))
                        .h(px(bar))
                        .bg(full(0xfecc00)),
                )
        }
        _ => base.bg(full(0xcccccc)),
    }
}

fn ha(_h: i32, _s: i32, _l: i32, a: u32) -> Hsla {
    gpui::rgba(a & 0xFF).into()
}

impl AppView {
    pub fn render_popup(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(popup) = &self.popup else {
            return div().into_any_element();
        };
        let kind = popup.kind;
        let alpha = popup_alpha(popup);
        let dark = self.dark_theme;
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let margin = 10.0 * s;
        let pad = 6.0 * s;
        let item_h = 32.0 * s;
        let gap = 2.0 * s;
        let radius = 12.0 * s;

        let rows = match kind {
            PopupKind::Settings => 4,
            PopupKind::Language => get_supported_languages().len(),
            PopupKind::Scale => scale_options_for_screen(self.is_dns_mechanism()).len(),
            PopupKind::Doh => 1 + doh_options().len(),
        };
        let base_width = match kind {
            PopupKind::Settings => 200.0,
            PopupKind::Language => 190.0,
            PopupKind::Scale => 170.0,
            PopupKind::Doh => 190.0,
        };
        let m = PopupMetrics {
            width: base_width * s + margin * 2.0,
            height: margin * 2.0 + pad * 2.0 + item_h * rows as f32,
            margin,
            pad,
            item_h,
            gap,
            radius,
        };

        let inner: AnyElement = match kind {
            PopupKind::Settings => self.render_settings_popup(m, dark, cx),
            PopupKind::Language => self.render_language_popup(m, dark, cx),
            PopupKind::Scale => self.render_scale_popup(m, dark, cx),
            PopupKind::Doh => self.render_doh_popup(m, dark, cx),
        };

        let shadow_alpha = if dark { 40.0 / 255.0 } else { 18.0 / 255.0 };
        let popup_box = div()
            .id("popup-content")
            .overflow_y_scroll()
            .occlude()
            .size_full()
            .rounded(px(m.radius))
            .border(px(1.2 * s))
            .border_color(p.border)
            .bg(if dark {
                hex_color("#2d333b")
            } else {
                hex_color("#ffffff")
            })
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(2.0 * s), hsla(0.0, 0.0, 0.0, shadow_alpha))
                    .blur_radius(px(10.0 * s))
                    .spread_radius(px(1.0 * s)),
            ])
            .child(inner);

        let outer = div()
            .w(px(m.width))
            .h(px(m
                .height
                .min(f32::from(_window.viewport_size().height) - 12.0)))
            .p(px(m.margin))
            .opacity(alpha)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.close_popup(PopupCloseAction::Close, cx);
            }))
            .child(popup_box);

        deferred(
            anchored()
                .anchor(Anchor::BottomLeft)
                .offset(point(px(-10.0 * s), px(-42.0 * s)))
                .snap_to_window_with_margin(px(6.0))
                .child(outer),
        )
        .priority(100)
        .into_any_element()
    }

    fn render_settings_popup(
        &mut self,
        m: PopupMetrics,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let item_h = (m.item_h - m.gap).max(1.0);
        let items: Vec<(&'static str, String, Option<&'static str>, SettingsAction)> = vec![
            (
                "theme",
                tr("theme_button").trim().to_string(),
                None,
                SettingsAction::Theme,
            ),
            (
                "language",
                tr("language_button").trim().to_string(),
                Some("language.svg"),
                SettingsAction::Language,
            ),
            (
                "scale",
                tr("scale_button").trim().to_string(),
                Some("scale.svg"),
                SettingsAction::Scale,
            ),
            (
                "doh",
                tr("doh_button").trim().to_string(),
                Some("globe.svg"),
                SettingsAction::Doh,
            ),
        ];
        let mut list = div()
            .size_full()
            .p(px(m.pad))
            .flex()
            .flex_col()
            .gap(px(m.gap));
        for (idx, (id, label, icon_name, action)) in items.into_iter().enumerate() {
            let icon_name = if id == "theme" {
                if dark { "sun.svg" } else { "moon.svg" }
            } else {
                icon_name.unwrap_or("scale.svg")
            };
            let mut row = div()
                .id(SharedString::from(format!("settings-item-{idx}")))
                .flex()
                .flex_row()
                .items_center()
                .h(px(item_h))
                .w_full()
                .rounded(px(8.0 * s))
                .pl(px(10.0 * s))
                .pr(px(10.0 * s))
                .gap(px(8.0 * s))
                .cursor_pointer()
                .hover(move |style| style.bg(p.field_bg))
                .child(icon(icon_name, 16.0 * s, tint_color(dark, false, false)))
                .child(
                    div()
                        .flex_1()
                        .font_family(font_family())
                        .text_size(px(13.0 * s))
                        .font_weight(FontWeight(500.0))
                        .text_color(p.text)
                        .child(label),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.close_popup(PopupCloseAction::Settings(action), cx);
                }));
            if matches!(
                action,
                SettingsAction::Language | SettingsAction::Scale | SettingsAction::Doh
            ) {
                row = row.child(
                    div()
                        .text_color(p.text_muted)
                        .text_size(px(18.0 * s))
                        .child("›"),
                );
            }
            list = list.child(row);
        }
        list.into_any_element()
    }

    fn render_language_popup(
        &mut self,
        m: PopupMetrics,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let current = current_language();
        let languages = get_supported_languages();
        let item_h = (m.item_h - m.gap).max(1.0);
        let flag_w = 18.0 * s;
        let flag_h = 12.0 * s;
        let mut list = div()
            .size_full()
            .p(px(m.pad))
            .flex()
            .flex_col()
            .gap(px(m.gap));
        for (idx, (code, name)) in languages.into_iter().enumerate() {
            let selected = code == current;
            let accent = if dark {
                hex_color("#246cf0")
            } else {
                hex_color("#0078d4")
            };
            let mut row = div()
                .id(SharedString::from(format!("language-item-{idx}")))
                .flex()
                .flex_row()
                .items_center()
                .h(px(item_h))
                .w_full()
                .rounded(px(8.0 * s))
                .pl(px(8.0 * s))
                .pr(px(8.0 * s))
                .gap(px(6.0 * s))
                .cursor_pointer()
                .child(render_flag(&code, flag_w, flag_h, s))
                .child(
                    div()
                        .flex_1()
                        .font_family(font_family())
                        .text_size(px(13.0 * s))
                        .font_weight(FontWeight(500.0))
                        .child(name),
                );
            if selected {
                row = row.bg(accent).text_color(gpui::white()).child(
                    div()
                        .text_size(px(15.0 * s))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .child("✓"),
                );
            } else {
                row = row
                    .text_color(p.text)
                    .hover(move |style| style.bg(p.field_bg));
            }
            let code_clone = code.clone();
            row = row.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.close_popup(PopupCloseAction::Close, cx);
                this.start_language_change(&code_clone, cx);
            }));
            list = list.child(row);
        }
        list.into_any_element()
    }

    fn render_scale_popup(
        &mut self,
        m: PopupMetrics,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let current = get_ui_scale_setting();
        let options = scale_options_for_screen(self.is_dns_mechanism());
        let item_h = (m.item_h - m.gap).max(1.0);
        let mut list = div()
            .size_full()
            .p(px(m.pad))
            .flex()
            .flex_col()
            .gap(px(m.gap));
        for (idx, (value, label)) in options.into_iter().enumerate() {
            let selected = value == current;
            let accent = if dark {
                hex_color("#246cf0")
            } else {
                hex_color("#0078d4")
            };
            let mut row = div()
                .id(SharedString::from(format!("scale-item-{idx}")))
                .flex()
                .flex_row()
                .items_center()
                .h(px(item_h))
                .w_full()
                .rounded(px(8.0 * s))
                .pl(px(12.0 * s))
                .pr(px(10.0 * s))
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .font_family(font_family())
                        .text_size(px(13.0 * s))
                        .font_weight(FontWeight(500.0))
                        .child(label),
                );
            if selected {
                row = row.bg(accent).text_color(gpui::white()).child(
                    div()
                        .text_size(px(15.0 * s))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .child("✓"),
                );
            } else {
                row = row
                    .text_color(p.text)
                    .hover(move |style| style.bg(p.field_bg));
            }
            let value_clone = value.clone();
            row = row.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.apply_scale_change(&value_clone, cx);
            }));
            list = list.child(row);
        }
        list.into_any_element()
    }

    fn render_doh_popup(
        &mut self,
        m: PopupMetrics,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(dark);
        let s = get_ui_scale() as f32;
        let enabled = get_bool(DOH_ENABLED_SETTING, true);
        let provider = match get_setting(DOH_PROVIDER_SETTING) {
            Some(Value::String(s)) => s,
            _ => DOH_DEFAULT_PROVIDER.to_string(),
        };
        let options = doh_options();
        let item_h = (m.item_h - m.gap).max(1.0);
        let mut list = div()
            .size_full()
            .p(px(m.pad))
            .flex()
            .flex_col()
            .gap(px(m.gap));

        // toggle row
        let track = if enabled {
            if dark {
                hex_color("#246cf0")
            } else {
                hex_color("#0078d4")
            }
        } else if dark {
            hex_color("#4d545e")
        } else {
            hex_color("#c9ced6")
        };
        let sw_w = 34.0 * s;
        let sw_h = 18.0 * s;
        let thumb_d = (sw_h - 4.0 * s).max(4.0);
        let thumb_left = if enabled {
            sw_w - 2.0 * s - thumb_d
        } else {
            2.0 * s
        };
        let switch = div()
            .relative()
            .w(px(sw_w))
            .h(px(sw_h))
            .rounded_full()
            .bg(track)
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px((sw_h - thumb_d) / 2.0))
                    .size(px(thumb_d))
                    .rounded_full()
                    .bg(gpui::white()),
            );
        let toggle_row = div()
            .id("doh-toggle")
            .flex()
            .flex_row()
            .items_center()
            .h(px(item_h))
            .w_full()
            .rounded(px(8.0 * s))
            .pl(px(12.0 * s))
            .pr(px(8.0 * s))
            .cursor_pointer()
            .hover(move |style| style.bg(p.field_bg))
            .child(
                div()
                    .flex_1()
                    .font_family(font_family())
                    .text_size(px(13.0 * s))
                    .font_weight(FontWeight(500.0))
                    .text_color(p.text)
                    .child(tr("doh_button")),
            )
            .child(switch)
            .on_click(cx.listener(|_this, _: &ClickEvent, _window, cx| {
                let current = get_bool(DOH_ENABLED_SETTING, true);
                set_setting(DOH_ENABLED_SETTING, Value::Bool(!current));
                cx.notify();
            }));
        list = list.child(toggle_row);

        for (idx, (value, label)) in options.into_iter().enumerate() {
            let selected = value == provider;
            let accent = if dark {
                hex_color("#246cf0")
            } else {
                hex_color("#0078d4")
            };
            let disabled = !enabled && !selected;
            let mut row = div()
                .id(SharedString::from(format!("doh-item-{idx}")))
                .flex()
                .flex_row()
                .items_center()
                .h(px(item_h))
                .w_full()
                .rounded(px(8.0 * s))
                .pl(px(12.0 * s))
                .pr(px(10.0 * s))
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .font_family(font_family())
                        .text_size(px(13.0 * s))
                        .font_weight(FontWeight(500.0))
                        .child(label),
                );
            if selected {
                row = row.bg(accent).text_color(gpui::white()).child(
                    div()
                        .text_size(px(15.0 * s))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .child("✓"),
                );
            } else if disabled {
                row = row.text_color(p.text_muted);
            } else {
                row = row
                    .text_color(p.text)
                    .hover(move |style| style.bg(p.field_bg));
            }
            let value_clone = value.clone();
            row = row.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                if !get_bool(DOH_ENABLED_SETTING, true) {
                    return;
                }
                set_setting(DOH_PROVIDER_SETTING, Value::String(value_clone.clone()));
                set_setting(DOH_ENABLED_SETTING, Value::Bool(true));
                this.close_popup(PopupCloseAction::Close, cx);
            }));
            list = list.child(row);
        }
        list.into_any_element()
    }
}
