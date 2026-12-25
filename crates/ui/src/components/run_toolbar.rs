//! Shared run controls, status indicator, and wrapped detail strip for the main toolbar.

use std::rc::Rc;

use gpui_kit::{
    App, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{
        Disableable as _, Sizable as _, Size, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        spinner::Spinner,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    components::{
        output_model::RunOutcome,
        run_outcome_badge::RunOutcomeBadge,
        run_state::{ButtonRule, RunPhase, RunStatus},
        safe_text::{escape_visible_text, one_line},
    },
    icons::Glyph,
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_LABEL_SIZE},
};

/// Action emitted by `RunToolbar` controls when enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunToolbarAction {
    Run,
    Pause,
    Resume,
    Stop,
}

impl RunToolbarAction {
    /// Placeholder notice shown until the engine runner is wired in a later task.
    pub fn notice(self) -> &'static str {
        match self {
            Self::Run => "Run mission is not available yet.",
            Self::Pause => "Pause run needs a live run.",
            Self::Resume => "Resume run needs a paused run.",
            Self::Stop => "Stop run is not available yet.",
        }
    }
}

/// Focus handles owned by the window for the three run control buttons.
#[derive(Debug, Clone)]
pub struct RunToolbarFocus {
    pub run: FocusHandle,
    pub pause: FocusHandle,
    pub stop: FocusHandle,
}

impl RunToolbarFocus {
    /// Allocates focus handles for Run, Pause/Resume, and Stop.
    pub fn new(cx: &mut App) -> Self {
        Self {
            // A handle passed to `track_focus` keeps its own tab-stop flag, so the
            // flag is set here; `tab_stop(true)` on the element alone does nothing.
            run: cx.focus_handle().tab_stop(true),
            pause: cx.focus_handle().tab_stop(true),
            stop: cx.focus_handle().tab_stop(true),
        }
    }
}

/// Renders the Run, Pause/Resume, and Stop buttons reflecting `status`.
pub fn render_run_controls(
    status: &RunStatus,
    focus: &RunToolbarFocus,
    on_action: impl Fn(RunToolbarAction, &mut App) + 'static,
) -> impl IntoElement {
    let controls = status.phase.controls();
    let cb = Rc::new(on_action);

    let run_btn = build_run_button(
        RunButtonSpec {
            id: "tb-run",
            rule: controls.run,
            override_disabled_reason: status.cleaned_run_blocked_reason(),
            icon: (Glyph::PlayFill, 12.0),
            enabled_tooltip: "Run the mission in the GMAT engine (Cmd+R)",
            icon_only: false,
            primary: true,
            action: RunToolbarAction::Run,
        },
        &focus.run,
        cb.clone(),
    );
    let pause_btn = build_pause_button(status, controls.pause_or_resume, &focus.pause, cb.clone());
    let stop_btn = build_run_button(
        RunButtonSpec {
            id: "tb-stop",
            rule: controls.stop,
            override_disabled_reason: None,
            icon: (Glyph::StopFill, 11.0),
            enabled_tooltip: "Stop the current run (Cmd+.)",
            icon_only: true,
            primary: false,
            action: RunToolbarAction::Stop,
        },
        &focus.stop,
        cb,
    );

    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(run_btn)
        .child(pause_btn)
        .child(stop_btn)
}

fn build_pause_button(
    status: &RunStatus,
    rule: ButtonRule,
    focus: &FocusHandle,
    on_action: ActionHandler,
) -> Button {
    let (action, icon, enabled_tooltip) = if status.phase.is_paused() {
        (
            RunToolbarAction::Resume,
            (Glyph::PlayFill, 12.0),
            "Resume the paused run",
        )
    } else {
        (
            RunToolbarAction::Pause,
            (Glyph::PauseFill, 12.0),
            "Pause the current run",
        )
    };
    build_run_button(
        RunButtonSpec {
            id: "tb-pause",
            rule,
            override_disabled_reason: None,
            icon,
            enabled_tooltip,
            icon_only: true,
            primary: false,
            action,
        },
        focus,
        on_action,
    )
}

struct RunButtonSpec<'a> {
    id: &'static str,
    rule: ButtonRule,
    override_disabled_reason: Option<&'a str>,
    /// The icon and its size.
    icon: (Glyph, f32),
    enabled_tooltip: &'static str,
    /// Icon only, with the word kept as the accessibility label.
    icon_only: bool,
    primary: bool,
    action: RunToolbarAction,
}

type ActionHandler = Rc<dyn Fn(RunToolbarAction, &mut App)>;

fn build_run_button(
    spec: RunButtonSpec<'_>,
    focus: &FocusHandle,
    on_action: ActionHandler,
) -> Button {
    let blocked = spec.override_disabled_reason;
    let enabled = spec.rule.enabled && blocked.is_none();
    let (tooltip, aria) = match blocked {
        Some(reason) => (
            escape_visible_text(reason).text,
            format!(
                "{} (disabled): {}",
                spec.rule.label,
                escape_visible_text(reason).text
            ),
        ),
        None => (
            spec.rule.tooltip(spec.enabled_tooltip).to_owned(),
            spec.rule.accessibility_label(),
        ),
    };
    let action = spec.action;
    let button = Button::new(spec.id)
        .with_size(Size::Large)
        .h(px(CONTROL_HEIGHT))
        .rounded(px(RADIUS_CONTROL))
        .tooltip(tooltip)
        .accessibility_label(aria);
    let (glyph, size) = spec.icon;
    let button = if spec.icon_only {
        button
            .w(px(CONTROL_HEIGHT))
            .px(px(0.0))
            .child(glyph.icon(size))
    } else {
        button.px(px(SPACE_4)).child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .text_size(px(13.0))
                .font_weight(FontWeight::NORMAL)
                .child(glyph.icon(size))
                .child(spec.rule.label),
        )
    };
    // A disabled button is not a Tab stop, so its handle is not tracked.
    let button = if enabled {
        button.track_focus(focus).tab_stop(true)
    } else {
        button
    };
    let button = button.disabled(!enabled).on_click(move |_, _, cx| {
        // Defense in depth: disabled controls never emit actions.
        if enabled {
            on_action(action, cx);
        }
    });
    if spec.primary {
        button.primary()
    } else {
        button
    }
}

