//! Window tests for the Script tab's open files: each file keeps its own unsaved text, closing
//! and opening a mission ask first, and quit and recovery cover a file that is not shown.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::run_config::RunAppConfig;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_gate::AfterConfirm;
use crate::script_pane::ScriptPane;
use crate::shell::MainWindow;
use crate::workspace_actions::TabCheckContext;

const ONE: &str = "print('one')\n";
const TWO: &str = "print('two')\n";
const THREE: &str = "print('three')\n";

fn folder_a(env: &LiveEnv) -> PathBuf {
    env.mission_a.parent().expect("alpha folder").to_path_buf()
}

fn mission_config(env: &LiveEnv) -> RunAppConfig {
    env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    )
}

fn canonical_audit(mut config: RunAppConfig) -> RunAppConfig {
    let audit = config.audit_path.as_ref().expect("audit path");
    let parent = fs::canonicalize(audit.parent().expect("audit folder")).expect("canonical folder");
    config.audit_path = Ok(parent.join("audit.jsonl"));
    config
}

fn open_listed(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, rel: &str) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_listed_file(rel.to_owned(), window, cx)
        });
    });
    settle(cx);
}

/// The open pane at `index` in the tab row. Index 0 is the mission's script.
fn pane_at(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    index: usize,
) -> Entity<ScriptPane> {
    cx.update(|_, cx| shell.read(cx).script_panes()[index].clone())
}

fn text_of(cx: &mut VisualTestContext, pane: &Entity<ScriptPane>) -> String {
    cx.update(|_, cx| {
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

fn set_text(cx: &mut VisualTestContext, pane: &Entity<ScriptPane>, text: &str) {
    cx.update(|window, cx| {
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    });
    settle(cx);
}

fn show(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, index: usize) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| this.show_script_tab(index, cx));
    });
    settle(cx);
}

fn tab_count(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> usize {
    cx.update(|_, cx| shell.read(cx).script_files.len())
}

fn mission_name(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Option<String> {
    cx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned))
}

fn shows_mission(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> bool {
    cx.update(|_, cx| shell.read(cx).shown_is_mission())
}

fn wait_until(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if ready(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "the script tab did not settle");
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui_kit::test]
fn two_open_files_keep_their_own_text_while_switching(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-switch");
    let dir = folder_a(&env);
    fs::write(dir.join("helper.py"), ONE).expect("write helper");
    fs::write(dir.join("other.py"), "print('other')\n").expect("write other");
    let (shell, cx) = open_window(cx, mission_config(&env));
    settle(cx);

    open_listed(cx, &shell, "helper.py");
    let helper = pane_at(cx, &shell, 1);
    set_text(cx, &helper, TWO);
    open_listed(cx, &shell, "other.py");
    let other = pane_at(cx, &shell, 2);
    set_text(cx, &other, THREE);

    show(cx, &shell, 1);
    assert_eq!(
        text_of(cx, &helper),
        TWO,
        "the helper keeps its unsaved text"
    );
    show(cx, &shell, 2);
    assert_eq!(
        text_of(cx, &other),
        THREE,
        "the other file keeps its unsaved text"
    );
    show(cx, &shell, 0);
    assert!(!cx.has_pending_prompt(), "switching never prompts");
    assert_eq!(
        tab_count(cx, &shell),
        2,
        "the mission and two files are open"
    );
    assert_eq!(text_of(cx, &helper), TWO, "the helper still holds its text");
}

#[gpui_kit::test]
fn closing_an_unsaved_file_asks_and_cancel_keeps_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-close");
    fs::write(folder_a(&env).join("helper.py"), ONE).expect("write helper");
    let (shell, cx) = open_window(cx, mission_config(&env));
    settle(cx);
    open_listed(cx, &shell, "helper.py");
    let helper = pane_at(cx, &shell, 1);
    set_text(cx, &helper, TWO);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.close_script_file(window, cx));
    });
    settle(cx);
    assert!(
        cx.has_pending_prompt(),
        "the window asks before it closes the tab"
    );
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert_eq!(tab_count(cx, &shell), 1, "Cancel keeps the tab open");
    assert_eq!(text_of(cx, &helper), TWO, "Cancel keeps the text");
}

