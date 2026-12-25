//! What may happen while an Apply is in progress. The engine checks on a background task, which
//! the test executor runs only when it is pumped, so whatever a test does right after `apply`
//! happens during the check.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use app_core::run_check::{CleanChecker, RunChecker};
use engine_client::{CheckError, LaunchConfig};
use engine_protocol::CheckResultFrame;
use gpui_kit::{Modifiers, TestAppContext};

use super::apply_checks::RefusesNegativeAxis;
use super::*;
use crate::documents::DocKind;
use crate::script_pane::{recovery_path, save_recovery};
use crate::shell_documents::MISSION_KEY;

const SMA_AND_ECC: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nSat.ECC = 0.001;\n\
Create Spacecraft Other;\nBeginMissionSequence;\n";

/// Accepts the edit, but changes the mission on disk while it looks, as another program would.
struct ChangesTheFile(PathBuf);

impl RunChecker for ChangesTheFile {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        let mut text = fs::read_to_string(&self.0).expect("mission");
        text.push_str("% changed elsewhere\n");
        fs::write(&self.0, text).expect("change the mission");
        CleanChecker.check(config, time_limit)
    }
}

fn open_sat_with<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    checker: Arc<dyn RunChecker>,
) -> (
    Entity<MainWindow>,
    &'a mut VisualTestContext,
    Arc<ScriptedLauncher>,
) {
    fs::write(&env.mission_a, SMA_AND_ECC).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let mut config = env.config(env.mission_a.clone(), Arc::clone(&launcher));
    config.run_checker = Some(checker);
    let (shell, cx) = open_window(cx, config);
    wait_for_tree(cx, &shell, 2);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    (shell, cx, launcher)
}

/// Types a new axis and presses Apply. The check has not run when this returns.
fn start_apply(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "8000", cx);
            panel.apply(cx);
        });
    });
    cx.update(|_, cx| assert!(shell.read(cx).resource_book.busy, "the check is pending"));
}

fn value(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, field: &str) -> String {
    panel_field(cx, shell, field).expect("field").0
}

#[gpui_kit::test]
fn revert_and_discard_wait_for_a_check(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-discard");
    let (shell, cx, _) = open_sat_with(cx, &env, Arc::new(CleanChecker));

    start_apply(cx, &shell);
    cx.update(|window, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| panel.revert(window, cx));
    });
    assert_eq!(value(cx, &shell, "SMA"), "8000", "Revert waits");
    select_in_tree(cx, &shell, "Other");
    assert!(!cx.has_pending_prompt(), "no Discard is offered");
    assert_eq!(panel_resource(cx, &shell), "Sat");

    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 8000;"));
}

#[gpui_kit::test]
fn typing_waits_for_a_check(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-typing");
    let (shell, cx, _) = open_sat_with(cx, &env, Arc::new(CleanChecker));

    start_apply(cx, &shell);
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("ECC").expect("ECC field");
            panel.set_field_text(index, "0.5", cx);
        });
    });
    assert_eq!(value(cx, &shell, "ECC"), "0.001", "typing waits");
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 8000;"));
}

#[gpui_kit::test]
fn a_file_changed_under_the_check_keeps_the_typed_values(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-changed");
    let checker = Arc::new(ChangesTheFile(env.mission_a.clone()));
    let (shell, cx, _) = open_sat_with(cx, &env, checker);

    start_apply(cx, &shell);
    wait_until(cx, |cx| {
        panel_field(cx, &shell, "SMA").is_some_and(|(_, error)| error.is_some())
    });
    wait_until(cx, |cx| {
        cx.update(|_, cx| !shell.read(cx).resource_book.busy)
    });
    settle(cx);

    assert_eq!(
        value(cx, &shell, "SMA"),
        "8000",
        "there is something to apply again"
    );
    let changes = cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.read(cx).form().modified_count()
    });
    assert_eq!(changes, 1);
    assert!(!file_text(&env).contains("8000"));
}

#[gpui_kit::test]
fn a_mission_reload_during_a_check_drops_the_edit_and_fills_the_tree(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-reload");
    let (shell, cx, _) = open_sat_with(cx, &env, Arc::new(CleanChecker));

    start_apply(cx, &shell);
    cx.update(|_, cx| shell.update(cx, |this, cx| this.resource_mission_changed(cx)));
    for _ in 0..5 {
        settle(cx);
    }

    assert_eq!(tree_names(cx, &shell).len(), 2, "the tree is read again");
    assert_eq!(file_text(&env), SMA_AND_ECC, "nothing is written");
    let notice = cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(!this.resource_book.busy);
        assert_eq!(this.resource_book.write_note, None);
        this.notice().map(str::to_owned)
    });
    let notice = notice.expect("a notice");
    assert!(notice.contains("Sat"), "{notice}");
}

