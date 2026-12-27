use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Subscription, Window, div, px,
};

use crate::core::constants::hosts_path;
use crate::core::localization::{tr, tr_args};
use crate::services::hosts::HostsManager;
use crate::ui::scaling::ui_scaled;
use crate::ui::{
    ButtonKind, CodeEditor, CodeEditorEvent, SingleLineInput, button, combo_style_container,
    font_family, icon, search_ranges, text_style, theme, tint_color,
};

#[derive(Clone, Debug)]
pub enum HostsEditorEvent {
    Save(String),
    Back,
}

const MAX_SHOWN_ISSUES: usize = 3;

pub struct HostsEditorPage {
    editor: Entity<CodeEditor>,
    original_content: String,
    search_input: Entity<SingleLineInput>,
    search_visible: bool,
    search_matches: Vec<(usize, usize)>,
    search_index: i32,
    confirm_exit_visible: bool,
    validation_visible: bool,
    last_issues: Vec<(usize, String)>,
    wrap: bool,
    copied_feedback: bool,
    _subscriptions: Vec<Subscription>,
}

impl HostsEditorPage {
    pub fn new(hosts_manager: Arc<HostsManager>, cx: &mut Context<Self>) -> Self {
        let original_content = hosts_manager.read();
        let editor = cx.new(|cx| CodeEditor::new(&original_content, false, cx));
        let search_input =
            cx.new(|cx| SingleLineInput::new(tr("hosts_editor_search_placeholder"), cx));
        let editor_sub =
            cx.subscribe(
                &editor,
                |this, _editor, event: &CodeEditorEvent, cx| match event {
                    CodeEditorEvent::Changed => {
                        this.on_text_changed(cx);
                        cx.notify();
                    }
                },
            );
        let search_sub = cx.observe(&search_input, |this, _input, cx| {
            this.refresh_search(cx);
            cx.notify();
        });
        Self {
            editor,
            original_content,
            search_input,
            search_visible: false,
            search_matches: Vec::new(),
            search_index: -1,
            confirm_exit_visible: false,
            validation_visible: false,
            last_issues: Vec::new(),
            wrap: false,
            copied_feedback: false,
            _subscriptions: vec![editor_sub, search_sub],
        }
    }

    pub fn editor_focus(&self, cx: &App) -> gpui::FocusHandle {
        self.editor.read(cx).focus_handle(cx)
    }

