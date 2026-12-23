//! Regression tests for script loading, quit recovery, and prompt coordination.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::{TestAppContext, VisualTestContext};

use crate::run_config::RunAppConfig;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_pane::{PaneState, SaveIntent, clear_recovery, recovery_path, save_recovery};

const ORIGINAL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";
const NEWER: &str = "Create Spacecraft Newer;\nBeginMissionSequence;\n";

fn canonical_audit(mut config: RunAppConfig) -> RunAppConfig {
    let audit = config.audit_path.as_ref().expect("audit path");
    let parent = fs::canonicalize(audit.parent().expect("audit folder")).expect("canonical folder");
    config.audit_path = Ok(parent.join("audit.jsonl"));
    config
}

fn wait_until(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if ready(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "script did not settle");
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn editor_text(
    cx: &mut VisualTestContext,
    shell: &gpui_kit::Entity<crate::shell::MainWindow>,
) -> String {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

fn recovery_file(config: &RunAppConfig, mission: &std::path::Path) -> std::path::PathBuf {
    recovery_path(config.audit_path.as_ref().expect("audit path"), mission).expect("recovery path")
}

#[gpui_kit::test]
fn loading_script_is_read_only_and_cannot_start_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("loading-gate");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let source = pane.read(cx).source().expect("source");
        pane.update(cx, |pane, cx| pane.open(source, window, cx));
        let editor = pane.read(cx).editor().clone();
        assert_eq!(pane.read(cx).state(), &PaneState::Loading);
        assert!(editor.read(cx).text_widget_read_only(cx));
        shell.update(cx, |shell, cx| shell.start_run(cx));
    });
    assert_eq!(launcher.launches(), 0);
}

#[gpui_kit::test]
fn pending_mission_render_blocks_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pending-run");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let source = pane.read(cx).source().expect("source");
        pane.update(cx, |pane, cx| pane.request_open(Some(source), cx));
        shell.update(cx, |shell, cx| shell.start_run(cx));
    });
    assert_eq!(launcher.launches(), 0);
}

#[gpui_kit::test]
fn second_open_request_does_not_replace_first_prompt(cx: &mut TestAppContext) {
    let env = LiveEnv::new("prompt-overlap");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
        shell.update(cx, |shell, cx| {
            shell.request_open_mission(env.mission_b.clone(), window, cx)
        });
        shell.update(cx, |shell, cx| {
            shell.request_open_mission(env.mission_c.clone(), window, cx)
        });
    });
    assert_eq!(
        vcx.update(|_, cx| shell.read(cx).notice().map(str::to_owned))
            .as_deref(),
        Some("Answer the script prompt first.")
    );
    vcx.simulate_prompt_answer("Save");
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).mission_name() == Some("Beta.script"))
    });
    assert_eq!(fs::read_to_string(&env.mission_a).expect("saved"), EDITED);
}

#[gpui_kit::test]
fn system_quit_keeps_unsaved_text_and_next_open_offers_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("quit-recovery");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let config = canonical_audit(env.config(env.mission_a.clone(), launcher));
    let mission = fs::canonicalize(&env.mission_a).expect("canonical mission");
    let file = recovery_path(config.audit_path.as_ref().expect("audit path"), &mission)
        .expect("recovery path");
    let (shell, vcx) = open_window(cx, config);
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    let quit = cx.update(|cx| shell.update(cx, |shell, cx| shell.begin_app_quit(cx)));
    assert!(file.exists(), "quit writes recovery before returning");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !file.exists() {
        assert!(Instant::now() < deadline, "recovery was not written");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(quit);
    assert_eq!(
        fs::read_to_string(&env.mission_a).expect("mission"),
        ORIGINAL
    );
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (next, vcx) = open_window(
        cx,
        canonical_audit(env.config(env.mission_a.clone(), launcher)),
    );
    wait_until(vcx, |cx| cx.has_pending_prompt());
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| {
        cx.update(|_, cx| next.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    let text = vcx.update(|_, cx| {
        let pane = next.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    });
    assert_eq!(text, EDITED);
}

#[gpui_kit::test]
fn quit_recovery_falls_back_when_the_normal_folder_is_unwritable(cx: &mut TestAppContext) {
    let env = LiveEnv::new("quit-recovery-fallback");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let config = canonical_audit(env.config(env.mission_a.clone(), launcher));
    let mission = fs::canonicalize(&env.mission_a).expect("canonical mission");
    let file = recovery_path(config.audit_path.as_ref().expect("audit path"), &mission)
        .expect("recovery path");
    let folder = file.parent().expect("recovery folder");
    fs::write(folder, "not a folder").expect("block recovery folder");
    let fallback_folder = folder
        .parent()
        .expect("app state folder")
        .join("recovery-fallback");
    let fallback = fallback_folder.join(file.file_name().expect("recovery file name"));
    let (shell, vcx) = open_window(cx, config);
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    let quit = cx.update(|cx| shell.update(cx, |shell, cx| shell.begin_app_quit(cx)));
    drop(quit);
    assert!(fallback.exists(), "quit writes fallback recovery");
    assert_eq!(
        fs::metadata(&fallback_folder)
            .expect("fallback folder metadata")
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&fallback)
            .expect("fallback file metadata")
            .permissions()
            .mode()
            & 0o777,
        0o600
    );

    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (next, vcx) = open_window(
        cx,
        canonical_audit(env.config(env.mission_a.clone(), launcher)),
    );
    wait_until(vcx, |cx| cx.has_pending_prompt());
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| editor_text(cx, &next) == EDITED);
}