#[gpui_kit::test]
fn discard_closes_an_unsaved_file_and_leaves_the_disk_alone(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-discard");
    let file = folder_a(&env).join("helper.py");
    fs::write(&file, ONE).expect("write helper");
    let (shell, cx) = open_window(cx, mission_config(&env));
    settle(cx);
    open_listed(cx, &shell, "helper.py");
    let helper = pane_at(cx, &shell, 1);
    set_text(cx, &helper, TWO);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.close_script_file(window, cx));
    });
    settle(cx);
    assert!(
        cx.has_pending_prompt(),
        "the window asks before it closes the tab"
    );
    cx.simulate_prompt_answer("Discard");
    wait_until(cx, |cx| tab_count(cx, &shell) == 0);
    assert_eq!(
        fs::read_to_string(&file).expect("helper"),
        ONE,
        "disk is unchanged"
    );
}

#[gpui_kit::test]
fn quit_asks_about_and_recovers_a_file_that_is_not_shown(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-quit");
    let file = folder_a(&env).join("helper.py");
    fs::write(&file, ONE).expect("write helper");
    let new_config = || canonical_audit(mission_config(&env));

    let (shell, vcx) = open_window(cx, new_config());
    settle(vcx);
    open_listed(vcx, &shell, "helper.py");
    let helper = pane_at(vcx, &shell, 1);
    set_text(vcx, &helper, TWO);
    show(vcx, &shell, 0);
    assert!(
        shows_mission(vcx, &shell),
        "the mission is shown, the file is hidden"
    );

    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.request_quit(window, cx));
    });
    settle(vcx);
    assert!(vcx.has_pending_prompt(), "quit asks about the hidden file");
    vcx.simulate_prompt_answer("Cancel");
    settle(vcx);

    let recovery = vcx
        .update(|_, cx| {
            helper
                .read(cx)
                .source()
                .and_then(|source| source.recovery_file)
        })
        .expect("the hidden file has a recovery file");
    let quit = cx.update(|cx| shell.update(cx, |shell, cx| shell.begin_app_quit(cx)));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !recovery.exists() {
        assert!(
            Instant::now() < deadline,
            "recovery for the hidden file was not written"
        );
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(quit);
    assert_eq!(
        fs::read_to_string(&file).expect("helper"),
        ONE,
        "disk is unchanged"
    );
}

#[gpui_kit::test]
fn opening_another_mission_asks_about_an_unsaved_file(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-mission");
    fs::write(folder_a(&env).join("helper.py"), ONE).expect("write helper");
    let (shell, cx) = open_window(cx, mission_config(&env));
    settle(cx);
    open_listed(cx, &shell, "helper.py");
    let helper = pane_at(cx, &shell, 1);
    set_text(cx, &helper, TWO);
    show(cx, &shell, 0);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.request_open_mission(env.mission_b.clone(), window, cx)
        });
    });
    settle(cx);
    assert!(
        cx.has_pending_prompt(),
        "the window asks before the mission changes"
    );
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert_eq!(
        mission_name(cx, &shell).as_deref(),
        Some("Alpha.script"),
        "mission kept"
    );
    assert_eq!(text_of(cx, &helper), TWO, "the unsaved file keeps its text");
}

#[gpui_kit::test]
fn edit_opens_a_script_in_a_tab_and_keeps_the_mission(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-edit");
    fs::write(
        folder_a(&env).join("Extra.script"),
        "Create Spacecraft Sat;\n",
    )
    .expect("write script");
    let (shell, cx) = open_window(cx, mission_config(&env));
    settle(cx);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.edit_listed_file("Extra.script".to_owned(), window, cx)
        });
    });
    settle(cx);

    assert_eq!(tab_count(cx, &shell), 1, "the script opened in its own tab");
    let path = cx.update(|_, cx| {
        shell
            .read(cx)
            .script_pane
            .read(cx)
            .source()
            .map(|source| source.path)
    });
    assert_eq!(
        path.as_deref(),
        Some("Extra.script"),
        "the edited file is shown"
    );
    assert_eq!(
        mission_name(cx, &shell).as_deref(),
        Some("Alpha.script"),
        "mission kept"
    );
}

