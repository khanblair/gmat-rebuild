//! Headless window tests for what the script pane gives the editor: load-error marks for the
//! text that ran, and completion names from the engine catalog.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use app_core::engine_catalog::Catalog;
use app_core::runs::RunRecord;
use engine_client::DescribeReport;
use engine_protocol::{LoadErrorFrame, ResourceField, ResourceTypeFrame};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use ui::components::{RunOutcome, RunPhase, ScriptEditor};

use crate::resource_events::CatalogLoad;
use crate::resource_ops::ResourceRecord;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, pump_until, settle, start_via_click,
};
use crate::script_pane::PaneState;
use crate::shell::MainWindow;

const ORIGINAL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";

/// Pumps frames until the script pane shows its file, or fails after five seconds.
fn wait_ready(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        let ready =
            cx.update(|_, app| shell.read(app).script_pane.read(app).state() == &PaneState::Ready);
        if ready {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the script pane"
        );
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_mission<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    open_window(cx, env.config(env.mission_a.clone(), launcher))
}

fn editor_of(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Entity<ScriptEditor> {
    cx.update(|_, app| shell.read(app).script_pane.read(app).editor().clone())
}

fn marked_lines(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) -> Vec<usize> {
    cx.update(|_, app| editor.read(app).marked_lines(app))
}

/// Replaces the editor text, puts the cursor at the end, asks for completion and returns
/// the names offered.
fn completions_after(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
    text: &str,
) -> Vec<String> {
    cx.update(|window, app| editor.update(app, |e, cx| e.set_text(text, window, cx)));
    settle(cx);
    cx.update(|window, app| editor.update(app, |e, cx| e.focus_editor(window, cx)));
    settle(cx);
    cx.simulate_keystrokes("cmd-down");
    settle(cx);
    cx.simulate_keystrokes("ctrl-space");
    settle(cx);
    cx.update(|_, app| editor.read(app).completions().to_vec())
}

fn field(name: &str) -> ResourceField {
    ResourceField {
        name: name.to_owned(),
        field_type: "Real".to_owned(),
        read_only: None,
        default: None,
        choices: Vec::new(),
        unit: None,
    }
}

fn spacecraft_catalog() -> Catalog {
    Catalog::from_report(DescribeReport {
        resource_types: vec![ResourceTypeFrame {
            name: "Spacecraft".to_owned(),
            fields: vec![field("SMA"), field("Id"), field("Epoch")],
            fields_truncated: false,
            skipped_fields: 0,
        }],
        commands: Vec::new(),
        resource_types_truncated: false,
        commands_truncated: false,
        skipped_types: 0,
        skipped_fields: 0,
    })
}

#[gpui_kit::test]
fn a_load_error_marks_its_line_until_the_text_changes(cx: &mut TestAppContext) {
    let env = LiveEnv::new("feed-marks");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let (shell, cx) = open_mission(cx, &env);
    wait_ready(cx, &shell);
    let editor = editor_of(cx, &shell);
    let pane = cx.update(|_, app| shell.read(app).script_pane.clone());
    let (path, digest) = cx.update(|_, app| {
        let pane = pane.read(app);
        (
            pane.source().expect("a mission is open").path,
            pane.digest().expect("a file digest").to_owned(),
        )
    });

    let mut record = RunRecord::queued(
        "run-1".to_owned(),
        path,
        digest,
        "2026-12-23T00:00:00Z".to_owned(),
    );
    record.load_errors.push(LoadErrorFrame {
        message: "Unknown command in line:    \" 2: BeginMissionSequence;\"".to_owned(),
        lines: vec![2],
    });
    cx.update(|_, app| pane.update(app, |pane, cx| pane.apply_run_result(&record, cx)));
    settle(cx);
    assert_eq!(marked_lines(cx, &editor), vec![2]);

    cx.update(|window, app| editor.update(app, |e, cx| e.focus_editor(window, cx)));
    settle(cx);
    cx.simulate_input("x");
    settle(cx);
    assert!(
        marked_lines(cx, &editor).is_empty(),
        "typing clears the mark"
    );

    cx.simulate_keystrokes("backspace");
    settle(cx);
    assert!(
        marked_lines(cx, &editor).is_empty(),
        "the old text does not bring the mark back"
    );
}

/// The script text of `count` numbered comment lines. The fake load error names lines 12 and 18.
fn numbered_script(count: usize) -> String {
    (1..=count).map(|n| format!("% line {n}\n")).collect()
}

/// The `script_sha256` the run wrote to its `record.json` in the mission's workspace.
fn recorded_digest(env: &LiveEnv, run_id: &str) -> String {
    let workspace = env.mission_a.parent().expect("workspace folder");
    let record = workspace
        .join(".gmat-rebuild")
        .join("runs")
        .join(run_id)
        .join("record.json");
    let bytes = fs::read(&record).expect("read record.json");
    let value: serde_json::Value = serde_json::from_slice(&bytes).expect("parse record.json");
    value["script_sha256"]
        .as_str()
        .expect("script_sha256 is a string")
        .to_owned()
}

#[gpui_kit::test]
fn a_real_run_that_ends_with_load_errors_marks_the_editor(cx: &mut TestAppContext) {
    let env = LiveEnv::new("feed-poll");
    fs::write(&env.mission_a, numbered_script(20)).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    wait_ready(cx, &shell);
    let editor = editor_of(cx, &shell);
    let pane_digest = cx.update(|_, app| {
        shell
            .read(app)
            .script_pane
            .read(app)
            .digest()
            .expect("a file digest")
            .to_owned()
    });

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::LoadError)
    });
    settle(cx);

    assert_eq!(marked_lines(cx, &editor), vec![12, 18]);
    let run_id = cx.update(|_, app| {
        let runner = shell.read(app).runner().expect("runner");
        runner.message_runs.last().expect("a run").id.clone()
    });
    assert_eq!(recorded_digest(&env, &run_id), pane_digest);
}