#[gpui_kit::test]
fn newer_fallback_is_offered_over_readable_old_recovery(cx: &mut TestAppContext) {
    let env = LiveEnv::new("newer-fallback");
    let config = canonical_audit(env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    ));
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    save_recovery(&path, &mission, EDITED).expect("old recovery");
    let folder = path.parent().expect("recovery folder");
    fs::set_permissions(folder, fs::Permissions::from_mode(0o500))
        .expect("make primary recovery read-only");
    save_recovery(&path, &mission, NEWER).expect("new fallback recovery");
    let old: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("old recovery remains"))
            .expect("old recovery json");
    assert_eq!(
        old.get("text").and_then(serde_json::Value::as_str),
        Some(EDITED)
    );

    let (shell, vcx) = open_window(cx, config);
    wait_until(vcx, |cx| cx.has_pending_prompt());
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| editor_text(cx, &shell) == NEWER);
}

#[gpui_kit::test]
fn primary_save_wins_over_future_fallback_and_failed_cleanup(cx: &mut TestAppContext) {
    let env = LiveEnv::new("future-fallback");
    let config = canonical_audit(env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    ));
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    save_recovery(&path, &mission, ORIGINAL).expect("old primary");
    let folder = path.parent().expect("recovery folder");
    fs::set_permissions(folder, fs::Permissions::from_mode(0o500)).expect("block primary write");
    save_recovery(&path, &mission, NEWER).expect("fallback recovery");
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).expect("restore primary write");
    let fallback = folder
        .parent()
        .expect("state folder")
        .join("recovery-fallback")
        .join(path.file_name().expect("recovery name"));
    fs::OpenOptions::new()
        .write(true)
        .open(&fallback)
        .expect("fallback file")
        .set_times(
            fs::FileTimes::new().set_modified(SystemTime::now() + Duration::from_secs(86400)),
        )
        .expect("set future time");
    fs::set_permissions(
        fallback.parent().expect("fallback folder"),
        fs::Permissions::from_mode(0o500),
    )
    .expect("block fallback removal");
    assert!(save_recovery(&path, &mission, EDITED).is_err());
    assert!(fallback.exists(), "old fallback remains after failed clear");

    let (shell, vcx) = open_window(cx, config);
    wait_until(vcx, |cx| cx.has_pending_prompt());
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| editor_text(cx, &shell) == EDITED);
    fs::set_permissions(
        fallback.parent().expect("fallback folder"),
        fs::Permissions::from_mode(0o700),
    )
    .expect("restore fallback write");
    save_recovery(&path, &mission, EDITED).expect("clear old fallback");
    assert!(!fallback.exists());
}

#[test]
fn clear_reports_primary_failure_when_fallback_is_missing() {
    let env = LiveEnv::new("clear-primary-failure");
    let config = env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    fs::create_dir(path.parent().expect("recovery folder")).expect("recovery folder");
    std::os::unix::fs::symlink(&env.mission_a, &path).expect("linked recovery file");
    assert!(clear_recovery(&path).is_err());
    assert!(fs::symlink_metadata(&path).is_ok(), "linked file remains");
}

#[test]
fn recovery_refuses_a_link_in_its_private_folder() {
    let env = LiveEnv::new("recovery-link");
    let audit = canonical_audit(env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    ))
    .audit_path
    .expect("path");
    let mission = fs::canonicalize(&env.mission_a).expect("canonical mission");
    let path = recovery_path(&audit, &mission).expect("path");
    std::os::unix::fs::symlink(
        env.mission_a.parent().expect("workspace"),
        path.parent().expect("recovery folder"),
    )
    .expect("link");
    assert!(crate::script_pane::save_recovery(&path, &mission, EDITED).is_ok());
    assert_eq!(
        fs::read_to_string(&env.mission_a).expect("mission"),
        app_core::actions::MINIMAL_MISSION_SCRIPT
    );
}