#[gpui_kit::test]
fn another_mission_is_not_opened_during_a_check(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-open");
    let (shell, cx, _) = open_sat_with(cx, &env, Arc::new(CleanChecker));

    start_apply(cx, &shell);
    let other = env.mission_b.clone();
    cx.update(|_, cx| shell.update(cx, |this, cx| this.open_mission(other, cx)));
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 8000;"));
    settle(cx);

    assert_eq!(tree_names(cx, &shell).len(), 2);
    cx.update(|_, cx| {
        let name = shell.read(cx).mission_name().map(str::to_owned);
        let expected = env.mission_a.file_name().and_then(|name| name.to_str());
        assert_eq!(name.as_deref(), expected);
    });
}

#[gpui_kit::test]
fn a_run_waits_for_the_apply(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-run");
    let (shell, cx, launcher) = open_sat_with(cx, &env, Arc::new(CleanChecker));

    start_apply(cx, &shell);
    cx.update(|window, cx| shell.update(cx, |this, cx| this.request_run(window, cx)));
    for _ in 0..5 {
        settle(cx);
    }

    assert_eq!(launcher.launches(), 0, "the old file is not run");
    assert!(file_text(&env).contains("Sat.SMA = 8000;"));
}

#[gpui_kit::test]
fn quit_and_close_wait_for_the_apply(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-close");
    let (shell, cx, _) = open_sat_with(cx, &env, Arc::new(CleanChecker));

    start_apply(cx, &shell);
    let may_close = cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!may_close);
    cx.update(|window, cx| shell.update(cx, |this, cx| this.request_quit(window, cx)));
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 8000;"));
}

#[gpui_kit::test]
fn discarding_the_script_on_close_removes_the_recovery_file(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-recovery");
    fs::write(&env.mission_a, MISSION).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let mut config = env.config(env.mission_a.clone(), launcher);
    let audit = config.audit_path.as_ref().expect("audit path");
    let folder = fs::canonicalize(audit.parent().expect("folder")).expect("canonical folder");
    config.audit_path = Ok(folder.join("audit.jsonl"));
    let mission: PathBuf = fs::canonicalize(&env.mission_a).expect("canonical mission");
    let file = recovery_path(&folder.join("audit.jsonl"), &mission).expect("recovery path");
    save_recovery(&file, &mission, "% kept by a quit\n").expect("recovery");

    let (shell, cx) = open_window(cx, config);
    wait_until(cx, |cx| cx.has_pending_prompt());
    cx.simulate_prompt_answer("Restore");
    wait_until(cx, |cx| editor_text(cx, &shell) == "% kept by a quit\n");
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.close_doc(DocKind::Script, MISSION_KEY, window, cx);
        });
    });
    // The window's own box: "Discard changes" is its second answer.
    wait_until(cx, |cx| {
        cx.update(|window, _| window.try_find("confirm-choice-1").is_some())
    });
    let discard = cx.update(|window, _| window.find("confirm-choice-1").bounds().center());
    cx.simulate_click(discard, Modifiers::default());
    wait_until(cx, |_| !file.exists());
}

#[gpui_kit::test]
fn a_read_asked_for_during_a_refused_apply_runs_after_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("apply-hold-deferred");
    let (shell, cx, _) = open_sat_with(cx, &env, Arc::new(RefusesNegativeAxis));

    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "-1", cx);
            panel.apply(cx);
        });
    });
    let added = format!("Create Spacecraft Extra;\n{SMA_AND_ECC}");
    fs::write(&env.mission_a, added).expect("change the mission");
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            assert!(this.resource_book.busy, "the check is pending");
            this.resource_reload(Vec::new(), window, cx);
        });
    });
    wait_until(cx, |cx| tree_names(cx, &shell).len() == 3);
    wait_until(cx, |cx| {
        cx.update(|_, cx| !shell.read(cx).resource_book.panel.read(cx).is_busy())
    });
    settle(cx);

    let (value, error) = panel_field(cx, &shell, "SMA").expect("the SMA field");
    assert_eq!(value, "-1", "the typed text stays");
    assert!(error.is_some(), "and so does the reason");
}
