//! Collapsed "Thinking" row for the reasoning a model streams. The text is plain: it is
//! escaped and wrapped like agent text, and it is never parsed as markup or instructions.

use gpui_kit::{
    Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    div, px,
};

use crate::{
    components::agent_panel_rows::escape_and_wrap,
    tokens::{SPACE_1, SPACE_2, TYPE_DENSE_SIZE},
};

/// Longest reasoning text kept for one row, in characters. Later text is dropped.
pub const MAX_THINKING_CHARS: usize = 4000;

/// Marks a row whose reasoning was cut at [`MAX_THINKING_CHARS`].
pub const THINKING_TRUNCATED_MARK: &str = " [more reasoning not shown]";

/// Adds streamed reasoning to a row's text, keeping it within [`MAX_THINKING_CHARS`].
pub fn push_thinking_text(text: &mut String, delta: &str) {
    if text.ends_with(THINKING_TRUNCATED_MARK) {
        return;
    }
    let room = MAX_THINKING_CHARS.saturating_sub(text.chars().count());
    if delta.chars().count() <= room {
        text.push_str(delta);
        return;
    }
    text.extend(delta.chars().take(room));
    text.push_str(THINKING_TRUNCATED_MARK);
}

/// Events from one thinking row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkingRowEvent {
    /// The row was opened or closed. The list must measure it again.
    ToggleExpanded,
}

/// One collapsed or expanded reasoning row.
pub struct ThinkingRow {
    text: String,
    wrapped_lines: Vec<String>,
    expanded: bool,
    focus: FocusHandle,
}

impl EventEmitter<ThinkingRowEvent> for ThinkingRow {}

impl ThinkingRow {
    pub fn new(text: String, cx: &mut Context<Self>) -> Self {
        let wrapped_lines = escape_and_wrap(&text).1;
        Self {
            text,
            wrapped_lines,
            expanded: false,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Adds streamed reasoning text and redraws the row.
    pub fn append(&mut self, delta: &str, cx: &mut Context<Self>) {
        push_thinking_text(&mut self.text, delta);
        self.wrapped_lines = escape_and_wrap(&self.text).1;
        cx.notify();
    }

    pub fn toggle_expanded(&mut self, cx: &mut Context<Self>) {
        self.expanded = !self.expanded;
        cx.emit(ThinkingRowEvent::ToggleExpanded);
        cx.notify();
    }

    fn render_body(&self, theme: &Theme) -> impl IntoElement + use<> {
        let mut body = v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_1))
            .pl(px(SPACE_2))
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.muted_foreground);
        for line in &self.wrapped_lines {
            body = body.child(div().w_full().min_w_0().child(line.clone()));
        }
        if self.wrapped_lines.is_empty() {
            body = body.child(div().child("No reasoning text."));
        }
        body
    }
}

impl Render for ThinkingRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let chevron = if self.expanded {
            LucideIcon::ChevronDown
        } else {
            LucideIcon::ChevronRight
        };
        let aria = if self.expanded {
            "Thinking, expanded. Press to collapse."
        } else {
            "Thinking, collapsed. Press to expand."
        };
        let header = Button::new("thinking-row-toggle")
            .xsmall()
            .ghost()
            .icon(chevron)
            .label("Thinking")
            .accessibility_label(aria)
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_expanded(cx)));
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_1))
            .child(header)
            .children(self.expanded.then(|| self.render_body(&theme)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appended_reasoning_is_cut_at_the_limit_and_marked() {
        let mut text = "a".repeat(MAX_THINKING_CHARS - 2);
        push_thinking_text(&mut text, "bcdef");
        assert!(text.ends_with(THINKING_TRUNCATED_MARK));
        assert_eq!(
            text.chars().count(),
            MAX_THINKING_CHARS + THINKING_TRUNCATED_MARK.chars().count()
        );
        push_thinking_text(&mut text, "more");
        assert_eq!(text.matches(THINKING_TRUNCATED_MARK).count(), 1);
    }

    #[test]
    fn short_reasoning_is_kept_whole() {
        let mut text = String::from("Checking ");
        push_thinking_text(&mut text, "Hohmann.");
        assert_eq!(text, "Checking Hohmann.");
    }
}
