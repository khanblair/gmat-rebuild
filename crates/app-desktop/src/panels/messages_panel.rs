//! Bottom messages panel hosting the virtualized `MessageList`.

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};
use ui::components::{MessageCounts, MessageListState, panel_header};
use ui::tokens::{SPACE_3, TYPE_LABEL_SIZE};

use crate::progress::{ProgressView, render_progress};
use crate::shell::MainWindow;

/// Renders the messages panel below the work area.
pub fn render_messages_panel(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let focus_handle = view.messages_focus().clone();
    let message_list = view.message_list().clone();
    let (runs, counts) = {
        let list = message_list.read(cx);
        (run_count(list.state()), list.total_counts())
    };
    // Solver progress is shown only while the run has some; it stays with the run.
    let progress = view
        .runner
        .as_ref()
        .and_then(|runner| runner.solver_progress.as_ref())
        .map(|progress| render_progress(&ProgressView::from_progress(progress), theme));
    let close_button = Button::new("messages-close")
        .xsmall()
        .ghost()
        .icon(LucideIcon::Close)
        .tooltip("Hide messages panel (Cmd+J)")
        .accessibility_label("Hide messages panel")
        .on_click(cx.listener(|this, _, window, cx| {
            this.toggle_messages_panel(window, cx);
        }))
        .into_any_element();
    let header_end = header_trailing(runs, counts, close_button, cx);
    v_flex()
        .id("messages-panel")
        .test_support()
        .size_full()
        .min_h_0()
        .min_w_0()
        .bg(theme.background)
        .border_t_1()
        .border_color(theme.border)
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .child(panel_header("Messages", Some(header_end), cx))
        .children(progress)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(message_list),
        )
}

/// Number of runs in the list, shown as the run number in the header.
fn run_count(state: &MessageListState) -> usize {
    match state {
        MessageListState::Empty => 0,
        MessageListState::Streaming(runs) | MessageListState::Filled(runs) => runs.len(),
    }
}

/// Header end: run number, error and warning counts, then the close button.
fn header_trailing(
    runs: usize,
    counts: MessageCounts,
    close_button: AnyElement,
    cx: &App,
) -> AnyElement {
    let run_note = (runs > 0).then(|| header_note("messages-run-count", format!("Run {runs}"), cx));
    h_flex()
        .items_center()
        .gap(px(SPACE_3))
        .children(run_note)
        .child(header_note(
            "messages-error-count",
            count_text(counts.errors, "error", "errors"),
            cx,
        ))
        .child(header_note(
            "messages-warning-count",
            count_text(counts.warnings, "warning", "warnings"),
            cx,
        ))
        .child(close_button)
        .into_any_element()
}

fn header_note(id: &'static str, text: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(id)
        .test_support()
        .flex_shrink_0()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

fn count_text(count: usize, one: &str, many: &str) -> String {
    let word = if count == 1 { one } else { many };
    format!("{count} {word}")
}