#[test]
fn failed_recovery_rename_removes_temporary_file() {
    let env = LiveEnv::new("recovery-temp-cleanup");
    let config = env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    let folder = path.parent().expect("folder");
    fs::create_dir(folder).expect("folder");
    std::os::unix::fs::symlink(&env.mission_a, &path).expect("linked recovery file");
    assert!(save_recovery(&path, &mission, EDITED).is_ok());
    let entries: Vec<_> = fs::read_dir(folder).expect("entries").collect();
    assert_eq!(entries.len(), 1, "failed write leaves no temporary file");
    assert_eq!(
        fs::read_to_string(&env.mission_a).expect("mission"),
        app_core::actions::MINIMAL_MISSION_SCRIPT
    );
}

#[gpui_kit::test]
fn bad_recovery_warns_but_mission_stays_editable(cx: &mut TestAppContext) {
    let env = LiveEnv::new("bad-recovery");
    let config = env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    fs::create_dir(path.parent().expect("folder")).expect("folder");
    fs::write(&path, "{bad json").expect("bad recovery");
    let (shell, vcx) = open_window(cx, config);
    assert!(vcx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready));
    assert_eq!(
        editor_text(vcx, &shell),
        app_core::actions::MINIMAL_MISSION_SCRIPT
    );
    assert!(vcx.update(|_, cx| shell.read(cx).script_pane.read(cx).save_error().is_some()));
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        assert!(!editor.read(cx).text_widget_read_only(cx));
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    assert_eq!(editor_text(vcx, &shell), EDITED);
    assert!(
        path.exists(),
        "bad recovery remains available for inspection"
    );
}

#[gpui_kit::test]
fn restore_keeps_recovery_until_save_then_clears_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("restore-save-clear");
    let config = env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    save_recovery(&path, &mission, EDITED).expect("seed recovery");
    let (shell, vcx) = open_window(cx, config);
    assert!(vcx.has_pending_prompt());
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| editor_text(cx, &shell) == EDITED);
    assert!(path.exists(), "restore is still only in memory");
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        pane.update(cx, |pane, cx| pane.save(SaveIntent::Save, window, cx));
    });
    wait_until(vcx, |_| !path.exists());
    assert_eq!(fs::read_to_string(&env.mission_a).expect("mission"), EDITED);
}

#[gpui_kit::test]
fn discard_clears_recovery_before_switching_missions(cx: &mut TestAppContext) {
    let env = LiveEnv::new("discard-clear");
    let config = env.config(
        env.mission_a.clone(),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mission = fs::canonicalize(&env.mission_a).expect("mission");
    let path = recovery_file(&config, &mission);
    save_recovery(&path, &mission, EDITED).expect("seed recovery");
    let (shell, vcx) = open_window(cx, config);
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| editor_text(cx, &shell) == EDITED);
    vcx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.request_open_mission(env.mission_b.clone(), window, cx)
        });
    });
    vcx.simulate_prompt_answer("Discard");
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).mission_name() == Some("Beta.script"))
    });
    assert!(!path.exists());
}

#[gpui_kit::test]
fn pending_open_survives_dirty_render_until_discard(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pending-dirty");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let (shell, vcx) = open_window(
        cx,
        env.config(
            env.mission_a.clone(),
            ScriptedLauncher::new(FakePlan::Complete),
        ),
    );
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
        let source = pane.read(cx).source().expect("source");
        pane.update(cx, |pane, cx| pane.request_open(Some(source), cx));
    });
    settle(vcx);
    fs::write(&env.mission_a, NEWER).expect("new disk text");
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        pane.update(cx, |pane, cx| {
            pane.discard_edits(window, cx);
        });
    });
    wait_until(vcx, |cx| editor_text(cx, &shell) == NEWER);
}

#[gpui_kit::test]
fn unsynchronized_discard_uses_newest_disk_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("unsync-discard");
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let (shell, vcx) = open_window(
        cx,
        env.config(
            env.mission_a.clone(),
            ScriptedLauncher::new(FakePlan::Complete),
        ),
    );
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    fs::write(&env.mission_a, NEWER).expect("external write");
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Unsynchronized)
    });
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        pane.update(cx, |pane, cx| {
            pane.discard_edits(window, cx);
        });
    });
    assert_eq!(editor_text(vcx, &shell), NEWER);
    assert!(vcx.update(|_, cx| !shell.read(cx).script_pane.read(cx).is_dirty(cx)));
}
