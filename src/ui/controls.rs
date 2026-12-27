use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Div, ElementId, FontWeight, Hsla, SharedString, Stateful, Window, div, px,
    rgb, rgba, svg,
};

use super::assets::icon_path;
use super::scaling::{get_ui_scale, ui_scaled};
use super::theme;

pub fn font_family() -> SharedString {
    if cfg!(windows) {
        SharedString::from("Segoe UI")
    } else if cfg!(target_os = "macos") {
        SharedString::from(".AppleSystemUIFont")
    } else {
        SharedString::from("DejaVu Sans")
    }
}

pub fn mono_family() -> SharedString {
    if cfg!(windows) {
        SharedString::from("Consolas")
    } else if cfg!(target_os = "macos") {
        SharedString::from("Menlo")
    } else {
        SharedString::from("DejaVu Sans Mono")
    }
}

pub fn white() -> Hsla {
    rgb(0xffffff).into()
}

pub fn tint_color(dark_theme: bool, force_dark: bool, force_white: bool) -> Hsla {
    if force_white {
        rgb(0xffffff).into()
    } else if force_dark || !dark_theme {
        rgb(0x1a1a1a).into()
    } else {
        rgb(0xffffff).into()
    }
}

pub fn icon(name: &'static str, size: f32, color: Hsla) -> gpui::Svg {
    svg()
        .path(icon_path(name))
        .size(px(size))
        .text_color(color)
        .flex_shrink_0()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Danger,
    Theme,
    Tool,
    Icon,
    Footer,
    Small,
    UpdateBadge,
    TitleButton,
    TitleClose,
}

fn apply_text_style(el: Stateful<Div>, kind: ButtonKind, dark: bool) -> Stateful<Div> {
    let p = theme::palette(dark);
    let s = get_ui_scale() as f32;
    match kind {
        ButtonKind::Primary | ButtonKind::Danger => el
            .px(px(22.0 * s))
            .py(px(12.0 * s))
            .rounded(px(8.0 * s))
            .text_size(px(16.0 * s))
            .font_weight(FontWeight(600.0))
            .text_color(white()),
        ButtonKind::Theme => el
            .px(px(16.0 * s))
            .py(px(10.0 * s))
            .rounded(px(8.0 * s))
            .border(px(1.5 * s))
            .border_color(p.btn_border)
            .bg(p.btn_bg)
            .text_color(p.btn_text)
            .text_size(px(15.0 * s))
            .font_weight(FontWeight(500.0))
            .hover(move |style| style.bg(p.btn_hover))
            .active(move |style| style.bg(p.btn_pressed)),
        ButtonKind::Tool => el
            .gap(px(2.0 * s))
            .px(px(12.0 * s))
            .py(px(6.0 * s))
            .rounded(px(8.0 * s))
            .border(px(1.5 * s))
            .border_color(p.btn_border)
            .bg(p.btn_bg)
            .text_color(p.btn_text)
            .text_size(px(ui_scaled(15.0)))
            .font_weight(FontWeight::NORMAL)
            .hover(move |style| style.bg(p.btn_hover))
            .active(move |style| style.bg(p.btn_pressed)),
        ButtonKind::Icon => el
            .p(px(4.0 * s))
            .rounded(px(6.0 * s))
            .bg(rgba(0x00000000))
            .hover(|style| style.bg(rgba(0x80808026))),
        ButtonKind::Footer => el
            .size(px(ui_scaled(44.0) + 4.0))
            .justify_center()
            .items_center()
            .rounded(px(8.0 * s))
            .border(px(2.0))
            .border_color(p.btn_border)
            .bg(p.btn_bg)
            .hover(move |style| style.bg(p.btn_hover))
            .active(move |style| style.bg(p.btn_pressed)),
        ButtonKind::Small => el
            .px(px(6.0 * s))
            .py(px(4.0 * s))
            .rounded(px(8.0 * s))
            .border(px(1.5 * s))
            .border_color(p.btn_border)
            .bg(p.btn_bg)
            .text_color(p.btn_text)
            .text_size(px(13.0 * s))
            .font_weight(FontWeight(500.0))
            .hover(move |style| style.bg(p.btn_hover))
            .active(move |style| style.bg(p.btn_pressed)),
        ButtonKind::UpdateBadge => el
            .px(px(14.0 * s))
            .py(px(6.0 * s))
            .rounded(px(14.0 * s))
            .text_color(white())
            .text_size(px(13.0 * s))
            .font_weight(FontWeight(600.0))
            .bg(theme::danger_grad(false, false))
            .hover(|style| style.bg(theme::danger_grad(true, false)))
            .active(|style| style.bg(theme::danger_grad(false, true))),
        ButtonKind::TitleButton => el
            .size(px(26.0 * s))
            .justify_center()
            .items_center()
            .bg(rgba(0x00000000))
            .text_color(p.title_text)
            .text_size(px(14.0 * s))
            .font_weight(FontWeight::BOLD)
            .hover(move |style| style.text_color(p.title_hover)),
        ButtonKind::TitleClose => el
            .size(px(26.0 * s))
            .justify_center()
            .items_center()
            .bg(rgba(0x00000000))
            .text_color(p.title_text)
            .text_size(px(18.0 * s))
            .font_weight(FontWeight::BOLD)
            .hover(move |style| style.text_color(p.close_hover)),
    }
    .font_family(font_family())
}

pub fn button<F>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    dark: bool,
    enabled: bool,
    icon_spec: Option<(&'static str, f32, Hsla)>,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let label: SharedString = label.into();
    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(ui_scaled(6.0)));
    if kind == ButtonKind::Primary {
        if enabled {
            el = el
                .bg(theme::accent_grad(dark, false, false))
                .hover(move |style| style.bg(theme::accent_grad(dark, true, false)))
                .active(move |style| style.bg(theme::accent_grad(dark, false, true)));
        } else {
            el = el.bg(theme::accent_grad(dark, false, false));
        }
    } else if kind == ButtonKind::Danger {
        if enabled {
            el = el
                .bg(theme::danger_grad(false, false))
                .hover(|style| style.bg(theme::danger_grad(true, false)))
                .active(|style| style.bg(theme::danger_grad(false, true)));
        } else {
            el = el.bg(theme::danger_grad(false, false));
        }
    }
    el = apply_text_style(el, kind, dark);
    if let Some((icon_name, size, color)) = icon_spec {
        el = el.child(icon(icon_name, ui_scaled(size), color));
    }
    if !label.is_empty() && !matches!(kind, ButtonKind::Footer) {
        el = el.child(label);
    }
    if !enabled {
        el = el.opacity(0.5);
    }
    el.cursor_pointer().on_click(move |event, window, cx| {
        if enabled {
            on_click(event, window, cx);
        }
    })
}

pub fn text_style(el: Div, size: f32, weight: FontWeight, color: Hsla) -> Div {
    el.text_size(px(ui_scaled(size)))
        .font_weight(weight)
        .text_color(color)
        .font_family(font_family())
}
