//! Window tests of an MCP client's run while an Apply is in progress: it waits, then starts or
//! shows its card, and a client cancel or a closed window starts nothing.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use ui::components::ApprovalDecision;

use crate::agent_controls_window_tests::hold_apply;
use crate::agent_window_support::{approval_card, decide};
use crate::mcp_run_window_tests::{open_socket_window, run_start_call, set_auto_mode};
use crate::mcp_window_tests::{Client, TempFolder, is_tool_error};
use crate::mcp_wiring::mcp_card_id;
use crate::run_test_support::{FakePlan, ScriptedLauncher, pump_until, settle};
use crate::shell::MainWindow;

fn told_to_wait(this: &MainWindow) -> bool {
    this.notice()
        .is_some_and(|text| text.contains("The MCP client's run is checked when it ends"))
}

/// Pumps for longer than several looks of the wait.
fn pump_a_while(cx: &mut VisualTestContext) {
    for _ in 0..10 {
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
        settle(cx);
    }
}

/// A client that sends `run_start` with request id 100 and reads no reply.
fn send_run_start(folder: &TempFolder) -> Client {
    let mut client = Client::connect(&folder.0);
    client.initialize();
    client.send(&json!({
        "jsonrpc": "2.0",
        "id": 100,
        "method": "tools/call",
        "params": {"name": "run_start", "arguments": {"path": "Alpha.script"}}
    }));
    client
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    folder: &TempFolder,
    launcher: &Arc<ScriptedLauncher>,
) -> (
    crate::run_test_support::LiveEnv,
    Entity<MainWindow>,
    &'a mut VisualTestContext,
) {
    open_socket_window(cx, label, folder, None, Arc::clone(launcher))
}

#[gpui_kit::test]
fn an_mcp_run_with_no_card_waits_for_the_apply(cx: &mut TestAppContext) {
    let folder = TempFolder::new("hold-auto");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_env, shell, cx) = open(cx, "mcp-hold-auto", &folder, &launcher);
    set_auto_mode(&shell, cx);
    hold_apply(&shell, cx, true);
    let call = run_start_call(&folder);
    pump_until(cx, &shell, told_to_wait);
    pump_a_while(cx);
    assert_eq!(launcher.launches(), 0, "the run waits for the Apply");

    hold_apply(&shell, cx, false);
    pump_until(cx, &shell, |_| launcher.launches() == 1);
    pump_until(cx, &shell, |_| call.is_finished());
    assert!(!is_tool_error(&call.join().expect("client thread")));
}

#[gpui_kit::test]
fn an_mcp_card_for_a_run_appears_after_the_apply(cx: &mut TestAppContext) {
    let folder = TempFolder::new("hold-ask");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_env, shell, cx) = open(cx, "mcp-hold-ask", &folder, &launcher);
    // In ask mode a run whose check is clean is an edit, so it asks.
    hold_apply(&shell, cx, true);
    let _call = run_start_call(&folder);
    pump_until(cx, &shell, told_to_wait);
    pump_a_while(cx);
    cx.update(|_, cx| assert_eq!(mcp_card_id(shell.read(cx)), None, "no card yet"));

    hold_apply(&shell, cx, false);
    pump_until(cx, &shell, |this| {
        mcp_card_id(this).is_some() && approval_card(this).is_some()
    });
    assert_eq!(launcher.launches(), 0, "the card still asks");

    // A second Apply begins while the card is open: Allow waits for it too.
    let id = cx.update(|_, cx| approval_card(shell.read(cx)).expect("card").id);
    hold_apply(&shell, cx, true);
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_a_while(cx);
    cx.update(|_, cx| assert_eq!(mcp_card_id(shell.read(cx)), Some(id.clone())));
    assert_eq!(launcher.launches(), 0);
    hold_apply(&shell, cx, false);
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |_| launcher.launches() == 1);
}

#[gpui_kit::test]
fn a_cancelled_mcp_run_does_not_start_when_the_apply_ends(cx: &mut TestAppContext) {
    let folder = TempFolder::new("hold-cancel");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_env, shell, cx) = open(cx, "mcp-hold-cancel", &folder, &launcher);
    set_auto_mode(&shell, cx);
    hold_apply(&shell, cx, true);
    let mut client = send_run_start(&folder);
    pump_until(cx, &shell, told_to_wait);

    client.send(&json!({
        "jsonrpc": "2.0",
        "method": "notifications/cancelled",
        "params": {"requestId": 100}
    }));
    // The reply to a later request shows the server has read the cancel.
    client.call("tools/list", json!({}));
    pump_a_while(cx);
    hold_apply(&shell, cx, false);
    pump_a_while(cx);
    assert_eq!(launcher.launches(), 0);
}

#[gpui_kit::test]
fn an_mcp_run_held_when_the_window_closes_does_not_start(cx: &mut TestAppContext) {
    let folder = TempFolder::new("hold-close");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_env, shell, cx) = open(cx, "mcp-hold-close", &folder, &launcher);
    set_auto_mode(&shell, cx);
    hold_apply(&shell, cx, true);
    let _client = send_run_start(&folder);
    pump_until(cx, &shell, told_to_wait);

    cx.update(|_, cx| shell.update(cx, |this, cx| this.agent_on_quit(cx)));
    pump_a_while(cx);
    hold_apply(&shell, cx, false);
    pump_a_while(cx);
    assert_eq!(launcher.launches(), 0);
}
