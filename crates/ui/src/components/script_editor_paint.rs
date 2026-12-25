//! How the script editor looks: syntax colors, the tinted error line, the display settings and
//! the text area with its gutter border.

use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement, Styled, Window,
    base::input::RopeExt as _,
    component::{
        ActiveTheme as _, Theme,
        input::{Editor, GutterStyle},
    },
    div, px,
};

use super::{DiagnosticSeverity, ScriptEditor};
use crate::{
    components::script_syntax,
    kit::{DisplayPrefs, display_prefs},
};

/// Text larger than this is colored a moment after typing stops, not on every key.
const LIVE_HIGHLIGHT_BYTES: usize = 100_000;
const HIGHLIGHT_DELAY: Duration = Duration::from_millis(200);

/// The editor's own padding left of the line numbers. It keeps room for three digits, so a
/// short script needs no more space than this.
const EDITOR_PAD: f32 = 6.0;
/// Space between a line number and the gutter border, and between the border and the text.
const BEFORE_BORDER: f32 = 4.0;
const AFTER_BORDER: f32 = 12.0;
const GUTTER_GAP: f32 = BEFORE_BORDER + 1.0 + AFTER_BORDER;

impl ScriptEditor {
    /// Watches the theme and the display settings, which change how the text looks.
    pub(super) fn watch_looks(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [gpui_kit::Subscription; 2] {
        [
            cx.observe_global::<Theme>(|this, cx| {
                this.highlight(cx);
                this.tint_error_lines(cx);
            }),
            cx.observe_global_in::<DisplayPrefs>(window, |this, window, cx| {
                let numbers = display_prefs(cx).line_numbers;
                this.editor.update(cx, |state, cx| {
                    state.set_line_number(numbers, window, cx);
                });
                cx.notify();
            }),
        ]
    }

    /// Colors the whole text again.
    pub(super) fn highlight(&mut self, cx: &mut Context<Self>) {
        self.highlight_task = None;
        let text = self.editor.read(cx).value();
        let styles = script_syntax::decorations(&text, cx);
        match &self.syntax {
            Some(collection) => collection.set(styles, cx),
            None => {
                self.syntax = Some(self.editor.update(cx, |state, cx| {
                    state.create_decorations_collection(styles, cx)
                }));
            }
        }
    }

    /// Colors the text after an edit: at once for a normal script, later for a very long one.
    pub(super) fn highlight_after_edit(&mut self, cx: &mut Context<Self>) {
        if self.editor.read(cx).text().len() <= LIVE_HIGHLIGHT_BYTES {
            self.highlight(cx);
            return;
        }
        let timer = cx.background_executor().timer(HIGHLIGHT_DELAY);
        self.highlight_task = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |this, cx| this.highlight(cx));
        }));
    }

    /// Tints the lines that carry an error.
    pub(super) fn tint_error_lines(&mut self, cx: &mut Context<Self>) {
        let lines: Vec<usize> = self
            .diagnostics
            .items()
            .iter()
            .filter(|item| item.severity == DiagnosticSeverity::Error)
            .map(|item| item.line)
            .collect();
        script_syntax::set_error_lines(&self.editor, &mut self.error_marks, &lines, cx);
    }

    /// The line of the first error, counting from 1.
    pub fn first_error_line(&self) -> Option<usize> {
        self.diagnostics
            .items()
            .iter()
            .find(|item| item.severity == DiagnosticSeverity::Error)
            .map(|item| item.line)
    }

    /// Moves the cursor to the line of the first error.
    pub fn go_to_first_error(&mut self, cx: &mut Context<Self>) {
        let first = self
            .diagnostics
            .items()
            .iter()
            .position(|item| item.severity == DiagnosticSeverity::Error);
        if let Some(index) = first {
            self.go_to_diagnostic(index, cx);
        }
    }

    /// Moves the cursor to the start of `line`, counted from 1.
    pub fn reveal_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.go_to_line(line, cx);
    }

    /// The number of lines in the text.
    pub fn line_count(&self, cx: &App) -> usize {
        self.editor.read(cx).text().lines_len()
    }

    /// The text area in the chosen font size, with a border right of the line numbers.
    pub(super) fn render_text_area(&self, read_only: bool, cx: &mut Context<Self>) -> AnyElement {
        let prefs = display_prefs(cx);
        let size = prefs.editor_font_size;
        // The width of the last layout; the next frame corrects it after a change.
        let gutter = f32::from(self.editor.read(cx).line_number_width());
        let border = (prefs.line_numbers && gutter > GUTTER_GAP).then(|| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(EDITOR_PAD + gutter - AFTER_BORDER - 1.0))
                .w(px(1.0))
                .bg(cx.theme().border)
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            // The Editor element resets the text widget's read-only flag to its own
            // builder value on every render, so the flag must be passed here.
            .child(
                Editor::new(&self.editor)
                    .readonly(read_only)
                    .appearance(false)
                    .bordered(false)
                    .gutter_style(GutterStyle::default().with_gap(px(GUTTER_GAP)))
                    .text_size(px(size))
                    .line_height(px((size * 1.5).round()))
                    .context_menu(move |menu, _, _| {
                        crate::components::script_editor_menu::context_menu(menu, read_only)
                    })
                    .size_full(),
            )
            .children(border)
            .into_any_element()
    }
}
