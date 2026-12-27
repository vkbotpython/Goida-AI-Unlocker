//! Shared colors and gradients for the light and dark themes.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Background, Hsla, linear_color_stop, linear_gradient};

static CURRENT_DARK: AtomicBool = AtomicBool::new(true);

pub fn current_dark() -> bool {
    CURRENT_DARK.load(Ordering::Relaxed)
}

pub fn set_current_dark(dark: bool) {
    CURRENT_DARK.store(dark, Ordering::Relaxed);
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub border: Hsla,
    pub card_bg: Hsla,
    pub card_border: Hsla,
    pub field_bg: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_dim: Hsla,
    pub btn_bg: Hsla,
    pub btn_border: Hsla,
    pub btn_hover: Hsla,
    pub btn_pressed: Hsla,
    pub btn_text: Hsla,
    pub accent_start: Hsla,
    pub accent_end: Hsla,
    pub accent_hover_start: Hsla,
    pub accent_hover_end: Hsla,
    pub accent_pressed_start: Hsla,
    pub accent_pressed_end: Hsla,
    pub combo_sel: Hsla,
    pub editor_bg: Hsla,
    pub editor_text: Hsla,
    pub editor_sel: Hsla,
    pub title_text: Hsla,
    pub title_hover: Hsla,
    pub close_hover: Hsla,
    pub author_color: Hsla,
}

pub fn hex_color(hex: &str) -> Hsla {
    let s = hex.trim().trim_start_matches('#');
    if s.len() < 6 || !s.is_ascii() {
        return gpui::transparent_black();
    }
    let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&s[range], 16).unwrap_or(0);
    // Use raw rgb() to preserve exact sRGB values.
    gpui::rgb(((parse(0..2) as u32) << 16) | ((parse(2..4) as u32) << 8) | parse(4..6) as u32)
        .into()
}

fn dark_palette() -> Palette {
    Palette {
        bg: hex_color("#1e2228"),
        border: hex_color("#2d333b"),
        card_bg: hex_color("#2d333b"),
        card_border: hex_color("#3c434d"),
        field_bg: hex_color("#363d46"),
        text: hex_color("#f3f6fd"),
        text_muted: hex_color("#8b949e"),
        text_dim: hex_color("#bfc9db"),
        btn_bg: hex_color("#e6e8ec"),
        btn_border: hex_color("#cfd4db"),
        btn_hover: hex_color("#d1d4d8"),
        btn_pressed: hex_color("#bfc3c9"),
        btn_text: hex_color("#222222"),
        accent_start: hex_color("#2d7dff"),
        accent_end: hex_color("#2962d9"),
        accent_hover_start: hex_color("#246cf0"),
        accent_hover_end: hex_color("#235bcc"),
        accent_pressed_start: hex_color("#1e5ed2"),
        accent_pressed_end: hex_color("#1c52b0"),
        combo_sel: hex_color("#246cf0"),
        editor_bg: hex_color("#1a1e24"),
        editor_text: hex_color("#e6edf3"),
        editor_sel: hex_color("#264f78"),
        title_text: hex_color("#8b949e"),
        title_hover: hex_color("#2d7dff"),
        close_hover: hex_color("#e06c75"),
        author_color: hex_color("#888888"),
    }
}

fn light_palette() -> Palette {
    Palette {
        bg: hex_color("#ffffff"),
        border: hex_color("#e1e4e8"),
        card_bg: hex_color("#f3f4f7"),
        card_border: hex_color("#cfd4db"),
        field_bg: hex_color("#e6e8ec"),
        text: hex_color("#1a1a1a"),
        text_muted: hex_color("#666666"),
        text_dim: hex_color("#555555"),
        btn_bg: hex_color("#f3f4f7"),
        btn_border: hex_color("#cfd4db"),
        btn_hover: hex_color("#e6e8ec"),
        btn_pressed: hex_color("#d1d5db"),
        btn_text: hex_color("#1a1a1a"),
        accent_start: hex_color("#0078d4"),
        accent_end: hex_color("#0063b1"),
        accent_hover_start: hex_color("#006cbd"),
        accent_hover_end: hex_color("#005291"),
        accent_pressed_start: hex_color("#005291"),
        accent_pressed_end: hex_color("#004677"),
        combo_sel: hex_color("#0078d4"),
        editor_bg: hex_color("#fafbfc"),
        editor_text: hex_color("#1a1a1a"),
        editor_sel: hex_color("#add6ff"),
        title_text: hex_color("#666666"),
        title_hover: hex_color("#0078d4"),
        close_hover: hex_color("#e06c75"),
        author_color: hex_color("#666666"),
    }
}

pub fn palette(dark: bool) -> Palette {
    static DARK: OnceLock<Palette> = OnceLock::new();
    static LIGHT: OnceLock<Palette> = OnceLock::new();
    if dark {
        *DARK.get_or_init(dark_palette)
    } else {
        *LIGHT.get_or_init(light_palette)
    }
}

pub const DANGER_START: &str = "#e06c75";
pub const DANGER_END: &str = "#d64c58";
pub const DANGER_HOVER_START: &str = "#b94a59";
pub const DANGER_HOVER_END: &str = "#a43b47";
pub const DANGER_PRESSED_START: &str = "#a4414d";
pub const DANGER_PRESSED_END: &str = "#93383f";

pub fn grad(start: &str, end: &str) -> Background {
    linear_gradient(
        90.0,
        linear_color_stop(hex_color(start), 0.0),
        linear_color_stop(hex_color(end), 1.0),
    )
}

pub fn accent_grad(dark: bool, hovered: bool, pressed: bool) -> Background {
    let p = palette(dark);
    let (start, end) = if pressed {
        (p.accent_pressed_start, p.accent_pressed_end)
    } else if hovered {
        (p.accent_hover_start, p.accent_hover_end)
    } else {
        (p.accent_start, p.accent_end)
    };
    linear_gradient(
        90.0,
        linear_color_stop(start, 0.0),
        linear_color_stop(end, 1.0),
    )
}

pub fn danger_grad(hovered: bool, pressed: bool) -> Background {
    if pressed {
        grad(DANGER_PRESSED_START, DANGER_PRESSED_END)
    } else if hovered {
        grad(DANGER_HOVER_START, DANGER_HOVER_END)
    } else {
        grad(DANGER_START, DANGER_END)
    }
}
