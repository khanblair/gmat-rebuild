//! Apply asks the engine first: a refused value stays beside its field and never
//! reaches the file, and a value the engine could not check is written with a note.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use app_core::run_check::{CleanChecker, RunChecker};
use engine_client::{CheckError, LaunchConfig};
use engine_protocol::CheckResultFrame;
use gpui_kit::TestAppContext;

use super::*;

const REFUSAL: &str = "**** ERROR **** Utility Exception: The value of \"-1\" for field \"SMA\" \
on object \"Sat\" is not an allowed value.\nThe allowed values are: [Real Number > 0] in line:\n   \
\"   2: Sat.SMA = -1;\"";

/// Gives no verdict, as a host that cannot start.
struct NoVerdict;

impl RunChecker for NoVerdict {
    fn check(
        &self,
        _config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        Err(CheckError::SandboxDisabled)
    }
}

/// Refuses a mission that sets the axis to -1, as the engine would.
pub(super) struct RefusesNegativeAxis;

impl RunChecker for RefusesNegativeAxis {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        let text = fs::read_to_string(&config.mission_script).expect("staged mission");
        if text.contains("Sat.SMA = -1;") {
            return Err(CheckError::LoadError {
                message: REFUSAL.to_owned(),
                lines: vec![2],
            });
        }
        CleanChecker.check(config, time_limit)
    }
}

fn apply_sma(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, value: &str) {
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, value, cx);
            panel.apply(cx);
        });
    });
}

fn open_sat<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    checker: Arc<dyn RunChecker>,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, MISSION).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let mut config = env.config(env.mission_a.clone(), launcher);
    config.run_checker = Some(checker);
    let (shell, cx) = open_window(cx, config);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    (shell, cx)
}

#[gpui_kit::test]
fn a_value_the_engine_refuses_never_reaches_the_file(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-engine-refuses");
    let (shell, cx) = open_sat(cx, &env, Arc::new(RefusesNegativeAxis));

    apply_sma(cx, &shell, "-1");
    wait_until(cx, |cx| {
        panel_field(cx, &shell, "SMA")
            .and_then(|(_, error)| error)
            .is_some()
    });

    let (value, error) = panel_field(cx, &shell, "SMA").expect("the SMA field");
    assert_eq!(value, "-1", "the typed text stays");
    assert_eq!(
        error.as_deref(),
        Some(
            "The value of \"-1\" for field \"SMA\" on object \"Sat\" is not an allowed value. \
The allowed values are: [Real Number > 0]"
        )
    );
    assert_eq!(file_text(&env), MISSION, "the file must not change");
    assert_eq!(editor_text(cx, &shell), MISSION);
    cx.update(|window, _| {
        assert_eq!(window.find("sb-sync").label(), Some("Form modified"));
    });
}

#[gpui_kit::test]
fn a_value_the_engine_takes_is_written_without_a_note(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-engine-takes");
    let (shell, cx) = open_sat(cx, &env, Arc::new(CleanChecker));

    apply_sma(cx, &shell, "8000");
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 8000;"));
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    let note = cx.update(|_, cx| shell.read(cx).resource_book.write_note.clone());
    assert_eq!(note, None);
}

#[gpui_kit::test]
fn a_value_that_could_not_be_checked_is_written_with_a_note(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-unchecked");
    let (shell, cx) = open_sat(cx, &env, Arc::new(NoVerdict));

    apply_sma(cx, &shell, "8000");
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 8000;"));

    let note = cx.update(|_, cx| shell.read(cx).resource_book.write_note.clone());
    let (resource, note) = note.expect("a note");
    assert_eq!(resource, "Sat");
    assert!(
        note.starts_with("Written without an engine check."),
        "{note}"
    );
}

#[gpui_kit::test]
fn a_quoted_value_is_edited_bare_and_written_in_quotes(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-quoted");
    let mission =
        "Create ReportFile Report1;\nReport1.Filename = 'a.txt';\nBeginMissionSequence;\n";
    fs::write(&env.mission_a, mission).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let mut config = env.config(env.mission_a.clone(), launcher);
    config.run_checker = Some(Arc::new(CleanChecker));
    let (shell, cx) = open_window(cx, config);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Report1");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Report1");
    let (value, _) = panel_field(cx, &shell, "Filename").expect("the file name");
    assert_eq!(value, "a.txt");

    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("Filename").expect("file name");
            panel.set_field_text(index, "b.txt", cx);
            panel.apply(cx);
        });
    });
    wait_until(cx, |_| {
        file_text(&env).contains("Report1.Filename = 'b.txt';")
    });
    wait_until(cx, |cx| {
        panel_field(cx, &shell, "Filename").is_some_and(|(value, _)| value == "b.txt")
    });
}
