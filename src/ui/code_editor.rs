use std::collections::HashSet;
use std::ops::Range;
use std::sync::OnceLock;

use gpui::{
    App, Bounds, ContentMask, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, FontStyle, FontWeight,
    GlobalElementId, InspectorElementId, InteractiveElement, IntoElement, KeyDownEvent, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollDelta,
    ScrollEvent, SharedString, Style, TextAlign, TextRun, UTF16Selection, Window, WrappedLine, div,
    fill, point, prelude::*, px, relative, rgba, size,
};
use regex::Regex;

use super::scaling::{get_ui_scale, ui_scaled};
use super::{mono_family, theme};

#[derive(Clone, Copy, Debug)]
pub enum CodeEditorEvent {
    Changed,
}

pub struct VisualRow {
    pub line_index: usize,
    pub line_start: usize,
    pub y: f32,
    pub height: f32,
    pub wrapped: WrappedLine,
}

pub struct EditorLayout {
    pub text_left: f32,
    pub text_top: f32,
    pub line_height: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub rows: Vec<VisualRow>,
    pub line_tops: Vec<f32>,
    pub content_height: f32,
}

pub struct CodeEditor {
    focus_handle: FocusHandle,
    content: String,
    cursor: usize,
    anchor: Option<usize>,
    marked: Option<Range<usize>>,
    is_selecting: bool,
    scroll_x: f32,
    scroll_y: f32,
    wrap: bool,
    read_only: bool,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    layout: Option<EditorLayout>,
    search_matches: Vec<(usize, usize)>,
    search_current: i32,
    diff_lines: HashSet<usize>,
}

#[derive(Clone)]
struct Snapshot {
    content: String,
    cursor: usize,
    anchor: Option<usize>,
}

fn ip_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\d{1,3}(?:\.\d{1,3}){3}").unwrap())
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn line_index_for_offset(content: &str, offset: usize) -> usize {
    content[..offset.min(content.len())].matches('\n').count()
}

// Match against the original text: Unicode case folding can change byte offsets.
pub fn search_ranges(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build()
    else {
        return Vec::new();
    };
    pattern
        .find_iter(text)
        .take(2000)
        .map(|m| (m.start(), m.end()))
        .collect()
}

