use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    Anchor, App, ClickEvent, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, SharedString, Subscription, Window, anchored,
    deferred, div, point, px,
};
use regex::Regex;

use crate::core::localization::{tr, tr_args};
use crate::core::logging;
use crate::services::hosts::HostsManager;
use crate::ui::scaling::ui_scaled;
use crate::ui::{
    ButtonKind, CodeEditor, CodeEditorEvent, SingleLineInput, button, combo_style_container,
    font_family, icon, search_ranges, text_style, theme, tint_color,
};

#[derive(Clone, Debug)]
pub enum BackupViewerEvent {
    Restore(String),
    Back,
}

pub struct BackupViewerPage {
    hosts_manager: Arc<HostsManager>,
    viewer: Entity<CodeEditor>,
    search_input: Entity<SingleLineInput>,
    backups: Vec<(PathBuf, String)>,
    selected_index: usize,
    combo_open: bool,
    current_path: Option<PathBuf>,
    current_content: String,
    info_text: Option<String>,
    diff_enabled: bool,
    diff_missing: Vec<usize>,
    diff_summary: Option<String>,
    search_visible: bool,
    search_matches: Vec<(usize, usize)>,
    search_index: i32,
    restore_confirm_visible: bool,
    delete_confirm_visible: bool,
    wrap: bool,
    copied_feedback: bool,
    export_feedback: bool,
    _subscriptions: Vec<Subscription>,
}

fn content_ok(path: &Option<PathBuf>, content: &str) -> bool {
    path.is_some() && !content.is_empty() && !content.starts_with("Error:")
}

impl BackupViewerPage {
    pub fn new(hosts_manager: Arc<HostsManager>, cx: &mut Context<Self>) -> Self {
        let viewer = cx.new(|cx| CodeEditor::new("", true, cx));
        let search_input =
            cx.new(|cx| SingleLineInput::new(tr("hosts_editor_search_placeholder"), cx));
        let search_sub = cx.observe(&search_input, |this, _input, cx| {
            this.refresh_search(cx);
            cx.notify();
        });
        let viewer_sub = cx.subscribe(&viewer, |_this, _viewer, _event: &CodeEditorEvent, cx| {
            cx.notify();
        });
        let mut page = Self {
            hosts_manager,
            viewer,
            search_input,
            backups: Vec::new(),
            selected_index: 0,
            combo_open: false,
            current_path: None,
            current_content: String::new(),
            info_text: None,
            diff_enabled: false,
            diff_missing: Vec::new(),
            diff_summary: None,
            search_visible: false,
            search_matches: Vec::new(),
            search_index: -1,
            restore_confirm_visible: false,
            delete_confirm_visible: false,
            wrap: false,
            copied_feedback: false,
            export_feedback: false,
            _subscriptions: vec![search_sub, viewer_sub],
        };
        page.populate(None, cx);
        page
    }

    pub fn editor_focus(&self, cx: &App) -> gpui::FocusHandle {
        self.viewer.read(cx).focus_handle(cx)
    }

    fn populate(&mut self, keep_path: Option<PathBuf>, cx: &mut Context<Self>) {
        let paths = self.hosts_manager.get_backups_list();
        self.backups.clear();
        for path in paths {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let date_str = fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .map(|time| {
                    let dt: chrono::DateTime<chrono::Local> = time.into();
                    dt.format("%Y-%m-%d %H:%M:%S").to_string()
                })
                .unwrap_or_else(|| name.clone());
            self.backups.push((path, format!("{date_str}  ({name})")));
        }
        if self.backups.is_empty() {
            self.selected_index = 0;
            self.current_path = None;
            self.current_content.clear();
            let none_info = tr("hosts_backup_none_info");
            self.viewer
                .update(cx, |v, cx| v.set_content(&none_info, cx));
            self.info_text = None;
            self.diff_summary = None;
            self.diff_enabled = false;
            self.viewer.update(cx, |v, cx| v.clear_diff(cx));
            cx.notify();
            return;
        }
        let mut selected = 0usize;
        if let Some(keep) = keep_path
            && let Some(idx) = self.backups.iter().position(|(p, _)| *p == keep)
        {
            selected = idx;
        }
        self.selected_index = selected.min(self.backups.len() - 1);
        self.load_selected(self.selected_index, cx);
    }

