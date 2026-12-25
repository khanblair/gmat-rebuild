//! The header of the main window: the outline switch and file name at the left, the run status
//! in the middle, and the run controls, Settings and the agent switch at the right. It sits on
//! the ground color inside GPUI Kit's `TitleBar`, which leaves room for the macOS window
//! buttons.

use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, Size, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px, transparent_black,
};
use ui::{
    components::{
        RunOutcome, RunPhase, RunStatus, RunStatusText, RunToolbarAction, render_run_controls,
        render_run_detail_strip, render_run_status,
    },
    icons::Glyph,
    kit::{ground, icon_button},
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_2, SPACE_4, TOOLBAR_HEIGHT, TYPE_LABEL_SIZE},
};

use crate::panels::header_menu::file_menu_button;
#[cfg(test)]
pub(crate) use crate::panels::header_menu::mission_label;
use crate::shell::MainWindow;
use crate::solver_limit::{iteration_limit, solver_command};

/// The engine named before a run has reported its version.
const ENGINE_VERSION: &str = "R2026a";

/// Renders the header and, when a run or a blocked run has something to explain, the wrapped
/// detail line under it.
pub fn render_toolbar(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let status = view.run_status().clone();
    let theme = cx.theme().clone();
    // The miss beside the outcome says what the detail line would say.
    let detail_strip = missed_goal(view, &status)
        .is_none()
        .then(|| render_run_detail_strip(&status, &theme))
        .flatten();

    let bar = TitleBar::new()
        .h(px(TOOLBAR_HEIGHT))
        .flex_shrink_0()
        .bg(ground(cx))
        .border_color(transparent_black())
        .child(
            h_flex()
                .w_full()
                .h_full()
                .min_w_0()
                .items_center()
                .gap(px(SPACE_4))
                .pr(px(SPACE_4))
                .child(render_left(view, cx))
                .child(render_center_status(view, &status, cx))
                .child(render_right(view, &status, cx)),
        );

    v_flex()
        .id("run-toolbar")
        .test_support()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .bg(ground(cx))
        .child(bar)
        .children(detail_strip)
}

fn render_left(view: &MainWindow, cx: &mut Context<MainWindow>) -> impl IntoElement {
    h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2 * 2.0))
        .child(
            icon_button(
                "tb-toggle-left",
                Glyph::PanelLeft,
                16.0,
                "Toggle left panel (Cmd+B)",
            )
            .ghost()
            .toggled(view.left_panel_open())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_left_panel(window, cx))),
        )
        .child(file_menu_button(view, cx))
}

/// The words the status needs from the run: engine, live solver step, run number and
/// iteration count.
fn status_text(view: &MainWindow, status: &RunStatus, cx: &App) -> RunStatusText {
    let version = view
        .runner
        .as_ref()
        .and_then(|runner| runner.engine_version())
        .unwrap_or(ENGINE_VERSION);
    let idle = if status.cleaned_run_blocked_reason().is_some() {
        "Not ready to run".to_owned()
    } else {
        format!("Ready. GMAT {version} engine")
    };
    let runner = view.runner.as_ref();
    let frame = runner
        .and_then(|runner| runner.solver_progress.as_ref())
        .and_then(|progress| progress.solvers.last())
        .and_then(|solver| solver.frames.last());
    let activity = frame
        .filter(|frame| status.phase == RunPhase::Running && !frame.is_final)
        .map(|frame| {
            let mut step = format!("{}, iteration {}", frame.name, frame.iteration);
            let limit = runner
                .and_then(|runner| runner.run_script.as_deref())
                .and_then(|script| iteration_limit(script, &frame.name, view.engine_catalog()));
            if let Some(limit) = limit {
                step = format!("{step} of {limit}");
            }
            match solver_command(&frame.solver_type) {
                Some(command) => format!("{command} {step}"),
                None => step,
            }
        });
    let run = runner
        .and_then(|runner| runner.active_run.as_ref())
        .and_then(|run| view.output_tree.read(cx).run_number(&run.id))
        .map(|number| format!("Run {number}"));
    let iterations = frame.map(|frame| match frame.iteration {
        1 => "1 iteration".to_owned(),
        count => format!("{count} iterations"),
    });
    let note = missed_goal(view, status).or(iterations);
    RunStatusText {
        idle,
        activity,
        run,
        note,
    }
}

/// The header's words for a run that ended short of its goals.
fn missed_goal(view: &MainWindow, status: &RunStatus) -> Option<String> {
    if status.phase != RunPhase::Ended(RunOutcome::NotConverged) {
        return None;
    }
    view.runner.as_ref()?.miss_note.clone()
}

fn render_center_status(
    view: &MainWindow,
    status: &RunStatus,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let text = status_text(view, status, cx);
    let record = ended_run(view, status).map(|run_id| record_link(run_id, cx));
    h_flex()
        .min_w_0()
        .justify_center()
        .items_center()
        .gap(px(SPACE_2))
        .child(render_run_status(status, &text, cx.theme()))
        .children(record)
}

/// The run the header's outcome belongs to, once it has ended.
fn ended_run(view: &MainWindow, status: &RunStatus) -> Option<String> {
    if !matches!(status.phase, RunPhase::Ended(_)) {
        return None;
    }
    let run = view.runner.as_ref()?.active_run.as_ref()?;
    Some(run.id.clone())
}

fn record_link(run_id: String, cx: &mut Context<MainWindow>) -> AnyElement {
    Button::new("tb-open-record")
        .small()
        .ghost()
        .flex_none()
        .accessibility_label("Open the record of this run")
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_record(&run_id, window, cx);
        }))
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(cx.theme().primary)
                .whitespace_nowrap()
                .child("Open record"),
        )
        .into_any_element()
}

fn render_right(
    view: &MainWindow,
    status: &RunStatus,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let focus = view.run_toolbar_focus().clone();
    let has_runner = view.has_runner();
    let handle = cx.entity().downgrade();
    let run_controls = render_run_controls(status, &focus, move |action, cx| {
        let _ = handle.update(cx, |this, cx| {
            if !has_runner {
                this.set_notice(action.notice(), cx);
                return;
            }
            match action {
                RunToolbarAction::Run => this.request_run_from_toolbar(cx),
                RunToolbarAction::Stop => this.stop_run(cx),
                RunToolbarAction::Pause => this.pause_or_resume_run(true, cx),
                RunToolbarAction::Resume => this.pause_or_resume_run(false, cx),
            }
        });
    });
    let divider = div()
        .flex_none()
        .w(px(1.0))
        .h(px(20.0))
        .mx(px(SPACE_2 * 2.0))
        .bg(cx.theme().border);

    h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_end()
        .gap(px(6.0))
        .child(run_controls)
        .child(divider)
        .child(settings_button(cx))
        .child(
            icon_button(
                "tb-toggle-agent",
                Glyph::PanelRight,
                16.0,
                "Toggle agent panel (Cmd+Shift+A)",
            )
            .ghost()
            .toggled(view.agent_panel_open())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_agent_panel(window, cx))),
        )
}

fn settings_button(cx: &mut Context<MainWindow>) -> Button {
    Button::new("tb-settings")
        .ghost()
        .with_size(Size::Large)
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_4))
        .rounded(px(RADIUS_CONTROL))
        .accessibility_label("Settings")
        .tooltip("Settings (Cmd+,)")
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .text_size(px(13.0))
                .font_weight(FontWeight::NORMAL)
                .child(Glyph::Settings.icon(15.0))
                .child("Settings"),
        )
        .on_click(cx.listener(|this, _, window, cx| this.settings_action(window, cx)))
}
