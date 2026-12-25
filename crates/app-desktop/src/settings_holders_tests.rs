//! Window tests of the Settings screen's effects on the rest of the window: a plugin switch
//! keeps every holder of the session with the user's choices, the switches wait for the agent and
//! approvals, a delete keeps a waiting card, and the mode and the settings file are kept safely.
//! A real MCP socket in a temp folder, a raw MCP client, no provider and no network.

use std::fs;
use std::sync::Arc;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use ui::components::{AgentPanelEvent, ApprovalDecision, ApprovalState, PermissionMode};

use crate::agent_window_support::{approval_card, decide, edit_script};
use crate::mcp_window_tests::{Client, TempFolder, edit_call, open_with_socket};
use crate::mcp_wiring::mcp_card_id;
use crate::panels::settings_overlay::SettingsScreen;
use crate::run_test_support::{pump_until, settle};
use crate::settings_dialog_tests::open_main_window;
use crate::shell::MainWindow;
use crate::ui_settings::NewChatMode;

/// A plugin name no engine has, so the process-wide choice changes no other test's run.
const PLUGIN: &str = "libNoSuchPluginForTests";

fn pick_mode(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, mode: PermissionMode) {
    shell.update(cx, |this, cx| {
        this.on_agent_panel_event(&AgentPanelEvent::ModeChanged { mode }, cx);
    });
    settle(cx);
}

fn switch_plugin(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, on: bool) {
    shell.update(cx, |this, cx| this.set_plugin_enabled(PLUGIN, on, cx));
    pump_until(cx, shell, |this| {
        this.runner().is_some_and(|runner| runner.op_task.is_none())
    });
}

#[gpui_kit::test]
fn a_mode_picked_after_a_plugin_switch_reaches_the_mcp_client(cx: &mut TestAppContext) {
    let folder = TempFolder::new("holders-mode");
    let (env, shell, cx) = open_with_socket(cx, "holders-mode", &folder.0);
    pick_mode(&shell, cx, PermissionMode::Bypass);
    let held = shell.update(cx, |this, _| this.open_mission_session().expect("session"));

    switch_plugin(&shell, cx, false);
    let now = shell.update(cx, |this, _| this.open_mission_session().expect("session"));
    pick_mode(&shell, cx, PermissionMode::Ask);

    // With the user back on Ask, the client's edit must wait for a card.
    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    assert!(!edit_script(&env).contains("Sat2;"), "not written yet");
    assert!(Arc::ptr_eq(&held, &now), "one session before and after");

    let id = cx
        .update(|_, app| mcp_card_id(shell.read(app)))
        .expect("card");
    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    let _ = call.join();
    switch_plugin(&shell, cx, true);
}

#[gpui_kit::test]
fn the_switches_are_blocked_while_the_agent_works_or_an_approval_waits(cx: &mut TestAppContext) {
    let folder = TempFolder::new("holders-block");
    let (_env, shell, cx) = open_with_socket(cx, "holders-block", &folder.0);
    let blocked =
        |cx: &mut VisualTestContext| cx.update(|_, app| shell.read(app).gmat_choice_blocked());
    assert!(!blocked(cx));

    shell.update(cx, |this, _| this.agent.begin_turn("hello"));
    assert!(blocked(cx), "an agent turn is open");
    shell.update(cx, |this, _| this.agent.clear());
    assert!(!blocked(cx));

    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    assert!(blocked(cx), "an approval is waiting");
    let id = cx
        .update(|_, app| mcp_card_id(shell.read(app)))
        .expect("card");
    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    let _ = call.join();
}

#[gpui_kit::test]
fn a_delete_keeps_a_waiting_mcp_card_on_screen(cx: &mut TestAppContext) {
    let folder = TempFolder::new("holders-delete");
    let (_env, shell, cx) = open_with_socket(cx, "holders-delete", &folder.0);
    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| {
        approval_card(this).is_some() && mcp_card_id(this).is_some()
    });
    let id = cx
        .update(|_, app| mcp_card_id(shell.read(app)))
        .expect("card");

    shell.update_in(cx, |this, window, cx| this.delete_data(window, cx));
    pump_until(cx, &shell, |this| this.settings.data.note.is_some());
    pump_until(cx, &shell, |this| approval_card(this).is_some());
    cx.update(|_, app| {
        let this = shell.read(app);
        assert_eq!(mcp_card_id(this).as_deref(), Some(id.as_str()));
        let card = approval_card(this).expect("card");
        assert_eq!(card.state, ApprovalState::Pending, "still answerable");
    });

    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    let _ = call.join();
}

#[gpui_kit::test]
fn a_new_mission_starts_in_ask_when_new_chats_are_set_to_ask(cx: &mut TestAppContext) {
    let folder = TempFolder::new("holders-newchat");
    let (env, shell, cx) = open_with_socket(cx, "holders-newchat", &folder.0);
    shell.update(cx, |this, _| {
        this.settings.prefs.new_chat_mode = NewChatMode::Ask;
    });
    pick_mode(&shell, cx, PermissionMode::Bypass);
    let picked = cx.update(|_, app| shell.read(app).agent.mode);
    assert_eq!(picked, PermissionMode::Bypass);

    let other = env.mission_b.clone();
    shell.update(cx, |this, cx| this.open_mission(other, cx));
    pump_until(cx, &shell, |this| {
        this.agent.mode == PermissionMode::Ask
            && this.runner().is_some_and(|runner| runner.op_task.is_none())
    });
    let session = shell.update(cx, |this, _| this.open_mission_session().expect("session"));
    pump_until(cx, &shell, |_| {
        session.mode().ok() == Some(app_core::permissions::PermissionMode::Ask)
    });
}

#[gpui_kit::test]
fn turning_bypass_off_with_no_mission_is_saved(cx: &mut TestAppContext) {
    let folder = TempFolder::new("holders-mode-file");
    let path = folder.0.join("permission-mode.json");
    let bypass = app_core::permissions::PermissionMode::Bypass;
    app_core::mode_store::save(&path, bypass).expect("save");
    let (shell, cx) = open_main_window(cx);
    shell.update(cx, |this, cx| {
        this.settings.mode_file = Some(path.clone());
        this.choose_permission_mode(PermissionMode::Ask, cx);
    });
    settle(cx);
    assert_eq!(
        app_core::mode_store::load(&path),
        app_core::permissions::PermissionMode::Ask
    );
}

#[test]
fn a_broken_settings_file_is_reported_and_starts_careful() {
    let folder = TempFolder::new("holders-broken");
    fs::create_dir_all(&folder.0).expect("folder");
    let path = folder.0.join("ui-settings.json");

    let missing = SettingsScreen::load_from(Some(&path));
    assert_eq!(missing.file_problem, None);
    assert!(missing.prefs.check_updates);
    assert_eq!(missing.prefs.new_chat_mode, NewChatMode::Keep);

    fs::write(&path, "[]").expect("write");
    let broken = SettingsScreen::load_from(Some(&path));
    let problem = broken.file_problem.expect("the page says so");
    assert!(problem.contains("no update check"), "{problem}");
    assert!(!broken.prefs.check_updates);
    assert_eq!(broken.prefs.new_chat_mode, NewChatMode::Ask);
}
