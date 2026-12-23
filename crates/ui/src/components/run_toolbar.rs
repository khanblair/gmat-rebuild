//! Shared run controls, status indicator, and wrapped detail strip for the main toolbar.

use std::rc::Rc;

use gpui_kit::{
    App, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Icon, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        spinner::Spinner,
    },
    div, px,
};

use crate::{
    components::{
        run_outcome_badge::RunOutcomeBadge,
        run_state::{ButtonRule, RunPhase, RunStatus},
        safe_text::escape_visible_text,
    },
    tokens::{CONTROL_HEIGHT, ICON_SMALL, SPACE_1, SPACE_2, SPACE_3, TYPE_LABEL_SIZE},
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
            icon: LucideIcon::Play,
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
            icon: LucideIcon::Square,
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
            LucideIcon::Play,
            "Resume the paused run",
        )
    } else {
        (
            RunToolbarAction::Pause,
            LucideIcon::Pause,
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
    icon: LucideIcon,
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
        .small()
        .icon(spec.icon)
        .tooltip(tooltip)
        .accessibility_label(aria);
    let button = if spec.icon_only {
        button.w(px(CONTROL_HEIGHT)).h(px(CONTROL_HEIGHT))
    } else {
        button.label(spec.rule.label)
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
        button.ghost()
    }
}

fn phase_leading_icon(phase: RunPhase, color: gpui_kit::Hsla) -> Option<gpui_kit::AnyElement> {
    match phase {
        RunPhase::Idle | RunPhase::Ended(_) => None,
        RunPhase::Queued => Some(
            Icon::new(LucideIcon::Clock)
                .with_size(px(ICON_SMALL))
                .text_color(color)
                .into_any_element(),
        ),
        RunPhase::Paused => Some(
            Icon::new(LucideIcon::Pause)
                .with_size(px(ICON_SMALL))
                .text_color(color)
                .into_any_element(),
        ),
        RunPhase::Loading | RunPhase::Running | RunPhase::Stopping => {
            Some(Spinner::new().xsmall().color(color).into_any_element())
        }
    }
}

/// Renders the inline run phase label, icon or spinner, and optional duration.
///
/// For ended runs this delegates to [`RunOutcomeBadge`] so only `Completed`
/// uses success styling.
pub fn render_run_status(status: &RunStatus, theme: &Theme) -> impl IntoElement {
    if let RunPhase::Ended(outcome) = status.phase {
        let mut badge = RunOutcomeBadge::new(outcome).id("run-outcome-badge");
        if let Some(duration) = status.duration {
            badge = badge.duration(duration);
        }
        return div()
            .id("run-toolbar-status")
            .test_support()
            .role(Role::Status)
            .aria_label(status.status_accessibility_label())
            .flex_shrink_0()
            .child(badge.render(theme))
            .into_any_element();
    }

    let color = status.phase.color(theme);
    let row = h_flex()
        .id("run-toolbar-status")
        .test_support()
        .role(Role::Status)
        .aria_label(status.status_accessibility_label())
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_1))
        .children(phase_leading_icon(status.phase, color))
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(status.phase.label()),
        );

    let row = if let Some(dur) = status.formatted_duration() {
        row.child(
            div()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(dur),
        )
    } else {
        row
    };

    row.into_any_element()
}

/// Renders the optional detail line below the title bar, wrapping within the window width.
pub fn render_run_detail_strip(status: &RunStatus, theme: &Theme) -> Option<impl IntoElement> {
    let raw = status.cleaned_detail()?;
    let detail = escape_visible_text(raw).text;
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
            .w_full()
            .min_w_0()
            .px(px(SPACE_3))
            .py(px(SPACE_1))
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.title_bar_border)
            .whitespace_normal()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(color)
            .child(detail),
    )
}