    fn current_text<'a>(&self, cx: &'a App) -> &'a str {
        self.editor.read(cx).content()
    }

    fn has_unsaved_changes(&self, cx: &App) -> bool {
        self.current_text(cx) != self.original_content
    }

    fn on_text_changed(&mut self, cx: &mut Context<Self>) {
        if self.search_visible {
            self.refresh_search(cx);
        }
        if self.validation_visible && !self.last_issues.is_empty() {
            let issues = self.collect_issues(cx);
            if issues.is_empty() {
                self.validation_visible = false;
            } else {
                self.last_issues = issues;
            }
        }
    }

    fn toggle_search(
        &mut self,
        visible: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let show = visible.unwrap_or(!self.search_visible);
        self.search_visible = show;
        if show {
            let handle = self.search_input.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
            self.search_input
                .update(cx, |input, cx| input.select_all(cx));
            self.refresh_search(cx);
        } else {
            self.clear_search_highlights(cx);
            let handle = self.editor.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
        cx.notify();
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        if !self.search_visible {
            return;
        }
        self.search_matches = search_ranges(
            self.editor.read(cx).content(),
            self.search_input.read(cx).text(),
        );
        self.search_index = -1;
        let matches = self.search_matches.clone();
        self.editor
            .update(cx, |ed, cx| ed.set_search(matches, self.search_index, cx));
    }

    fn find_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        let pos = self.editor.read(cx).cursor_offset();
        let mut chosen = 0usize;
        for (i, (start, _)) in self.search_matches.iter().enumerate() {
            if *start >= pos {
                chosen = i;
                break;
            }
        }
        self.search_index = chosen as i32;
        let (start, end) = self.search_matches[chosen];
        self.editor
            .update(cx, |ed, cx| ed.select_range(start, end, cx));
        let matches = self.search_matches.clone();
        self.editor
            .update(cx, |ed, cx| ed.set_search(matches, self.search_index, cx));
        let handle = self.editor.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn clear_search_highlights(&mut self, cx: &mut Context<Self>) {
        self.search_matches.clear();
        self.search_index = -1;
        self.editor.update(cx, |ed, cx| ed.clear_search(cx));
    }

    fn collect_issues(&self, cx: &App) -> Vec<(usize, String)> {
        let mut issues = Vec::new();
        let mut seen_domains: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        let text = self.current_text(cx);
        for (idx, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let n = idx + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let code = line.split('#').next().unwrap_or("").trim();
            let tokens: Vec<&str> = code.split_whitespace().collect();
            if tokens.is_empty() {
                continue;
            }
            let ip = tokens[0];
            if ip.parse::<std::net::IpAddr>().is_err() {
                let looks_like_ip =
                    ip.contains(':') || ip.bytes().all(|c| c.is_ascii_digit() || c == b'.');
                issues.push((
                    n,
                    tr(if looks_like_ip {
                        "hosts_editor_issue_bad_ip"
                    } else {
                        "hosts_editor_issue_no_ip"
                    }),
                ));
            }
            if tokens.len() < 2 {
                issues.push((n, tr("hosts_editor_issue_no_domain")));
            } else {
                let domain = tokens[1].to_lowercase();
                if let Some(_first_line) = seen_domains.get(&domain) {
                    issues.push((
                        n,
                        format!("{} ({domain})", tr("hosts_editor_issue_duplicate")),
                    ));
                } else {
                    seen_domains.insert(domain, n);
                }
            }
        }
        issues
    }

    fn request_save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_unsaved_changes(cx) {
            return;
        }
        let issues = self.collect_issues(cx);
        if !issues.is_empty() {
            self.last_issues = issues;
            self.validation_visible = true;
            cx.notify();
            return;
        }
        self.do_save(cx);
    }

    fn do_save(&mut self, cx: &mut Context<Self>) {
        self.validation_visible = false;
        self.confirm_exit_visible = false;
        let content = self.current_text(cx).to_owned();
        cx.emit(HostsEditorEvent::Save(content));
    }

    fn request_return(&mut self, cx: &mut Context<Self>) {
        if self.has_unsaved_changes(cx) {
            self.confirm_exit_visible = true;
            cx.notify();
            return;
        }
        self.leave(cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.confirm_exit_visible = false;
        cx.emit(HostsEditorEvent::Back);
    }

    fn reset_to_original(&mut self, cx: &mut Context<Self>) {
        let original = self.original_content.clone();
        self.editor
            .update(cx, |ed, cx| ed.set_content(&original, cx));
        self.validation_visible = false;
        self.confirm_exit_visible = false;
        self.last_issues.clear();
        cx.notify();
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.wrap = !self.wrap;
        let wrap = self.wrap;
        self.editor.update(cx, |ed, cx| ed.set_wrap(wrap, cx));
        cx.notify();
    }

    fn copy_path(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            hosts_path().to_string_lossy().to_string(),
        ));
        self.copied_feedback = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                this.copied_feedback = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let m = ks.modifiers;
        let primary = m.control || m.platform;
        if key == "escape" {
            if self.search_visible {
                self.toggle_search(Some(false), window, cx);
                cx.stop_propagation();
            } else if self.confirm_exit_visible {
                self.confirm_exit_visible = false;
                cx.notify();
                cx.stop_propagation();
            } else if self.validation_visible {
                self.validation_visible = false;
                cx.notify();
                cx.stop_propagation();
            } else if self.has_unsaved_changes(cx) {
                self.request_return(cx);
                cx.stop_propagation();
            }
            return;
        }
        if key == "f" && primary {
            self.toggle_search(Some(true), window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "f3" {
            self.find_next(window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "s" && primary {
            self.request_save(window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "enter" && self.search_visible {
            let search_focused = self
                .search_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window);
            if search_focused {
                self.find_next(window, cx);
                cx.stop_propagation();
            }
        }
    }
}

impl EventEmitter<HostsEditorEvent> for HostsEditorPage {}

impl Render for HostsEditorPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = theme::current_dark();
        let p = theme::palette(dark);
        let modified = self.has_unsaved_changes(cx);
        let lines = self.editor.read(cx).line_count();
        let chars = self.editor.read(cx).char_count();
        let can_undo = self.editor.read(cx).can_undo();
        let can_redo = self.editor.read(cx).can_redo();
        let editor_focused = self.editor.read(cx).focus_handle(cx).is_focused(window);
        let state_key = if modified {
            "hosts_editor_modified"
        } else {
            "hosts_editor_unmodified"
        };
        let stats = tr_args(
            "hosts_editor_stats",
            &[
                ("lines", &lines.to_string()),
                ("chars", &chars.to_string()),
                ("state", &tr(state_key)),
            ],
        );
        let path_text = hosts_path().to_string_lossy().to_string();

        let query = self.search_input.read(cx).text().to_string();
        let search_count_text = if query.is_empty() {
            String::new()
        } else if self.search_matches.is_empty() {
            "0".to_string()
        } else if self.search_index >= 0 {
            format!("{}/{}", self.search_index + 1, self.search_matches.len())
        } else {
            self.search_matches.len().to_string()
        };

        let validation_text = if self.validation_visible {
            let mut lines_out = vec![tr("hosts_editor_validation_title")];
            for (n, msg) in self.last_issues.iter().take(MAX_SHOWN_ISSUES) {
                lines_out.push(tr_args(
                    "hosts_editor_issue_line",
                    &[("n", &n.to_string()), ("issue", msg)],
                ));
            }
            let hidden = self.last_issues.len().saturating_sub(MAX_SHOWN_ISSUES);
            if hidden > 0 {
                lines_out.push(format!("… +{hidden}"));
            }
            lines_out.join("\n")
        } else {
            String::new()
        };

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ui_scaled(8.0)))
            .child(icon(
                "book-open.svg",
                ui_scaled(24.0),
                tint_color(dark, false, false),
            ))
            .child(text_style(
                div().child(tr("hosts_editor_title")),
                18.0,
                FontWeight(600.0),
                p.text,
            ))
            .child(div().flex_1())
            .child(text_style(
                div().child(path_text),
                11.0,
                FontWeight::NORMAL,
                p.text_muted,
            ));

        let mut root = div()
            .id("hosts-editor-page")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(ui_scaled(12.0)))
            .px(px(ui_scaled(20.0)))
            .pt(px(ui_scaled(16.0)))
            .pb(px(ui_scaled(16.0)))
            .font_family(font_family())
            .text_color(p.text)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(header);

        // editor area
        let editor_box = div()
            .flex_1()
            .min_h(px(ui_scaled(200.0)))
            .w_full()
            .rounded(px(ui_scaled(10.0)))
            .border(px(ui_scaled(1.5)))
            .border_color(if editor_focused {
                p.accent_start
            } else {
                p.card_border
            })
            .bg(p.editor_bg)
            .overflow_hidden()
            .child(self.editor.clone());
        root = root.child(editor_box);

        // status
        root = root.child(div().w_full().flex().justify_end().child(text_style(
            div().child(stats),
            11.0,
            FontWeight::NORMAL,
            p.text_muted,
        )));

        if self.search_visible {
            let close_btn = button(
                "search-close",
                "✕",
                ButtonKind::Small,
                dark,
                true,
                None,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.toggle_search(Some(false), window, cx);
                }),
            )
            .min_w(px(ui_scaled(36.0)));
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(ui_scaled(8.0)))
                    .w_full()
                    .child(
                        combo_style_container(div().flex_1(), dark, 0.0)
                            .child(self.search_input.clone()),
                    )
                    .child(text_style(
                        div().child(search_count_text),
                        11.0,
                        FontWeight::NORMAL,
                        p.text_muted,
                    ))
                    .child(close_btn),
            );
        }

        if self.confirm_exit_visible {
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(ui_scaled(8.0)))
                    .w_full()
                    .child(text_style(
                        div().flex_1().child(tr("hosts_editor_unsaved_warning")),
                        13.0,
                        FontWeight::NORMAL,
                        p.text,
                    ))
                    .child(button(
                        "confirm-exit-yes",
                        tr("hosts_editor_exit_without_save"),
                        ButtonKind::Danger,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.leave(cx)),
                    ))
                    .child(button(
                        "confirm-exit-cancel",
                        tr("cancel"),
                        ButtonKind::Theme,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.confirm_exit_visible = false;
                            cx.notify();
                        }),
                    )),
            );
        }

        if self.validation_visible {
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(ui_scaled(8.0)))
                    .w_full()
                    .child(text_style(
                        div().flex_1().child(validation_text),
                        13.0,
                        FontWeight::NORMAL,
                        p.text,
                    ))
                    .child(button(
                        "validation-save-anyway",
                        tr("hosts_editor_save_anyway"),
                        ButtonKind::Primary,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.do_save(cx)),
                    ))
                    .child(button(
                        "validation-back",
                        tr("hosts_editor_back_to_edit"),
                        ButtonKind::Theme,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.validation_visible = false;
                            cx.notify();
                        }),
                    )),
            );
        }

        // tool row
        let back_button = button(
            "editor-back",
            tr("back_to_menu"),
            ButtonKind::Theme,
            dark,
            true,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.request_return(cx)),
        );
        let undo_button = button(
            "editor-undo",
            "↶",
            ButtonKind::Theme,
            dark,
            can_undo,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.editor.update(cx, |ed, cx| ed.undo(cx));
            }),
        );
        let redo_button = button(
            "editor-redo",
            "↷",
            ButtonKind::Theme,
            dark,
            can_redo,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.editor.update(cx, |ed, cx| ed.redo(cx));
            }),
        );
        let wrap_label = tr("hosts_editor_wrap_lines");
        let wrap_button = button(
            "editor-wrap",
            wrap_label,
            if self.wrap {
                ButtonKind::Primary
            } else {
                ButtonKind::Theme
            },
            dark,
            true,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.toggle_wrap(cx)),
        );
        let copy_label = if self.copied_feedback {
            tr("copied")
        } else {
            tr("hosts_editor_copy_path")
        };
        let copy_button = button(
            "editor-copy-path",
            copy_label,
            ButtonKind::Theme,
            dark,
            true,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.copy_path(cx)),
        );
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ui_scaled(8.0)))
                .w_full()
                .child(back_button)
                .child(undo_button)
                .child(redo_button)
                .child(wrap_button)
                .child(div().flex_1())
                .child(copy_button),
        );

        // action buttons
        let reset_button = button(
            "editor-reset",
            tr("hosts_editor_reset"),
            ButtonKind::Danger,
            dark,
            modified,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.reset_to_original(cx)),
        );
        let save_button = button(
            "editor-save",
            format!("  {}  ", tr("hosts_editor_save")),
            ButtonKind::Primary,
            dark,
            modified,
            None,
            cx.listener(|this, _: &ClickEvent, window, cx| this.request_save(window, cx)),
        );
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ui_scaled(12.0)))
                .w_full()
                .child(div().flex_1())
                .child(reset_button)
                .child(save_button),
        );
        root
    }
}