    fn load_selected(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((path, _)) = self.backups.get(index).cloned() else {
            return;
        };
        self.current_path = Some(path.clone());
        let content = match fs::read_to_string(&path) {
            Ok(c) => c.replace("\r\n", "\n").replace('\r', "\n"),
            Err(e) => {
                logging::error(format!("Failed to read backup {}: {e}", path.display()));
                format!("Error: {e}")
            }
        };
        self.current_content = content.clone();
        self.viewer.update(cx, |v, cx| v.set_content(&content, cx));
        self.update_info_label();
        if self.diff_enabled {
            self.apply_diff(cx);
        }
        if self.search_visible {
            self.refresh_search(cx);
        }
        cx.notify();
    }

    fn update_info_label(&mut self) {
        if !content_ok(&self.current_path, &self.current_content) {
            self.info_text = None;
            return;
        }
        let path = self.current_path.clone().unwrap();
        let size = fs::metadata(&path)
            .map(|m| m.len() as usize)
            .unwrap_or_else(|_| self.current_content.len());
        let size_str = if size >= 1024 {
            format!("{:.1} KB", size as f64 / 1024.0)
        } else {
            format!("{size} B")
        };
        let records = self
            .current_content
            .lines()
            .filter(|raw| {
                let s = raw.trim();
                !s.is_empty() && !s.starts_with('#')
            })
            .count();
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let action_re = Regex::new(r"hosts_backup_([A-Za-z]+?)_").unwrap();
        let action = action_re
            .captures(&file_name)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_lowercase())
            .unwrap_or_else(|| "manual".to_string());
        self.info_text = Some(tr_args(
            "hosts_backup_info",
            &[
                ("size", &size_str),
                ("records", &records.to_string()),
                ("action", &action),
            ],
        ));
    }

    fn entry_set(text: &str) -> HashSet<String> {
        let mut entries = HashSet::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let code = line.split('#').next().unwrap_or("").trim();
            if !code.is_empty() {
                entries.insert(code.to_lowercase());
            }
        }
        entries
    }

    fn apply_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_missing.clear();
        let current_entries = Self::entry_set(&self.hosts_manager.read());
        for (idx, raw) in self.current_content.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let code = line.split('#').next().unwrap_or("").trim();
            if !code.is_empty() && !current_entries.contains(&code.to_lowercase()) {
                self.diff_missing.push(idx + 1);
            }
        }
        let lines: HashSet<usize> = self.diff_missing.iter().copied().collect();
        self.viewer.update(cx, |v, cx| v.set_diff_lines(lines, cx));
        self.diff_summary = Some(if !self.diff_missing.is_empty() {
            tr_args(
                "hosts_backup_diff_missing",
                &[("count", &self.diff_missing.len().to_string())],
            )
        } else {
            tr("hosts_backup_diff_match")
        });
        cx.notify();
    }

    fn clear_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_missing.clear();
        self.diff_summary = None;
        self.viewer.update(cx, |v, cx| v.clear_diff(cx));
        cx.notify();
    }

    fn toggle_diff(&mut self, cx: &mut Context<Self>) {
        if !content_ok(&self.current_path, &self.current_content) {
            self.diff_enabled = false;
            cx.notify();
            return;
        }
        self.diff_enabled = !self.diff_enabled;
        if self.diff_enabled {
            self.apply_diff(cx);
        } else {
            self.clear_diff(cx);
        }
    }

    fn toggle_search(
        &mut self,
        visible: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let show = visible.unwrap_or(!self.search_visible);
        if show && self.diff_enabled {
            self.diff_enabled = false;
            self.clear_diff(cx);
        }
        self.search_visible = show;
        if show {
            let handle = self.search_input.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
            self.search_input
                .update(cx, |input, cx| input.select_all(cx));
            self.refresh_search(cx);
        } else {
            self.search_matches.clear();
            self.search_index = -1;
            self.viewer.update(cx, |v, cx| v.clear_search(cx));
            let handle = self.viewer.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
        cx.notify();
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        if !self.search_visible {
            return;
        }
        self.search_matches =
            search_ranges(&self.current_content, self.search_input.read(cx).text());
        self.search_index = -1;
        let matches = self.search_matches.clone();
        self.viewer
            .update(cx, |v, cx| v.set_search(matches, self.search_index, cx));
    }

    fn find_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        let pos = self.viewer.read(cx).cursor_offset();
        let mut chosen = 0usize;
        for (i, (start, _)) in self.search_matches.iter().enumerate() {
            if *start >= pos {
                chosen = i;
                break;
            }
        }
        self.search_index = chosen as i32;
        let (start, end) = self.search_matches[chosen];
        self.viewer
            .update(cx, |v, cx| v.select_range(start, end, cx));
        let matches = self.search_matches.clone();
        self.viewer
            .update(cx, |v, cx| v.set_search(matches, self.search_index, cx));
        let handle = self.viewer.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn copy_content(&mut self, cx: &mut Context<Self>) {
        if !content_ok(&self.current_path, &self.current_content) {
            return;
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            self.current_content.clone(),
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

    fn export_backup(&mut self, cx: &mut Context<Self>) {
        if !content_ok(&self.current_path, &self.current_content) {
            return;
        }
        let default_name = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "hosts_backup.txt".to_string());
        let Some(target) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .save_file()
        else {
            return;
        };
        match fs::write(&target, self.current_content.as_bytes()) {
            Ok(()) => {
                logging::info(format!("Backup exported to {}", target.display()));
                self.export_feedback = true;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                    this.update(cx, |this, cx| {
                        this.export_feedback = false;
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            Err(e) => {
                logging::error(format!("Backup export to {} failed: {e}", target.display()));
            }
        }
    }

    fn request_restore(&mut self, cx: &mut Context<Self>) {
        if !content_ok(&self.current_path, &self.current_content) {
            return;
        }
        self.restore_confirm_visible = true;
        cx.notify();
    }

    fn confirm_restore(&mut self, cx: &mut Context<Self>) {
        self.restore_confirm_visible = false;
        if !self.current_content.is_empty() {
            cx.emit(BackupViewerEvent::Restore(self.current_content.clone()));
        }
    }

    fn request_delete(&mut self, cx: &mut Context<Self>) {
        if self.current_path.is_none() {
            return;
        }
        self.delete_confirm_visible = true;
        cx.notify();
    }

    fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        self.delete_confirm_visible = false;
        let Some(path) = self.current_path.clone() else {
            return;
        };
        match fs::remove_file(&path) {
            Ok(()) => logging::info(format!("Deleted hosts backup: {}", path.display())),
            Err(e) => logging::error(format!(
                "Failed to delete hosts backup {}: {e}",
                path.display()
            )),
        }
        self.populate(None, cx);
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.wrap = !self.wrap;
        let wrap = self.wrap;
        self.viewer.update(cx, |v, cx| v.set_wrap(wrap, cx));
        cx.notify();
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
            } else if self.restore_confirm_visible {
                self.restore_confirm_visible = false;
                cx.notify();
                cx.stop_propagation();
            } else if self.delete_confirm_visible {
                self.delete_confirm_visible = false;
                cx.notify();
                cx.stop_propagation();
            } else if self.diff_enabled {
                self.diff_enabled = false;
                self.clear_diff(cx);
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
        if key == "enter"
            && self.search_visible
            && self
                .search_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        {
            self.find_next(window, cx);
            cx.stop_propagation();
        }
    }
}

impl EventEmitter<BackupViewerEvent> for BackupViewerPage {}

impl Render for BackupViewerPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = theme::current_dark();
        let p = theme::palette(dark);
        let has_file = self.current_path.is_some();
        let ok = content_ok(&self.current_path, &self.current_content);
        let viewer_focused = self.viewer.read(cx).focus_handle(cx).is_focused(window);

        let selected_label = if self.backups.is_empty() {
            tr("hosts_backup_none")
        } else {
            self.backups
                .get(self.selected_index)
                .map(|(_, label)| label.clone())
                .unwrap_or_else(|| tr("hosts_backup_none"))
        };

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

        let mut root = div()
            .id("backup-viewer-page")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(ui_scaled(12.0)))
            .px(px(ui_scaled(20.0)))
            .pt(px(ui_scaled(16.0)))
            .pb(px(ui_scaled(16.0)))
            .font_family(font_family())
            .text_color(p.text)
            .on_key_down(cx.listener(Self::on_key_down));

        // header
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ui_scaled(8.0)))
                .child(icon(
                    "clock.svg",
                    ui_scaled(24.0),
                    tint_color(dark, false, false),
                ))
                .child(text_style(
                    div().child(tr("hosts_backup_viewer_title")),
                    18.0,
                    FontWeight(600.0),
                    p.text,
                ))
                .child(div().flex_1())
                .child(text_style(div(), 11.0, FontWeight::NORMAL, p.text_muted)),
        );

        // selector row
        let combo_button = div()
            .id("backup-combo")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .min_w(px(ui_scaled(300.0)))
            .px(px(ui_scaled(12.0)))
            .py(px(ui_scaled(6.0)))
            .rounded(px(ui_scaled(8.0)))
            .border(px(ui_scaled(1.5)))
            .border_color(p.card_border)
            .bg(p.card_bg)
            .text_color(p.text)
            .text_size(px(ui_scaled(15.0)))
            .font_weight(FontWeight(500.0))
            .cursor_pointer()
            .hover(move |style| style.bg(p.field_bg))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(selected_label),
            )
            .child(text_style(
                div().child("▾"),
                13.0,
                FontWeight::NORMAL,
                p.text_muted,
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.combo_open = !this.backups.is_empty() && !this.combo_open;
                cx.notify();
            }));

        let mut combo_wrapper = div().flex_1().relative().child(combo_button);
        if self.combo_open {
            let mut list = div()
                .id("backup-options")
                .occlude()
                .overflow_y_scroll()
                .max_h(px(ui_scaled(320.0)))
                .flex()
                .flex_col()
                .w(px((f32::from(window.viewport_size().width)
                    - ui_scaled(200.0))
                .max(ui_scaled(270.0))))
                .p(px(ui_scaled(4.0)))
                .rounded(px(ui_scaled(8.0)))
                .border(px(ui_scaled(1.5)))
                .border_color(p.card_border)
                .bg(p.card_bg)
                .text_color(p.text)
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.0), px(4.0), gpui::hsla(0.0, 0.0, 0.0, 0.25))
                        .blur_radius(px(10.0)),
                ])
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.combo_open = false;
                    cx.notify();
                }));
            let labels: Vec<(usize, String)> = self
                .backups
                .iter()
                .enumerate()
                .map(|(i, (_, l))| (i, l.clone()))
                .collect();
            for (i, label) in labels {
                let selected = i == self.selected_index;
                let row = div()
                    .id(SharedString::from(format!("backup-option-{i}")))
                    .flex_shrink_0()
                    .truncate()
                    .px(px(ui_scaled(10.0)))
                    .py(px(ui_scaled(6.0)))
                    .rounded(px(ui_scaled(6.0)))
                    .text_size(px(ui_scaled(14.0)))
                    .cursor_pointer()
                    .when(selected, |el| el.bg(p.combo_sel).text_color(gpui::white()))
                    .when(!selected, |el| {
                        el.hover(move |style| style.bg(p.field_hover()))
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.combo_open = false;
                        this.selected_index = i;
                        this.load_selected(i, cx);
                    }));
                list = list.child(row);
            }
            combo_wrapper = combo_wrapper.child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .offset(point(px(0.0), px(ui_scaled(4.0))))
                        .snap_to_window_with_margin(px(4.0))
                        .child(list),
                )
                .priority(20),
            );
        }

        let refresh_button = button(
            "backup-refresh",
            tr("hosts_backup_refresh"),
            ButtonKind::Theme,
            dark,
            true,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                let keep = this.current_path.clone();
                this.populate(keep, cx);
            }),
        );
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ui_scaled(8.0)))
                .w_full()
                .child(text_style(
                    div().child(tr("hosts_backup_select")),
                    13.0,
                    FontWeight::NORMAL,
                    p.text,
                ))
                .child(combo_wrapper)
                .child(refresh_button),
        );

        if let Some(info) = &self.info_text {
            root = root.child(text_style(
                div().w_full().child(info.clone()),
                11.0,
                FontWeight::NORMAL,
                p.text_muted,
            ));
        }

        // diff row
        let diff_button = button(
            "backup-diff",
            tr("hosts_backup_diff"),
            if self.diff_enabled {
                ButtonKind::Primary
            } else {
                ButtonKind::Theme
            },
            dark,
            has_file && ok,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.toggle_diff(cx)),
        );
        let mut diff_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ui_scaled(8.0)))
            .w_full()
            .child(diff_button);
        if self.diff_enabled
            && let Some(summary) = &self.diff_summary
        {
            diff_row = diff_row.child(text_style(
                div().child(summary.clone()),
                11.0,
                FontWeight::NORMAL,
                p.text_muted,
            ));
        }
        diff_row = diff_row.child(div().flex_1());
        root = root.child(diff_row);

        // viewer
        let editor_box = div()
            .flex_1()
            .min_h(px(ui_scaled(200.0)))
            .w_full()
            .rounded(px(ui_scaled(10.0)))
            .border(px(ui_scaled(1.5)))
            .border_color(if viewer_focused {
                p.accent_start
            } else {
                p.card_border
            })
            .bg(p.editor_bg)
            .overflow_hidden()
            .child(self.viewer.clone());
        root = root.child(editor_box);

        if self.search_visible {
            let close_btn = button(
                "backup-search-close",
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

        if self.restore_confirm_visible {
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(ui_scaled(8.0)))
                    .w_full()
                    .child(text_style(
                        div().flex_1().child(tr("hosts_backup_restore_confirm")),
                        13.0,
                        FontWeight::NORMAL,
                        p.text,
                    ))
                    .child(button(
                        "restore-confirm",
                        tr("hosts_backup_restore").trim().to_string(),
                        ButtonKind::Primary,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.confirm_restore(cx)),
                    ))
                    .child(button(
                        "restore-cancel",
                        tr("cancel"),
                        ButtonKind::Theme,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.restore_confirm_visible = false;
                            cx.notify();
                        }),
                    )),
            );
        }

        if self.delete_confirm_visible {
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(ui_scaled(8.0)))
                    .w_full()
                    .child(text_style(
                        div().flex_1().child(tr("hosts_backup_delete_confirm")),
                        13.0,
                        FontWeight::NORMAL,
                        p.text,
                    ))
                    .child(button(
                        "delete-confirm",
                        tr("hosts_backup_delete").trim().to_string(),
                        ButtonKind::Danger,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.confirm_delete(cx)),
                    ))
                    .child(button(
                        "delete-cancel",
                        tr("cancel"),
                        ButtonKind::Theme,
                        dark,
                        true,
                        None,
                        cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.delete_confirm_visible = false;
                            cx.notify();
                        }),
                    )),
            );
        }

        // tools row
        let back_button = button(
            "backup-back",
            tr("back_to_menu"),
            ButtonKind::Theme,
            dark,
            true,
            None,
            cx.listener(|_this, _: &ClickEvent, _window, cx| {
                cx.emit(BackupViewerEvent::Back);
            }),
        );
        let wrap_button = button(
            "backup-wrap",
            tr("hosts_editor_wrap_lines"),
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
            tr("hosts_backup_copy")
        };
        let copy_button = button(
            "backup-copy",
            copy_label,
            ButtonKind::Theme,
            dark,
            ok,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.copy_content(cx)),
        );
        let export_label = if self.export_feedback {
            tr("ok")
        } else {
            tr("hosts_backup_export")
        };
        let export_button = button(
            "backup-export",
            export_label,
            ButtonKind::Theme,
            dark,
            ok,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.export_backup(cx)),
        );
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ui_scaled(8.0)))
                .w_full()
                .child(back_button)
                .child(wrap_button)
                .child(div().flex_1())
                .child(copy_button)
                .child(export_button),
        );

        // actions
        let restore_button = button(
            "backup-restore",
            tr("hosts_backup_restore"),
            ButtonKind::Primary,
            dark,
            has_file && ok,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.request_restore(cx)),
        );
        let delete_button = button(
            "backup-delete",
            tr("hosts_backup_delete"),
            ButtonKind::Danger,
            dark,
            has_file,
            None,
            cx.listener(|this, _: &ClickEvent, _window, cx| this.request_delete(cx)),
        );
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ui_scaled(12.0)))
                .w_full()
                .child(div().flex_1())
                .child(restore_button)
                .child(delete_button),
        );

        root
    }
}

trait PaletteHoverExt {
    fn field_hover(&self) -> gpui::Hsla;
}

impl PaletteHoverExt for theme::Palette {
    fn field_hover(&self) -> gpui::Hsla {
        self.field_bg
    }
}
