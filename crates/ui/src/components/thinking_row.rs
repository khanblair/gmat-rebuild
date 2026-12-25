//! Collapsed "Thinking" row for the reasoning a model streams. The text is plain: it is
//! escaped like agent text, and it is never parsed as markup or instructions.

use gpui_kit::{
    Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Window,
    component::{
        ActiveTheme as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};

use crate::{
    components::safe_text::escape_layout_text,
    icons::Glyph,
    tokens::{SPACE_1, SPACE_2, SPACE_4, TYPE_DENSE_SIZE},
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
    expanded: bool,
    focus: FocusHandle,
    /// How long the reasoning took. `None` while it is still arriving.
    seconds: Option<u64>,
}

/// "Thinking" while the reasoning arrives, then how long it took.
fn thinking_label(seconds: Option<u64>) -> String {
    match seconds {
        None => "Thinking".to_owned(),
        Some(0) => "Thought for under 1 s".to_owned(),
        Some(seconds) => format!("Thought for {seconds} s"),
    }
}

impl EventEmitter<ThinkingRowEvent> for ThinkingRow {}

impl ThinkingRow {
    pub fn new(text: String, cx: &mut Context<Self>) -> Self {
        Self {
            text,
            expanded: false,
            focus: cx.focus_handle().tab_stop(true),
            seconds: None,
        }
    }

    /// Shows how long the reasoning took.
    pub(super) fn set_seconds(&mut self, seconds: Option<u64>, cx: &mut Context<Self>) {
        self.seconds = seconds;
        cx.notify();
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
            .ml(px(SPACE_2))
            .pl(px(SPACE_4))
            .border_l_2()
            .border_color(theme.border)
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.muted_foreground);
        if self.text.is_empty() {
            body = body.child(div().child("No reasoning text."));
        } else {
            let shown = escape_layout_text(&self.text).text;
            body = body.child(div().w_full().min_w_0().whitespace_normal().child(shown));
        }
        body
    }
}

impl Render for ThinkingRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let chevron = if self.expanded {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronRight
        };
        let label = thinking_label(self.seconds);
        let state = if self.expanded {
            "expanded. Press to collapse."
        } else {
            "collapsed. Press to expand."
        };
        let header = Button::new("thinking-row-toggle")
            .ghost()
            .h(px(22.0))
            .px(px(SPACE_1))
            .accessibility_label(format!("{label}, {state}"))
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_expanded(cx)))
            .child(
                h_flex()
                    .items_center()
                    .gap(px(SPACE_2))
                    .text_size(px(TYPE_DENSE_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(chevron.icon(10.0))
                    .child(label),
            );
        v_flex()
            .w_full()
            .min_w_0()
            .items_start()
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