/// The words around the run phase that only the caller knows.
#[derive(Debug, Default, Clone)]
pub struct RunStatusText {
    /// Shown while no run has started, such as "Ready. GMAT R2026a engine".
    pub idle: String,
    /// What a live run is doing, such as "Target DC, iteration 3". The phase word when absent.
    pub activity: Option<String>,
    /// The ended run's name, such as "Run 2".
    pub run: Option<String>,
    /// More about the ended run, such as "5 iterations".
    pub note: Option<String>,
}

/// The spinner of a working run, or the icon of a queued or paused one.
fn phase_leading_icon(phase: RunPhase, color: gpui_kit::Hsla) -> Option<gpui_kit::AnyElement> {
    let still = |glyph: Glyph| glyph.icon(14.0).text_color(color).into_any_element();
    match phase {
        RunPhase::Idle | RunPhase::Ended(_) => None,
        RunPhase::Queued => Some(still(Glyph::Ring)),
        RunPhase::Paused => Some(still(Glyph::Pause)),
        RunPhase::Loading | RunPhase::Running | RunPhase::Stopping => {
            Some(Spinner::new().small().color(color).into_any_element())
        }
    }
}

/// Renders the inline run status: the idle text, the live activity with its time, or the
/// outcome of the ended run.
///
/// For ended runs this delegates to [`RunOutcomeBadge`] so only `Completed`
/// uses success styling.
pub fn render_run_status(
    status: &RunStatus,
    text: &RunStatusText,
    theme: &Theme,
) -> impl IntoElement {
    if let RunPhase::Ended(outcome) = status.phase {
        return render_ended(status, outcome, text, theme).into_any_element();
    }
    let color = status.phase.color(theme);
    let idle = status.phase == RunPhase::Idle;
    let words = if idle {
        text.idle.clone()
    } else {
        text.activity
            .clone()
            .unwrap_or_else(|| status.phase.label().to_owned())
    };
    let row = h_flex()
        .id("run-toolbar-status")
        .test_support()
        .role(Role::Status)
        .aria_label(status.status_accessibility_label())
        .min_w_0()
        .items_center()
        .gap(px(SPACE_3))
        .text_size(px(TYPE_LABEL_SIZE))
        .children(phase_leading_icon(status.phase, color))
        .child(
            div()
                .min_w_0()
                .truncate()
                .when(!idle, |this| this.font_weight(FontWeight::MEDIUM))
                .text_color(if idle {
                    theme.muted_foreground
                } else {
                    theme.foreground
                })
                .child(words),
        );
    row.children(status.formatted_duration().filter(|_| !idle).map(|time| {
        div()
            .flex_none()
            .font_family(theme.mono_font_family.clone())
            .text_color(theme.muted_foreground)
            .child(time)
    }))
    .into_any_element()
}

fn render_ended(
    status: &RunStatus,
    outcome: RunOutcome,
    text: &RunStatusText,
    theme: &Theme,
) -> impl IntoElement {
    let mut badge = RunOutcomeBadge::new(outcome).id("run-outcome-badge");
    if let Some(duration) = status.duration {
        badge = badge.duration(duration);
    }
    let about: Vec<String> = [
        text.run.clone(),
        status.formatted_duration(),
        text.note.clone(),
    ]
    .into_iter()
    .flatten()
    .collect();
    h_flex()
        .id("run-toolbar-status")
        .test_support()
        .role(Role::Status)
        .aria_label(status.status_accessibility_label())
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .text_size(px(TYPE_LABEL_SIZE))
        .child(badge.render(theme))
        .child(
            div()
                .min_w_0()
                .truncate()
                .pl(px(SPACE_1))
                .text_color(theme.muted_foreground)
                .child(about.join(", ")),
        )
}

/// Renders the optional detail line below the title bar, wrapping within the window width. An
/// engine message of many lines is joined into one, without its blank lines and rules; the whole
/// text is in the tooltip, the accessible name and Messages.
pub fn render_run_detail_strip(status: &RunStatus, theme: &Theme) -> Option<impl IntoElement> {
    let raw = status.cleaned_detail()?;
    let detail = escape_visible_text(raw).text;
    let shown = if raw.contains('\n') {
        one_line(raw)
    } else {
        detail.clone()
    };
    let color = match status.phase {
        RunPhase::Ended(outcome) => outcome.color(theme),
        _ => theme.muted_foreground,
    };
    Some(
        div()
            .id("run-toolbar-detail")
            .test_support()
            .role(Role::Status)
            .aria_label(detail.clone())
            .tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx))
            .w_full()
            .min_w_0()
            .px(px(SPACE_4))
            .pb(px(SPACE_2))
            .text_center()
            .whitespace_normal()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(color)
            .child(shown),
    )
}