impl CodeEditor {
    pub fn new(content: &str, read_only: bool, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: normalize_newlines(content),
            cursor: 0,
            anchor: None,
            marked: None,
            is_selecting: false,
            scroll_x: 0.0,
            scroll_y: 0.0,
            wrap: false,
            read_only,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            layout: None,
            search_matches: Vec::new(),
            search_current: -1,
            diff_lines: HashSet::new(),
        }
    }

    pub fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }

    pub fn content(&self) -> &str {
        &self.content
    }

    pub fn set_content(&mut self, content: &str, cx: &mut Context<Self>) {
        self.content = normalize_newlines(content);
        self.marked = None;
        self.cursor = 0;
        self.anchor = None;
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.layout = None;
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    pub fn set_wrap(&mut self, wrap: bool, cx: &mut Context<Self>) {
        self.wrap = wrap;
        self.scroll_x = 0.0;
        cx.notify();
    }

    pub fn set_search(
        &mut self,
        matches: Vec<(usize, usize)>,
        current: i32,
        cx: &mut Context<Self>,
    ) {
        self.search_matches = matches;
        self.search_current = current;
        cx.notify();
    }

    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search_matches.clear();
        self.search_current = -1;
        cx.notify();
    }

    pub fn set_diff_lines(&mut self, lines: HashSet<usize>, cx: &mut Context<Self>) {
        self.diff_lines = lines;
        cx.notify();
    }

    pub fn clear_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_lines.clear();
        cx.notify();
    }

    pub fn line_count(&self) -> usize {
        self.content.matches('\n').count() + 1
    }

    pub fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    pub fn cursor_offset(&self) -> usize {
        self.cursor.min(self.content.len())
    }

    pub fn selected_range(&self) -> Range<usize> {
        match self.anchor {
            Some(anchor) if anchor != self.cursor => {
                let start = anchor.min(self.cursor).min(self.content.len());
                let end = anchor.max(self.cursor).min(self.content.len());
                start..end
            }
            _ => self.cursor..self.cursor,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(snapshot) = self.undo_stack.pop() {
            self.redo_stack.push(Snapshot {
                content: self.content.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            self.content = snapshot.content;
            self.cursor = snapshot.cursor.min(self.content.len());
            self.anchor = snapshot.anchor;
            self.marked = None;
            self.ensure_cursor_visible();
            cx.emit(CodeEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(snapshot) = self.redo_stack.pop() {
            self.undo_stack.push(Snapshot {
                content: self.content.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            self.content = snapshot.content;
            self.cursor = snapshot.cursor.min(self.content.len());
            self.anchor = snapshot.anchor;
            self.marked = None;
            self.ensure_cursor_visible();
            cx.emit(CodeEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = Some(0);
        self.cursor = self.content.len();
        cx.notify();
    }

    pub fn select_range(&mut self, start: usize, end: usize, cx: &mut Context<Self>) {
        let start = start.min(self.content.len());
        let end = end.min(self.content.len());
        self.anchor = Some(start);
        self.cursor = end;
        self.ensure_cursor_visible();
        cx.notify();
    }

    pub fn copy(&self, cx: &mut App) {
        let range = self.selected_range();
        if !range.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                self.content[range].to_string(),
            ));
        }
    }

    pub fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let range = self.selected_range();
        if !range.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                self.content[range.clone()].to_string(),
            ));
            self.replace_range(range, "", window, cx);
        }
    }

    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = normalize_newlines(&text);
            let range = self.selected_range();
            self.replace_range(range, &text, window, cx);
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(Snapshot {
            content: self.content.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        // Bound memory when editing multi-megabyte Hosts files.
        let mut bytes = 0;
        let keep = self
            .undo_stack
            .iter()
            .rev()
            .take(500)
            .take_while(|entry| {
                bytes += entry.content.len();
                bytes <= 32 * 1024 * 1024
            })
            .count()
            .max(1);
        if self.undo_stack.len() > keep {
            self.undo_stack.drain(..self.undo_stack.len() - keep);
        }
    }

    fn replace_range(
        &mut self,
        range: Range<usize>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let mut start = range.start.min(self.content.len());
        let mut end = range.end.min(self.content.len());
        while start > 0 && !self.content.is_char_boundary(start) {
            start -= 1;
        }
        while end < self.content.len() && !self.content.is_char_boundary(end) {
            end += 1;
        }
        if start > end {
            return;
        }
        if self.marked.take().is_none() {
            self.push_undo();
        }
        self.content.replace_range(start..end, new_text);
        self.cursor = start + new_text.len();
        self.anchor = None;
        self.redo_stack.clear();
        self.ensure_cursor_visible();
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    fn perturb_scroll(&mut self, cx: &mut Context<Self>) {
        if let Some(layout) = &self.layout {
            let max_scroll = (layout.content_height - layout.viewport_height).max(0.0);
            self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);
        }
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        self.marked = None;
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
            self.cursor = offset;
        } else {
            self.anchor = None;
            self.cursor = offset;
        }
        self.ensure_cursor_visible();
        cx.notify();
    }

    fn ensure_cursor_visible(&mut self) {
        if let Some(layout) = &self.layout {
            let line = line_index_for_offset(&self.content, self.cursor);
            let line_h = layout.line_height;
            let mut y = layout
                .line_tops
                .get(line)
                .copied()
                .unwrap_or(line as f32 * line_h);
            let (start, _) = self.line_bounds(self.cursor);
            let column = self.content[start..self.cursor].chars().count() as f32;
            let mut x = column * ui_scaled(14.0) * 0.55;
            if let Some(row) = layout.rows.iter().find(|r| r.line_start == start)
                && let Some(pos) = row
                    .wrapped
                    .position_for_index(self.cursor - start, px(line_h))
            {
                x = f32::from(pos.x);
                y += f32::from(pos.y);
            }
            if !self.wrap {
                self.scroll_x = self
                    .scroll_x
                    .min(x)
                    .max(x + 3.0 - layout.viewport_width)
                    .max(0.0);
            }
            let view_h = layout.viewport_height;
            if y < self.scroll_y {
                self.scroll_y = y;
            } else if y + line_h > self.scroll_y + view_h {
                self.scroll_y = y + line_h - view_h;
            }
        }
    }

    fn prev_boundary(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[..offset]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[offset..]
            .chars()
            .next()
            .map(|ch| offset + ch.len_utf8())
            .unwrap_or(self.content.len())
    }

    fn line_bounds(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.content.len());
        let start = self.content[..offset]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let end = self.content[offset..]
            .find('\n')
            .map(|i| offset + i)
            .unwrap_or(self.content.len());
        (start, end)
    }

    fn move_vertical(&mut self, delta: i32, extend: bool, cx: &mut Context<Self>) {
        let cursor = self.cursor.min(self.content.len());
        let (line_start, _) = self.line_bounds(cursor);
        let column = self.content[line_start..cursor].chars().count();
        let target_start = if delta < 0 {
            if line_start == 0 {
                0
            } else {
                let prev_end = line_start - 1;
                self.content[..prev_end]
                    .rfind('\n')
                    .map(|i| i + 1)
                    .unwrap_or(0)
            }
        } else {
            match self.content[cursor..].find('\n') {
                Some(idx) => cursor + idx + 1,
                None => {
                    let end = self.content.len();
                    self.move_to(end, extend, cx);
                    return;
                }
            }
        };
        let target_end = self.content[target_start..]
            .find('\n')
            .map(|i| target_start + i)
            .unwrap_or(self.content.len());
        let target = self.content[target_start..target_end]
            .char_indices()
            .nth(column)
            .map_or(target_end, |(index, _)| target_start + index);
        self.move_to(target, extend, cx);
    }

    fn index_for_point(&self, position: Point<Pixels>) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        if layout.rows.is_empty() {
            return Some(0);
        }
        let x = f32::from(position.x) - layout.text_left + layout.scroll_x;
        let y = f32::from(position.y) - layout.text_top + layout.scroll_y;
        let mut chosen = layout.rows.last().unwrap();
        for row in &layout.rows {
            if y < row.y + row.height {
                chosen = row;
                break;
            }
        }
        let local_y = (y - chosen.y).max(0.0);
        let local_point = point(px(x), px(local_y));
        let line_len = chosen.wrapped.text.len();
        let local_index = match chosen
            .wrapped
            .closest_index_for_position(local_point, px(layout.line_height))
        {
            Ok(i) | Err(i) => i.min(line_len),
        };
        let mut global = (chosen.line_start + local_index).min(self.content.len());
        while global > 0 && !self.content.is_char_boundary(global) {
            global -= 1;
        }
        Some(global)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        if let Some(index) = self.index_for_point(event.position) {
            if event.modifiers.shift {
                if self.anchor.is_none() {
                    self.anchor = Some(self.cursor);
                }
                self.cursor = index;
            } else {
                self.cursor = index;
                self.anchor = Some(index);
            }
            self.is_selecting = true;
            cx.notify();
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting
            && event.dragging()
            && let Some(index) = self.index_for_point(event.position)
        {
            self.cursor = index;
            cx.notify();
        }
    }

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.is_selecting = false;
        if let Some(anchor) = self.anchor
            && anchor == self.cursor
        {
            self.anchor = None;
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let line_height = self
            .layout
            .as_ref()
            .map(|l| l.line_height)
            .unwrap_or(ui_scaled(20.0));
        let (dx, dy) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
            ScrollDelta::Lines(l) => (l.x * 40.0, l.y * line_height * 3.0),
        };
        if event.modifiers.shift && !self.wrap {
            self.scroll_x = (self.scroll_x - if dx == 0.0 { dy } else { dx }).max(0.0);
        } else {
            if !self.wrap {
                self.scroll_x = (self.scroll_x - dx).max(0.0);
            }
            self.scroll_y = (self.scroll_y - dy).max(0.0);
        }
        self.perturb_scroll(cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let m = ks.modifiers;
        let primary = m.control || m.platform;
        let extend = m.shift;
        match key {
            "left" => {
                let target = if m.alt {
                    let mut i = self.cursor.min(self.content.len());
                    while i > 0
                        && self.content[..i]
                            .chars()
                            .next_back()
                            .map(|c| c.is_whitespace())
                            .unwrap_or(false)
                    {
                        i -= self.content[..i].chars().next_back().unwrap().len_utf8();
                    }
                    while i > 0
                        && !self.content[..i]
                            .chars()
                            .next_back()
                            .map(|c| c.is_whitespace())
                            .unwrap_or(true)
                    {
                        i -= self.content[..i].chars().next_back().unwrap().len_utf8();
                    }
                    i
                } else if !extend && !self.selected_range().is_empty() {
                    self.selected_range().start
                } else {
                    self.prev_boundary(self.cursor)
                };
                if !extend && self.selected_range().is_empty() {
                    let target = self.prev_boundary(self.cursor);
                    self.move_to(target, false, cx);
                } else if !extend {
                    self.move_to(target, false, cx);
                } else {
                    if self.anchor.is_none() {
                        self.anchor = Some(self.cursor);
                    }
                    self.cursor = self.prev_boundary(self.cursor);
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "right" => {
                if !extend && !self.selected_range().is_empty() {
                    let target = self.selected_range().end;
                    self.move_to(target, false, cx);
                } else if extend {
                    if self.anchor.is_none() {
                        self.anchor = Some(self.cursor);
                    }
                    self.cursor = self.next_boundary(self.cursor);
                    self.ensure_cursor_visible();
                    cx.notify();
                } else {
                    let target = self.next_boundary(self.cursor);
                    self.move_to(target, false, cx);
                }
                cx.stop_propagation();
            }
            "up" => {
                self.move_vertical(-1, extend, cx);
                cx.stop_propagation();
            }
            "down" => {
                self.move_vertical(1, extend, cx);
                cx.stop_propagation();
            }
            "home" => {
                let target = if primary {
                    0
                } else {
                    self.line_bounds(self.cursor).0
                };
                self.move_to(target, extend, cx);
                cx.stop_propagation();
            }
            "end" => {
                let target = if primary {
                    self.content.len()
                } else {
                    self.line_bounds(self.cursor).1
                };
                self.move_to(target, extend, cx);
                cx.stop_propagation();
            }
            "pageup" | "pagedown" => {
                let layout_h = self
                    .layout
                    .as_ref()
                    .map(|l| l.viewport_height)
                    .unwrap_or(ui_scaled(300.0));
                let line_h = self
                    .layout
                    .as_ref()
                    .map(|l| l.line_height)
                    .unwrap_or(ui_scaled(20.0));
                let lines = (layout_h / line_h).round() as i32;
                let delta = if key == "pageup" { -lines } else { lines };
                for _ in 0..delta.unsigned_abs() {
                    self.move_vertical(delta.signum(), extend, cx);
                }
                cx.stop_propagation();
            }
            "backspace" => {
                if !self.read_only {
                    let range = self.selected_range();
                    if !range.is_empty() {
                        self.replace_range(range, "", window, cx);
                    } else {
                        let prev = self.prev_boundary(self.cursor);
                        if prev != self.cursor {
                            self.replace_range(prev..self.cursor, "", window, cx);
                        }
                    }
                }
                cx.stop_propagation();
            }
            "delete" => {
                if !self.read_only {
                    let range = self.selected_range();
                    if !range.is_empty() {
                        self.replace_range(range, "", window, cx);
                    } else {
                        let next = self.next_boundary(self.cursor);
                        if next != self.cursor {
                            self.replace_range(self.cursor..next, "", window, cx);
                        }
                    }
                }
                cx.stop_propagation();
            }
            "tab" => {
                if !self.read_only {
                    let range = self.selected_range();
                    self.replace_range(range, "\t", window, cx);
                }
                cx.stop_propagation();
            }
            "enter" | "return" => {
                if !self.read_only {
                    let range = self.selected_range();
                    self.replace_range(range, "\n", window, cx);
                }
                cx.stop_propagation();
            }
            "a" if primary => {
                self.select_all(cx);
                cx.stop_propagation();
            }
            "c" if primary => {
                self.copy(cx);
                cx.stop_propagation();
            }
            "x" if primary => {
                self.cut(window, cx);
                cx.stop_propagation();
            }
            "v" if primary => {
                self.paste(window, cx);
                cx.stop_propagation();
            }
            "z" if primary && !m.shift => {
                self.undo(cx);
                cx.stop_propagation();
            }
            "z" if primary && m.shift => {
                self.redo(cx);
                cx.stop_propagation();
            }
            "y" if primary => {
                self.redo(cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn update_layout(&mut self, layout: EditorLayout) {
        self.scroll_y = layout.scroll_y;
        self.layout = Some(layout);
    }
}

impl EntityInputHandler for CodeEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = utf16_range_to_utf8(&self.content, &range_utf16);
        actual_range.replace(utf8_range_to_utf16(&self.content, &range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.selected_range();
        Some(UTF16Selection {
            range: utf8_range_to_utf16(&self.content, &range),
            reversed: self.anchor.map(|a| a > self.cursor).unwrap_or(false),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = utf16_range_to_utf8(&self.content, &range_utf16);
        self.anchor = Some(range.start);
        self.cursor = range.end;
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|range| utf8_range_to_utf16(&self.content, range))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let new_text = normalize_newlines(new_text);
        let range = range_utf16
            .map(|r| utf16_range_to_utf8(&self.content, &r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selected_range());
        self.replace_range(range, &new_text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let text = normalize_newlines(new_text);
        self.replace_text_in_range(range_utf16, &text, window, cx);
        if !text.is_empty() {
            let start = self.cursor - text.len();
            self.marked = Some(start..self.cursor);
            if let Some(selection) = new_selected_range_utf16 {
                let local = utf16_range_to_utf8(&text, &selection);
                self.anchor = Some(start + local.start);
                self.cursor = start + local.end;
            }
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = utf16_range_to_utf8(&self.content, &range_utf16);
        let start = self.line_bounds(range.start).0;
        let row = layout.rows.iter().find(|row| row.line_start == start)?;
        let h = px(layout.line_height);
        let pos = row.wrapped.position_for_index(range.start - start, h)?;
        let end = row
            .wrapped
            .position_for_index(range.end - start, h)
            .unwrap_or(pos);
        Some(Bounds::new(
            point(
                px(layout.text_left - layout.scroll_x) + pos.x,
                px(layout.text_top + row.y - layout.scroll_y) + pos.y,
            ),
            size((end.x - pos.x).max(px(1.0)), h),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.index_for_point(point)?;
        Some(utf8_offset_to_utf16(&self.content, index))
    }
}

impl EventEmitter<CodeEditorEvent> for CodeEditor {}

impl Focusable for CodeEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

struct EditorElement {
    editor: Entity<CodeEditor>,
}

struct EditorPrepaint {
    rows: Vec<VisualRow>,
    bounds: Bounds<Pixels>,
    pad: f32,
    ln_x: f32,
    ln_width: f32,
    text_left: f32,
    text_top: f32,
    line_height: f32,
    font_size: f32,
    scroll_x: f32,
    scroll_y: f32,
    viewport_width: f32,
    viewport_height: f32,
    line_tops: Vec<f32>,
    content_height: f32,
}

fn syntax_runs(line: &str, dark: bool) -> Vec<TextRun> {
    let font_normal = Font {
        family: mono_family(),
        features: Default::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    };
    let font_bold = Font {
        weight: FontWeight::BOLD,
        ..font_normal.clone()
    };
    let font_italic = Font {
        style: FontStyle::Italic,
        ..font_normal.clone()
    };
    let base_color = if dark {
        theme::hex_color("#e6edf3")
    } else {
        theme::hex_color("#1a1a1a")
    };
    let comment_color = if dark {
        theme::hex_color("#6f7a8a")
    } else {
        theme::hex_color("#9aa0aa")
    };
    let ip_color = if dark {
        theme::hex_color("#5aa2ff")
    } else {
        theme::hex_color("#0063b1")
    };
    let domain_color = if dark {
        theme::hex_color("#79c37a")
    } else {
        theme::hex_color("#1e7d32")
    };

    if line.is_empty() {
        return Vec::new();
    }
    let hash_pos = line.find('#');
    let code_end = hash_pos.unwrap_or(line.len());
    let code = &line[..code_end];

    let mut intervals: Vec<(usize, usize, gpi_color::ColorKind)> = Vec::new();
    for m in ip_regex().find_iter(code) {
        intervals.push((m.start(), m.end(), gpi_color::ColorKind::Ip));
    }
    let mut token_start: Option<usize> = None;
    for (idx, ch) in code.char_indices() {
        if ch.is_whitespace() {
            if let Some(start) = token_start.take() {
                check_domain_interval(code, start, idx, start > 0, &mut intervals);
            }
        } else if token_start.is_none() {
            token_start = Some(idx);
        }
    }
    if let Some(start) = token_start {
        check_domain_interval(code, start, code.len(), start > 0, &mut intervals);
    }
    if let Some(hash) = hash_pos {
        intervals.push((hash, line.len(), gpi_color::ColorKind::Comment));
    }
    intervals.sort_by_key(|(start, _, _)| *start);
    let mut runs = Vec::new();
    let mut pos = 0;
    for (start, end, kind) in intervals {
        let start = start.max(pos).min(line.len());
        let end = end.max(start).min(line.len());
        if start > pos {
            runs.push(TextRun {
                len: start - pos,
                font: font_normal.clone(),
                color: base_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        if end > start {
            let (font, color) = match kind {
                gpi_color::ColorKind::Ip => (font_bold.clone(), ip_color),
                gpi_color::ColorKind::Domain => (font_normal.clone(), domain_color),
                gpi_color::ColorKind::Comment => (font_italic.clone(), comment_color),
            };
            runs.push(TextRun {
                len: end - start,
                font,
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            pos = end;
        }
    }
    if pos < line.len() {
        runs.push(TextRun {
            len: line.len() - pos,
            font: font_normal,
            color: base_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    runs
}

mod gpi_color {
    #[derive(Clone, Copy)]
    pub enum ColorKind {
        Ip,
        Domain,
        Comment,
    }
}

fn check_domain_interval(
    code: &str,
    start: usize,
    end: usize,
    preceded_by_space: bool,
    intervals: &mut Vec<(usize, usize, gpi_color::ColorKind)>,
) {
    if !preceded_by_space || end <= start {
        return;
    }
    let token = &code[start..end];
    let Some(dot) = token.rfind('.') else {
        return;
    };
    let tld = &token[dot + 1..];
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return;
    }
    if !token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return;
    }
    if dot == 0 {
        return;
    }
    intervals.push((start, end, gpi_color::ColorKind::Domain));
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = EditorPrepaint;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name("code-editor-element".into()))
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let editor = self.editor.read(cx);
        let content = editor.content();
        let scroll_x = editor.scroll_x;
        let scroll_y = editor.scroll_y;
        let wrap = editor.wrap;
        let dark = theme::current_dark();

        let scale = get_ui_scale() as f32;
        let font_size = 14.0 * scale;
        let line_height = (font_size * 1.38).max(font_size + 4.0);
        let pad = 12.0 * scale;
        let digit_w = font_size * 0.6;
        let line_starts: Vec<_> = std::iter::once(0)
            .chain(content.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let total_lines = line_starts.len();
        let digits = total_lines.max(1).to_string().len().max(2) as f32;
        let ln_x = f32::from(bounds.left()) + pad;
        let ln_width = 16.0 * scale + digit_w * digits;
        let text_left = ln_x + ln_width + 8.0 * scale;
        let text_top = f32::from(bounds.top()) + pad;
        let viewport_width = (f32::from(bounds.right()) - pad - text_left).max(40.0);
        let viewport_height = (f32::from(bounds.size.height) - 2.0 * pad).max(40.0);

        let mut content_height = total_lines as f32 * line_height;
        let scroll_y = if wrap {
            scroll_y
        } else {
            scroll_y.min((content_height - viewport_height).max(0.0))
        };
        let start_line = if wrap {
            0
        } else {
            ((scroll_y / line_height).floor() as usize)
                .saturating_sub(1)
                .min(total_lines.saturating_sub(1))
        };
        let mut rows = Vec::new();
        let mut line_tops = Vec::new();
        let mut y = start_line as f32 * line_height;
        let mut line_index = start_line;
        while line_index < total_lines {
            if wrap {
                line_tops.push(y);
            }
            let line_start = line_starts[line_index];
            let line_end = if line_index + 1 < total_lines {
                line_starts[line_index + 1] - 1
            } else {
                content.len()
            };
            let line_text = &content[line_start..line_end.max(line_start)];
            let runs = syntax_runs(line_text, dark);
            let text: SharedString = SharedString::from(line_text.to_string());
            let wrap_wrap = if wrap { Some(px(viewport_width)) } else { None };
            let shaped =
                window
                    .text_system()
                    .shape_text(text, px(font_size), &runs, wrap_wrap, None);
            if let Ok(lines) = shaped {
                for wrapped in lines {
                    let height = f32::from(wrapped.size(px(line_height)).height);
                    let height = if height <= 0.0 { line_height } else { height };
                    if y + height >= scroll_y && y <= scroll_y + viewport_height + line_height {
                        rows.push(VisualRow {
                            line_index,
                            line_start,
                            y,
                            height,
                            wrapped,
                        });
                    }
                    y += height;
                }
            }
            if !wrap && y > scroll_y + viewport_height + line_height * 2.0 {
                break;
            }
            line_index += 1;
        }

        if wrap {
            content_height = y;
        }
        let scroll_y = scroll_y.min((content_height - viewport_height).max(0.0));
        EditorPrepaint {
            rows,
            bounds,
            pad,
            ln_x,
            ln_width,
            text_left,
            text_top,
            line_height,
            font_size,
            scroll_x,
            scroll_y,
            viewport_width,
            viewport_height,
            line_tops,
            content_height,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (
            focus_handle,
            cursor_line_start,
            cursor,
            selected_range,
            search_matches,
            search_current,
            diff_lines,
            cursor_line_index,
        ) = {
            let editor = self.editor.read(cx);
            (
                editor.focus_handle.clone(),
                editor.line_bounds(editor.cursor).0,
                editor.cursor.min(editor.content.len()),
                editor.selected_range(),
                editor.search_matches.clone(),
                editor.search_current,
                editor.diff_lines.clone(),
                line_index_for_offset(&editor.content, editor.cursor),
            )
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let dark = theme::current_dark();
        let p = theme::palette(dark);
        let line_height = prepaint.line_height;
        let lh_px = px(line_height);
        let clip = Bounds::new(
            point(
                px(f32::from(prepaint.bounds.left()) + prepaint.pad),
                px(f32::from(prepaint.bounds.top()) + prepaint.pad),
            ),
            size(
                px(f32::from(prepaint.bounds.size.width) - prepaint.pad * 2.0),
                px(f32::from(prepaint.bounds.size.height) - prepaint.pad * 2.0),
            ),
        );
        let ln_bg = if dark {
            theme::hex_color("#232a35")
        } else {
            theme::hex_color("#f0f2f6")
        };
        let ln_fg = if dark {
            theme::hex_color("#7d8593")
        } else {
            theme::hex_color("#9aa0aa")
        };
        let ln_current = if dark {
            theme::hex_color("#e6e9f0")
        } else {
            theme::hex_color("#1a1a1a")
        };

        let text_origin_x = prepaint.text_left - prepaint.scroll_x;
        let text_clip = ContentMask {
            bounds: Bounds::new(
                point(px(prepaint.text_left), px(prepaint.text_top)),
                size(px(prepaint.viewport_width), px(prepaint.viewport_height)),
            ),
        };

        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            // line number column background
            window.paint_quad(fill(
                Bounds::new(
                    point(
                        px(prepaint.ln_x),
                        px(f32::from(prepaint.bounds.top()) + prepaint.pad),
                    ),
                    size(px(prepaint.ln_width), px(prepaint.viewport_height)),
                ),
                ln_bg,
            ));

            for row in &prepaint.rows {
                let row_top = prepaint.text_top + row.y - prepaint.scroll_y;
                let row_height = row.height;
                let row_x = text_origin_x;
                let line_len = row.wrapped.text.len();

                // diff highlight
                if diff_lines.contains(&(row.line_index + 1)) {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(prepaint.text_left), px(row_top)),
                            size(px(prepaint.viewport_width), px(row_height)),
                        ),
                        rgba(0xdc505046),
                    ));
                }

                window.with_content_mask(Some(text_clip), |window| {
                    // selection
                    if !selected_range.is_empty() {
                        let line_start = row.line_start;
                        let line_end = line_start + line_len;
                        if selected_range.start < line_end && selected_range.end > line_start {
                            let s = selected_range.start.max(line_start) - line_start;
                            let e = selected_range.end.min(line_end) - line_start;
                            if s < e {
                                paint_row_range(
                                    window,
                                    row,
                                    s..e,
                                    p.editor_sel,
                                    point(px(row_x), px(row_top)),
                                    lh_px,
                                    prepaint.viewport_width,
                                );
                            }
                        }
                    }

                    // search matches
                    let first = search_matches.partition_point(|&(_, end)| end <= row.line_start);
                    for (i, (m_start, m_end)) in search_matches.iter().enumerate().skip(first) {
                        if *m_start >= row.line_start + line_len {
                            break;
                        }
                        let line_start = row.line_start;
                        let line_end = line_start + line_len;
                        if *m_start < line_end && *m_end > line_start {
                            let s = (*m_start).max(line_start) - line_start;
                            let e = (*m_end).min(line_end) - line_start;
                            if s < e {
                                let alpha: u32 = if i as i32 == search_current {
                                    0x96
                                } else {
                                    0x47
                                };
                                let color: gpui::Hsla = gpui::rgba(0x2d7dff00 | alpha).into();
                                paint_row_range(
                                    window,
                                    row,
                                    s..e,
                                    color,
                                    point(px(row_x), px(row_top)),
                                    lh_px,
                                    prepaint.viewport_width,
                                );
                            }
                        }
                    }

                    // text
                    row.wrapped
                        .paint(
                            point(px(row_x), px(row_top)),
                            lh_px,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        )
                        .ok();
                });

                // line number
                let line_text_color = if row.line_index == cursor_line_index {
                    ln_current
                } else {
                    ln_fg
                };
                let num = (row.line_index + 1).to_string();
                let num_run = TextRun {
                    len: num.len(),
                    font: Font {
                        family: mono_family(),
                        features: Default::default(),
                        fallbacks: None,
                        weight: FontWeight::NORMAL,
                        style: FontStyle::Normal,
                    },
                    color: line_text_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped_num = window.text_system().shape_line(
                    SharedString::from(num),
                    px(prepaint.font_size),
                    &[num_run],
                    None,
                );
                let num_x = prepaint.ln_x + prepaint.ln_width
                    - 8.0 * get_ui_scale() as f32
                    - f32::from(shaped_num.width());
                shaped_num
                    .paint(
                        point(px(num_x), px(row_top)),
                        lh_px,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    )
                    .ok();
            }

            // cursor
            if focus_handle.is_focused(window)
                && let Some(row) = prepaint
                    .rows
                    .iter()
                    .find(|r| r.line_start == cursor_line_start)
                && let Some(pos) = row
                    .wrapped
                    .position_for_index(cursor - row.line_start, lh_px)
            {
                let row_top = prepaint.text_top + row.y - prepaint.scroll_y;
                let origin = point(px(text_origin_x) + pos.x, px(row_top) + pos.y);
                window.with_content_mask(Some(text_clip), |window| {
                    window.paint_quad(fill(
                        Bounds::new(origin, size(px(1.5 * get_ui_scale() as f32), lh_px)),
                        p.editor_text,
                    ));
                });
            }
        });

        let rows = std::mem::take(&mut prepaint.rows);
        let layout = EditorLayout {
            text_left: prepaint.text_left,
            text_top: prepaint.text_top,
            line_height: prepaint.line_height,
            scroll_x: prepaint.scroll_x,
            scroll_y: prepaint.scroll_y,
            viewport_width: prepaint.viewport_width,
            viewport_height: prepaint.viewport_height,
            rows,
            line_tops: std::mem::take(&mut prepaint.line_tops),
            content_height: prepaint.content_height,
        };
        self.editor.update(cx, |editor, _| {
            editor.update_layout(layout);
        });
    }
}

fn paint_row_range(
    window: &mut Window,
    row: &VisualRow,
    range: Range<usize>,
    color: gpui::Hsla,
    origin: Point<Pixels>,
    line_height: Pixels,
    viewport_width: f32,
) {
    let Some(start) = row.wrapped.position_for_index(range.start, line_height) else {
        return;
    };
    let Some(end) = row.wrapped.position_for_index(range.end, line_height) else {
        return;
    };
    let lh = f32::from(line_height);
    let start_line = (f32::from(start.y) / lh).floor() as usize;
    let end_line = (f32::from(end.y) / lh).floor() as usize;
    let wrap_w = row
        .wrapped
        .wrap_width
        .map(f32::from)
        .unwrap_or(viewport_width);
    for line in start_line..=end_line {
        let x1 = if line == start_line {
            f32::from(start.x)
        } else {
            0.0
        };
        let x2 = if line == end_line {
            f32::from(end.x)
        } else {
            wrap_w
        };
        let width = (x2 - x1).max(if x1 == x2 { 2.0 } else { 0.0 });
        window.paint_quad(fill(
            Bounds::new(
                point(
                    px(f32::from(origin.x) + x1),
                    px(f32::from(origin.y) + line as f32 * lh),
                ),
                size(px(width), px(lh)),
            ),
            color,
        ));
    }
}

impl Render for CodeEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("code-editor")
            .size_full()
            .key_context("CodeEditor")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(EditorElement {
                editor: cx.entity(),
            })
    }
}

// ---- UTF-16 helper functions ----
fn utf16_offset_to_utf8(content: &str, offset_utf16: usize) -> usize {
    let mut utf16 = 0;
    let mut utf8 = 0;
    for ch in content.chars() {
        if utf16 >= offset_utf16 {
            break;
        }
        utf16 += ch.len_utf16();
        utf8 += ch.len_utf8();
    }
    utf8
}

fn utf8_offset_to_utf16(content: &str, offset_utf8: usize) -> usize {
    let mut utf16 = 0;
    let mut utf8 = 0;
    for ch in content.chars() {
        if utf8 >= offset_utf8 {
            break;
        }
        utf8 += ch.len_utf8();
        utf16 += ch.len_utf16();
    }
    utf16
}

fn utf16_range_to_utf8(content: &str, range: &Range<usize>) -> Range<usize> {
    utf16_offset_to_utf8(content, range.start)..utf16_offset_to_utf8(content, range.end)
}

fn utf8_range_to_utf16(content: &str, range: &Range<usize>) -> Range<usize> {
    utf8_offset_to_utf16(content, range.start)..utf8_offset_to_utf16(content, range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_search_returns_original_byte_positions() {
        let text = "İ🌍 Пример.org пример.ORG примерXorg";
        let matches = search_ranges(text, "пример.org");
        assert_eq!(matches.len(), 2);
        assert_eq!(&text[matches[0].0..matches[0].1], "Пример.org");
        assert_eq!(&text[matches[1].0..matches[1].1], "пример.ORG");
        assert!(search_ranges(text, "").is_empty());
    }

    #[test]
    fn editor_converts_utf16_selection_and_newlines() {
        let text = normalize_newlines("a\r\n🌍я\rb");
        assert_eq!(text, "a\n🌍я\nb");
        let bytes = utf16_range_to_utf8(&text, &(2..5));
        assert_eq!(&text[bytes.clone()], "🌍я");
        assert_eq!(utf8_range_to_utf16(&text, &bytes), 2..5);
    }
}
