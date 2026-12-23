//! Window tests for the view tools. A scripted provider drives one agent turn that opens a
//! plot and reads the window back. The plot points are fed in the way the reader feeds
//! them, and the answers are checked against those points.

use std::time::Instant;

use agent::{
    VIEW_ARRANGE_TOOL, VIEW_OPEN_TOOL, VIEW_SNAPSHOT_TOOL, ViewAnswer, ViewKind, ViewRequest,
};
use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{PlotKind, XyPoint};
use gpui_kit::{Entity, FocusHandle, Focusable as _, TestAppContext, VisualTestContext};
use providers::Message;
use serde_json::{Value, json};
use ui::components::{AgentTurnState, ReportViewerState, RunOutcome, RunPhase, RunStatus, TurnEnd};

use crate::agent_window_support::{Script, call, open_mission_window, reply, send};
use crate::run_controller::ActiveRun;
use crate::run_test_support::{FakePlan, ScriptedLauncher, pump_until};
use crate::shell::MainWindow;

/// The plot the tests open: y = 2x for x = 1 to 4.
pub(crate) fn ramp_summary() -> PlotSummary {
    PlotSummary {
        id: 1,
        name: "Ramp".to_owned(),
        kind: PlotKind::Xy,
        curves: vec!["Value".to_owned()],
        objects: Vec::new(),
        x_axis: "Time".to_owned(),
        y_axis: "Value".to_owned(),
        ended: false,
        dropped: 0,
        names_dropped: 0,
        host_dropped: 0,
        last_point: 4,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        central_body: None,
        view: None,
        dropped_detail: 0,
    }
}

pub(crate) fn ramp_points() -> Vec<PlotPoint> {
    (1_u64..=4)
        .map(|number| {
            let x = number as f64;
            PlotPoint {
                number,
                sample: PlotSample::Xy(XyPoint {
                    x,
                    y: vec![x * 2.0],
                }),
            }
        })
        .collect()
}

/// Feeds the ramp plot into the window, and marks a run as open that did not converge.
fn set_up_window(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.plot_workspace().update(cx, |plots, cx| {
                plots.inject_batch_for_test(ramp_summary(), ramp_points(), cx);
            });
            if let Some(runner) = this.runner.as_mut() {
                runner.active_run = Some(ActiveRun {
                    id: "run-7".to_owned(),
                    mission_name: "Alpha".to_owned(),
                    started_instant: Instant::now(),
                    started_utc: None,
                    live: false,
                });
            }
            this.run_status = RunStatus::new(RunPhase::Ended(RunOutcome::NotConverged))
                .with_detail("Solver DifferentialCorrector did not converge.");
        });
    });
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, cx| window.focused(cx))
}

/// The text and error flag the window gave the agent for one tool call.
fn tool_result(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
    call_id: &str,
) -> Option<(String, bool)> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .agent
            .history
            .iter()
            .find_map(|message| match message {
                Message::ToolResults(results) => results
                    .iter()
                    .find(|result| result.call_id == call_id)
                    .map(|result| (result.content.clone(), result.is_error)),
                _ => None,
            })
    })
}

/// The JSON after the header line that marks the answer as data.
fn json_after_header(content: &str) -> Value {
    let (_, body) = content
        .split_once('\n')
        .expect("the answer has a header line");
    serde_json::from_str(body).expect("the answer holds JSON")
}

#[gpui_kit::test]
fn agent_opens_plot_and_reads_its_real_values(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply(
            "",
            vec![call(
                "v-open",
                VIEW_OPEN_TOOL,
                json!({ "view": "plot", "name": "Ramp" }),
            )],
        ),
        reply("", vec![call("v-snap", VIEW_SNAPSHOT_TOOL, json!({}))]),
        reply("The Ramp plot runs from 2 to 8.", Vec::new()),
    ]);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-plot",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    set_up_window(&shell, cx);
    let before = focused(cx);
    send(&shell, cx, "show the Ramp plot and tell me its values");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert_eq!(focused(cx), before, "a view request must not move focus");

    let (opened, opened_error) = tool_result(&shell, cx, "v-open").expect("view_open answered");
    assert!(!opened_error, "view_open failed: {opened}");

    let (snapshot, snapshot_error) =
        tool_result(&shell, cx, "v-snap").expect("view_snapshot answered");
    assert!(!snapshot_error, "view_snapshot failed: {snapshot}");
    assert_ramp_reading(&json_after_header(&snapshot));
}

/// Checks the snapshot against the ramp plot and the run the test set up.
fn assert_ramp_reading(value: &Value) {
    assert_eq!(value["open_view"], "plot");
    assert_eq!(value["run"]["id"], "run-7");
    assert_eq!(value["run"]["outcome"], "Not converged");
    assert_eq!(
        value["run"]["detail"],
        "Solver DifferentialCorrector did not converge."
    );
    let plot = &value["plots"][0];
    assert_eq!(plot["name"], "Ramp");
    assert_eq!(plot["last_point"], 4);
    let series = &plot["series"][0];
    assert_eq!(series["name"], "Value");
    assert_eq!(series["points"], 4);
    let y = &series["coords"]["y"];
    assert_eq!(y["count"], 4);
    assert_eq!(y["first"], 2.0);
    assert_eq!(y["last"], 8.0);
    assert_eq!(y["min"], 2.0);
    assert_eq!(y["max"], 8.0);
    assert_eq!(series["coords"]["x"]["max"], 4.0);
}