#[gpui_kit::test]
fn a_run_of_another_mission_leaves_the_marks_alone(cx: &mut TestAppContext) {
    let env = LiveEnv::new("feed-other");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let (shell, cx) = open_mission(cx, &env);
    wait_ready(cx, &shell);
    let editor = editor_of(cx, &shell);
    let pane = cx.update(|_, app| shell.read(app).script_pane.clone());
    let digest = cx.update(|_, app| pane.read(app).digest().expect("digest").to_owned());

    let mut record = RunRecord::queued(
        "run-2".to_owned(),
        "other/mission.m".to_owned(),
        digest,
        "2026-12-23T00:00:00Z".to_owned(),
    );
    record.load_errors.push(LoadErrorFrame {
        message: "Unknown command".to_owned(),
        lines: vec![1],
    });
    cx.update(|_, app| pane.update(app, |pane, cx| pane.apply_run_result(&record, cx)));
    settle(cx);
    assert!(marked_lines(cx, &editor).is_empty());
}

#[gpui_kit::test]
fn with_a_catalog_the_editor_completes_types_and_fields(cx: &mut TestAppContext) {
    let env = LiveEnv::new("feed-complete");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let (shell, cx) = open_mission(cx, &env);
    wait_ready(cx, &shell);
    let editor = editor_of(cx, &shell);
    cx.update(|window, app| {
        shell.update(app, |this, cx| {
            let epoch = this.resource_book.mission_epoch;
            let answer = Ok(Arc::new(spacecraft_catalog()));
            this.apply_catalog(CatalogLoad { epoch, answer }, window, cx);
            this.resource_book.records = vec![ResourceRecord {
                name: "Sat".to_owned(),
                type_name: "Spacecraft".to_owned(),
                include: None,
            }];
            this.push_completion_names(cx);
        });
    });
    settle(cx);

    assert_eq!(
        completions_after(cx, &editor, "Create "),
        vec!["Spacecraft".to_owned()]
    );
    assert_eq!(
        completions_after(cx, &editor, "Sat."),
        vec!["SMA".to_owned(), "Id".to_owned(), "Epoch".to_owned()]
    );
}

#[gpui_kit::test]
fn without_a_catalog_the_editor_offers_nothing(cx: &mut TestAppContext) {
    let env = LiveEnv::new("feed-no-catalog");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let (shell, cx) = open_mission(cx, &env);
    wait_ready(cx, &shell);
    let editor = editor_of(cx, &shell);
    cx.update(|_, app| {
        shell.update(app, |this, cx| this.push_completion_names(cx));
    });
    settle(cx);

    assert!(completions_after(cx, &editor, "Create ").is_empty());
    assert!(completions_after(cx, &editor, "Sat.").is_empty());
}
