//! Bottom status bar, drawn on the window ground.

use gpui_kit::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};
use ui::{
    components::{PermissionMode, ScriptSyncState, escape_visible_text},
    kit::{dot, ground},
    tokens::{STATUS_BAR_HEIGHT, TYPE_LABEL_SIZE},
};

use crate::shell::MainWindow;

/// The processor type as people name it: Apple silicon is `arm64`, not `aarch64`.
pub(crate) fn processor_label(arch: &str) -> &str {
    match arch {
        "aarch64" => "arm64",
        other => other,
    }
}

/// The permission mode, in the danger colour while Bypass is on. Its menu lives in the agent
/// panel, so the button opens that panel and puts focus on the menu.
fn render_mode_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> impl IntoElement + use<> {
    let mode = match view.desired_agent_mode.lock() {
        Ok(guard) => *guard,
        Err(_) => PermissionMode::default(),
    };
    let color = if mode == PermissionMode::Bypass {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };
    Button::new("sb-permission-mode")
        .ghost()
        .xsmall()
        .h(px(20.0))
        .px(px(6.0))
        .accessibility_label(format!("Permission mode: {}", mode.label()))
        .tooltip("Change the permission mode in the agent panel")
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(format!("Mode: {}", mode.label())),
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.focus_agent(window, cx);
            let menu = this.agent_panel.read(cx).mode_menu().clone();
            let trigger = menu.read(cx).trigger_focus().clone();
            trigger.focus(window, cx);
        }))
}

/// What the footer says about the script: how its text stands against the file, or
/// "Form modified" while a resource form holds a value that is not applied.
fn sync_words(view: &MainWindow, cx: &Context<MainWindow>) -> Option<(&'static str, Hsla)> {
    // With no mission open there is nothing to be in sync with, so no state shows.
    view.mission_name()?;
    let state = view.script_pane.read(cx).sync_state(cx);
    let form = view.resource_book.panel.read(cx).form();
    let unapplied = !form.is_loading() && form.modified_count() > 0;
    let theme = cx.theme();
    Some(match state {
        ScriptSyncState::Synchronized if unapplied => ("Form modified", theme.warning),
        ScriptSyncState::Synchronized => (state.label(), theme.success),
        ScriptSyncState::ReadOnly => (state.label(), theme.muted_foreground),
        _ => (state.label(), theme.warning),
    })
}

/// The dot and words for the script's state.
fn render_sync((label, color): (&'static str, Hsla)) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .child(dot(color, 6.0))
        .child(status_text("sb-sync", label.to_owned(), color))
}

/// The notice on the left: a real notice, else the runner's message, never a filler.
fn status_notice(view: &MainWindow) -> String {
    view.notice()
        .filter(|text| !text.is_empty())
        .or_else(|| view.runner_message().filter(|text| !text.is_empty()))
        .map(|text| escape_visible_text(text).text)
        .unwrap_or_default()
}

/// The engine version, or the release name before the engine has reported one.
fn engine_label(view: &MainWindow) -> String {
    match view.engine_version() {
        Some(version) => format!("GMAT {}", escape_visible_text(version).text),
        None => "GMAT R2026a".to_owned(),
    }
}

/// One word or phrase on the status bar, readable by a screen reader.
fn status_text(id: &'static str, text: String, color: Hsla) -> impl IntoElement + use<> {
    listed_text(id, text, "", color)
}

/// A [`status_text`] drawn with `after` behind it, which the accessible name leaves out.
fn listed_text(
    id: &'static str,
    text: String,
    after: &str,
    color: Hsla,
) -> impl IntoElement + use<> {
    let shown = format!("{text}{after}");
    div()
        .id(id)
        .test_support()
        .aria_label(text)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(color)
        .child(shown)
}

/// "1 run" or "N runs", for an open mission.
fn run_count_text(view: &MainWindow, cx: &Context<MainWindow>) -> Option<String> {
    view.mission_name()?;
    let count = view.output_tree.read(cx).run_count();
    let word = if count == 1 { "run" } else { "runs" };
    Some(format!("{count} {word}"))
}

/// Renders the status bar: the script sync state, the permission mode, the model and real
/// notices on the left, the run count and the engine on the right.
pub fn render_status_bar(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let sync = sync_words(view, cx);
    let mode = render_mode_button(view, cx);
    let runs = run_count_text(view, cx);
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let model = view
        .panel_state
        .model_name
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .map(|model| format!("Model: {}", escape_visible_text(model).text));
    let processor = processor_label(std::env::consts::ARCH).to_owned();
    let engine = h_flex()
        .flex_none()
        .gap(px(4.0))
        .child(listed_text(
            "sb-engine-version",
            engine_label(view),
            ",",
            muted,
        ))
        .child(listed_text("sb-processor", processor, ",", muted))
        .child(status_text("sb-sandbox", "sandboxed".to_owned(), muted));

    h_flex()
        .id("status-bar")
        .h(px(STATUS_BAR_HEIGHT))
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap(px(16.0))
        .px(px(16.0))
        .bg(ground(cx))
        .children(sync.map(render_sync))
        .child(mode)
        .children(model.map(|model| status_text("sb-model", model, muted)))
        .child(div().flex_1().min_w_0().truncate().child(status_text(
            "sb-notice",
            status_notice(view),
            muted,
        )))
        .children(runs.map(|runs| status_text("sb-runs", runs, muted)))
        .child(engine)
}