#[gpui_kit::test]
fn unknown_plot_name_is_refused_with_the_plots_that_exist(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply(
            "",
            vec![call(
                "v-bad",
                VIEW_OPEN_TOOL,
                json!({ "view": "plot", "name": "Nope" }),
            )],
        ),
        reply("No plot has that name.", Vec::new()),
    ]);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-bad-name",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    set_up_window(&shell, cx);
    send(&shell, cx, "open the Nope plot");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });

    let (text, is_error) = tool_result(&shell, cx, "v-bad").expect("view_open answered");
    assert!(is_error, "an unknown plot must be an error");
    assert!(
        text.contains("Ramp"),
        "the error lists the open plots: {text}"
    );
}

#[gpui_kit::test]
fn arrange_answers_with_the_panels_as_they_are_now(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply(
            "",
            vec![call(
                "v-arrange",
                VIEW_ARRANGE_TOOL,
                json!({ "messages": false }),
            )],
        ),
        reply("", vec![call("v-snap", VIEW_SNAPSHOT_TOOL, json!({}))]),
        reply("Messages are hidden.", Vec::new()),
    ]);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-arrange",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "hide the messages");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });

    let (arranged, arranged_error) =
        tool_result(&shell, cx, "v-arrange").expect("view_arrange answered");
    assert!(!arranged_error, "view_arrange failed: {arranged}");
    let (snapshot, _) = tool_result(&shell, cx, "v-snap").expect("view_snapshot answered");
    let value = json_after_header(&snapshot);
    assert_eq!(value["panels"]["messages"], false);
    assert_eq!(value["panels"]["left"], true);
}

/// Runs one view request on the window, as the view wiring does.
fn answer(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
    request: ViewRequest,
) -> ViewAnswer {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.answer_view(&request, None, window, cx))
    })
}

fn open_request(view: ViewKind, name: Option<&str>) -> ViewRequest {
    ViewRequest::Open {
        view,
        run_id: None,
        name: name.map(str::to_owned),
    }
}

#[gpui_kit::test]
fn bare_report_open_refuses_a_report_of_another_run(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-report-run",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    set_up_window(&shell, cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let state =
                ReportViewerState::from_raw_text(Some("old.txt".to_owned()), "Time  Value\n1  2\n");
            this.open_report(state, window, cx);
            this.output.report_run = Some("run-A".to_owned());
        });
    });

    let message = answer(&shell, cx, open_request(ViewKind::Report, None))
        .expect_err("a bare open must not show another run's report");
    assert!(
        message.contains("run-A"),
        "the error names the owning run: {message}"
    );

    let snapshot = answer(&shell, cx, ViewRequest::Snapshot).expect("snapshot answered");
    assert_eq!(snapshot["report"]["run_id"], "run-A");
}

#[gpui_kit::test]
fn plot_open_is_refused_while_the_script_has_the_keyboard(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-script-typing",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    set_up_window(&shell, cx);
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.focus_editor(window, cx));
    });

    let message = answer(&shell, cx, open_request(ViewKind::Plot, Some("Ramp")))
        .expect_err("the tab must not change under the keyboard");
    assert!(
        message.contains("text field"),
        "the reason is given: {message}"
    );
    let snapshot = answer(&shell, cx, ViewRequest::Snapshot).expect("snapshot answered");
    assert_eq!(snapshot["open_view"], "script", "the tab did not change");
}

#[gpui_kit::test]
fn help_open_is_refused_while_an_approval_waits(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-help-approval",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| {
        shell.update(cx, |this, _| {
            this.agent.turn = AgentTurnState::AwaitingApproval;
        });
    });

    let message = answer(&shell, cx, open_request(ViewKind::Help, None))
        .expect_err("help must not cover a pending approval");
    assert!(
        message.contains("approval"),
        "the reason is given: {message}"
    );
}

#[gpui_kit::test]
fn hiding_the_agent_panel_is_refused_while_the_message_box_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-composer-typing",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let composer = this
                .agent_panel()
                .read(cx)
                .input_state()
                .read(cx)
                .focus_handle(cx);
            composer.focus(window, cx);
        });
    });

    let request = ViewRequest::Arrange {
        left: None,
        messages: None,
        agent: Some(false),
    };
    let value = answer(&shell, cx, request).expect("arrange answered");
    assert_eq!(value["panels"]["agent"], true, "the agent panel stays open");
    assert!(
        value["refused"]
            .as_array()
            .is_some_and(|refused| !refused.is_empty()),
        "the refusal is listed: {value}"
    );
}

#[gpui_kit::test]
fn snapshot_marks_the_plots_stale_when_the_reader_gives_up(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "view-stale",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    set_up_window(&shell, cx);
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.plot_workspace()
                .update(cx, |plots, cx| plots.give_up_for_test(cx));
        });
    });

    let snapshot = answer(&shell, cx, ViewRequest::Snapshot).expect("snapshot answered");
    assert!(
        snapshot["plots_stale"]
            .as_str()
            .is_some_and(|reason| reason.contains("run not found")),
        "the snapshot says the plots are stale: {snapshot}"
    );
}
