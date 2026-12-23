//! Bottom status bar rendered with GPUI Kit's `StatusBar`.

use gpui_kit::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    component::{ActiveTheme as _, Theme, status_bar::StatusBar},
    div, px,
};
use ui::{
    components::{PermissionMode, escape_visible_text},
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

/// The permission mode, shown only while Bypass is on, in the danger colour so it stays visible.
/// Its menu lives in the agent panel, so it cannot open from here.
fn render_mode_label(view: &MainWindow, theme: &Theme) -> Option<impl IntoElement + use<>> {
    let mode = match view.desired_agent_mode.lock() {
        Ok(guard) => *guard,
        Err(_) => PermissionMode::default(),
    };
    if mode != PermissionMode::Bypass {
        return None;
    }
    Some(
        div()
            .id("sb-permission-mode")
            .test_support()
            .aria_label(format!("Permission mode: {}", mode.label()))
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.warning)
            .child(format!("Mode: {}", mode.label())),
    )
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
    div()
        .id(id)
        .test_support()
        .aria_label(text.clone())
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(color)
        .child(text)
}

/// Renders the 24 px status bar: the script sync state, real notices and Bypass mode on the
/// left, the engine version and the processor type on the right.
pub fn render_status_bar(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    // With no mission open there is nothing to be in sync with, so no state shows.
    let sync = view.mission_name().map(|_| {
        let label = view.script_pane.read(cx).sync_state(cx).label();
        status_text("sb-sync", label.to_owned(), muted)
    });
    let processor = processor_label(std::env::consts::ARCH).to_owned();

    let mut bar = StatusBar::new()
        .h(px(STATUS_BAR_HEIGHT))
        .flex_shrink_0()
        .bg(theme.status_bar)
        .border_t_1()
        .border_color(theme.status_bar_border)
        .text_size(px(TYPE_LABEL_SIZE));
    if let Some(sync) = sync {
        bar = bar.left(sync);
    }
    bar = bar.left(status_text("sb-notice", status_notice(view), muted));
    if let Some(mode) = render_mode_label(view, theme) {
        bar = bar.left(mode);
    }
    bar.right(status_text("sb-engine-version", engine_label(view), muted))
        .right(status_text("sb-processor", processor, muted))
}