#[gpui_kit::test]
fn stale_checked_file_reply_cannot_open_in_the_next_mission(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-stale-check");
    let file = folder_a(&env).join("helper.py");
    fs::write(&file, ONE).expect("helper");
    let (shell, vcx) = open_window(cx, mission_config(&env));
    settle(vcx);
    let (workspace, mission, epoch) = vcx.update(|_, cx| {
        let shell = shell.read(cx);
        let runner = shell.runner.as_ref().expect("runner");
        (
            shell.mission_workspace().expect("workspace"),
            runner.mission_file_path().expect("mission"),
            runner.generation,
        )
    });
    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.request_open_mission(env.mission_b.clone(), window, cx)
        })
    });
    wait_until(vcx, |cx| {
        mission_name(cx, &shell).as_deref() == Some("Beta.script")
    });
    let check = TabCheckContext {
        workspace,
        mission: Some(mission),
        epoch: Some(epoch),
    };
    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.finish_tab_check(&check, Ok((file, "helper.py".into())), window, cx);
        })
    });
    assert_eq!(tab_count(vcx, &shell), 0);
}

#[gpui_kit::test]
fn mission_file_refresh_keeps_clean_secondary_tabs(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-refresh");
    fs::write(folder_a(&env).join("helper.py"), ONE).expect("helper");
    let (shell, vcx) = open_window(cx, mission_config(&env));
    settle(vcx);
    open_listed(vcx, &shell, "helper.py");
    vcx.update(|_, cx| shell.update(cx, |this, cx| this.script_mission_changed(cx)));
    settle(vcx);
    assert_eq!(tab_count(vcx, &shell), 1);
    assert!(!shows_mission(vcx, &shell), "the clean file stays shown");
}

#[gpui_kit::test]
fn unrelated_save_completion_keeps_the_prompt_action_pending(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-save-owner");
    fs::write(folder_a(&env).join("helper.py"), ONE).expect("helper");
    let (shell, vcx) = open_window(cx, mission_config(&env));
    settle(vcx);
    open_listed(vcx, &shell, "helper.py");
    let helper = pane_at(vcx, &shell, 1);
    set_text(vcx, &helper, TWO);
    vcx.update(|_, cx| {
        shell.update(cx, |this, _| {
            this.script_after_save =
                Some(AfterConfirm::CloseFile(folder_a(&env).join("helper.py")));
            this.script_after_save_pane = Some(helper.clone());
        })
    });
    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let mission = this.mission_pane.clone();
            this.on_script_save_finished(&mission, true, window, cx);
        })
    });
    let pending = vcx.update(|_, cx| shell.read(cx).script_after_save.is_some());
    assert!(pending, "another pane's save cannot consume the close");
    assert_eq!(tab_count(vcx, &shell), 1, "the file waits for its own save");
}

#[gpui_kit::test]
fn hidden_file_recovery_is_offered_when_mission_opens_again(cx: &mut TestAppContext) {
    let env = LiveEnv::new("script-tabs-reopen-hidden");
    fs::write(folder_a(&env).join("helper.py"), ONE).expect("helper");
    let config = || canonical_audit(mission_config(&env));
    let (shell, recovery) = {
        let (shell, vcx) = open_window(cx, config());
        settle(vcx);
        open_listed(vcx, &shell, "helper.py");
        let helper = pane_at(vcx, &shell, 1);
        set_text(vcx, &helper, TWO);
        show(vcx, &shell, 0);
        let recovery = vcx
            .update(|_, cx| {
                helper
                    .read(cx)
                    .source()
                    .and_then(|source| source.recovery_file)
            })
            .expect("recovery path");
        (shell, recovery)
    };
    let quit = cx.update(|cx| shell.update(cx, |this, cx| this.begin_app_quit(cx)));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !recovery.exists() {
        assert!(Instant::now() < deadline, "recovery was not written");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
    }
    drop(quit);
    let (next, vcx) = open_window(cx, config());
    wait_until(vcx, |cx| {
        tab_count(cx, &next) == 1 && cx.has_pending_prompt()
    });
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| {
        let pane = pane_at(cx, &next, 1);
        text_of(cx, &pane) == TWO
    });
}
