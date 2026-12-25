//! Window tests for the MCP socket with runs, time limits, listen failure, window close, queued
//! requests and session allowances. A real socket in a temp folder, a raw MCP client, and a
//! scripted provider or fake launcher. Nothing touches the network or the real MCP folder.

use std::fs;
use std::os::unix::net::UnixListener;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use mcp::{SOCKET_FILE_NAME, TOKEN_FILE_NAME};
use serde_json::json;
use ui::components::{
    AgentTurnState, ApprovalDecision, ApprovalState, ConversationItem, OutputTreeState,
    PermissionMode, TurnEnd,
};

use crate::agent_window_support::{
    Script, call, decide, edit_args, edit_script, open_mission_window, reply, send,
};
use crate::mcp_window_tests::{
    Client, TempFolder, WAIT, edit_call, is_tool_error, tool_call, wait_for,
};
use crate::mcp_wiring::{
    McpApprovalLimit, McpFolderOverride, START_FAILED_PREFIX, mcp_card_id, mcp_queued,
    mcp_socket_started,
};
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, pump_until, settle};
use crate::shell::MainWindow;

/// Points the socket at `folder`, opens the test mission with `provider` and `launcher`, and
/// waits until the socket listens.
pub(crate) fn open_socket_window<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    folder: &TempFolder,
    provider: Option<Arc<dyn providers::Provider>>,
    launcher: Arc<ScriptedLauncher>,
) -> (LiveEnv, Entity<MainWindow>, &'a mut VisualTestContext) {
    let path = folder.0.clone();
    cx.update(|cx| cx.set_global(McpFolderOverride(path)));
    let (env, shell, cx) = open_mission_window(cx, label, provider, launcher);
    pump_until(cx, &shell, mcp_socket_started);
    (env, shell, cx)
}

/// Switches the window to auto mode, so runs need no approval.
pub(crate) fn set_auto_mode(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(
                &ui::components::AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Auto,
                },
                cx,
            );
        });
    });
    pump_until(cx, shell, |this| this.agent.mode == PermissionMode::Auto);
}

/// True once the Messages panel holds messages for some run.
fn messages_listed(this: &MainWindow) -> bool {
    this.runner().is_some_and(|runner| {
        runner
            .message_runs
            .iter()
            .any(|run| !run.messages.is_empty())
    })
}

/// A predicate over the window that the pumped wait can call.
fn messages_listed_cx(shell: &Entity<MainWindow>) -> impl Fn(&mut VisualTestContext) -> bool + '_ {
    move |cx| cx.update(|_, app| messages_listed(shell.read(app)))
}

/// Pumps the window and the background until `check` holds, or panics after `WAIT`. Needed when
/// the condition lives in the output tree, which only a read of the app can see.
pub(crate) fn settle_until(
    cx: &mut VisualTestContext,
    what: &str,
    check: impl Fn(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + WAIT;
    loop {
        settle(cx);
        if check(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// True when the Output panel lists some run. A run with no report files is still listed.
fn output_listed(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> bool {
    cx.update(
        |_, app| match shell.read(app).output_tree().read(app).state() {
            OutputTreeState::Filled(runs) => !runs.is_empty(),
            _ => false,
        },
    )
}

/// The approval card the agent is waiting on: the newest card still pending. A refused card
/// stays in the conversation, so the first card on screen is not always the pending one.
fn pending_card(window: &MainWindow) -> Option<ui::components::ApprovalRequest> {
    window.agent.items.iter().rev().find_map(|item| match item {
        ConversationItem::Approval(card) if card.state == ApprovalState::Pending => {
            Some(card.clone())
        }
        _ => None,
    })
}

/// Starts `run_start` for the test mission on a client thread and returns the reply handle.
pub(crate) fn run_start_call(folder: &TempFolder) -> std::thread::JoinHandle<serde_json::Value> {
    tool_call(
        Client::connect(&folder.0),
        "run_start",
        json!({ "path": "Alpha.script" }),
    )
}

/// Stops the run through the window's stop button path.
fn stop_run(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| shell.update(cx, |this, cx| this.stop_run(cx)));
}

#[gpui_kit::test]
fn mcp_run_started_without_approval_is_followed_and_stopped(cx: &mut TestAppContext) {
    let folder = TempFolder::new("run-auto");
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let (_env, shell, cx) = open_socket_window(cx, "mcp-run-auto", &folder, None, launcher.clone());
    set_auto_mode(&shell, cx);
    // run.start answers when the run ends. This plan ends at once, with messages to show.
    let call = run_start_call(&folder);
    settle_until(
        cx,
        "the Messages panel to hold the run",
        messages_listed_cx(&shell),
    );
    settle_until(cx, "the Output panel to list the run", |cx| {
        output_listed(cx, &shell)
    });
    assert_eq!(launcher.launches(), 1, "the MCP client started one run");
    assert!(!is_tool_error(&call.join().expect("client thread")));
}

#[gpui_kit::test]
fn mcp_run_started_after_two_minutes_of_approval_is_followed(cx: &mut TestAppContext) {
    let folder = TempFolder::new("run-long");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (_env, shell, cx) = open_socket_window(cx, "mcp-run-long", &folder, None, launcher);
    // The wait is simulated time, which still takes real time to pump: the client waits longer.
    let call = tool_call(
        Client::connect(&folder.0).with_read_timeout(Duration::from_secs(120)),
        "run_start",
        json!({ "path": "Alpha.script" }),
    );
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    for _ in 0..600 {
        cx.executor().advance_clock(Duration::from_millis(250));
        settle(cx);
    }
    let id = cx.update(|_, cx| mcp_card_id(shell.read(cx)));
    let id = id.expect("the run card is still on screen after two minutes");
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| runner.is_run_live())
    });
    pump_until(cx, &shell, |this| {
        this.runner()
            .is_some_and(|runner| runner.active_run.is_some())
    });
    stop_run(&shell, cx);
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| !runner.is_run_live())
    });
    assert!(!is_tool_error(&call.join().expect("client thread")));
}

#[gpui_kit::test]
fn mcp_run_stops_when_the_mission_is_switched(cx: &mut TestAppContext) {
    let folder = TempFolder::new("run-switch");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (_env, shell, cx) =
        open_socket_window(cx, "mcp-run-switch", &folder, None, launcher.clone());
    set_auto_mode(&shell, cx);
    let call = run_start_call(&folder);
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| runner.is_run_live())
    });
    let stops = stop_after(&shell, cx, &launcher, |this, cx| {
        this.agent_switch_mission(cx)
    });
    assert_eq!(stops, 1, "switching the mission stopped the MCP run");
    assert!(!is_tool_error(&call.join().expect("client thread")));
}

#[gpui_kit::test]
fn mcp_run_stops_when_the_window_closes(cx: &mut TestAppContext) {
    let folder = TempFolder::new("run-close");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (_env, shell, cx) =
        open_socket_window(cx, "mcp-run-close", &folder, None, launcher.clone());
    set_auto_mode(&shell, cx);
    let call = run_start_call(&folder);
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| runner.is_run_live())
    });
    let stops = stop_after(&shell, cx, &launcher, |this, cx| this.agent_on_quit(cx));
    assert_eq!(stops, 1, "closing the window stopped the MCP run");
    assert!(!is_tool_error(&call.join().expect("client thread")));
}

/// Runs `action` on the window, then waits until the launcher has seen a stop, and returns the
/// number of stops. The stop runs off the interface thread, so the test pumps meanwhile.
fn stop_after(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
    launcher: &ScriptedLauncher,
    action: impl FnOnce(&mut MainWindow, &mut gpui_kit::Context<MainWindow>),
) -> usize {
    cx.update(|_, cx| shell.update(cx, |this, cx| action(this, cx)));
    let deadline = Instant::now() + WAIT;
    while launcher.stops() == 0 && Instant::now() < deadline {
        settle(cx);
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    launcher.stops()
}

#[gpui_kit::test]
fn approval_time_limit_removes_the_card_and_rejects_the_request(cx: &mut TestAppContext) {
    let folder = TempFolder::new("limit");
    cx.update(|cx| cx.set_global(McpApprovalLimit(Duration::from_millis(300))));
    let (env, shell, cx) = open_socket_window(
        cx,
        "mcp-limit",
        &folder,
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let call = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    pump_until(cx, &shell, |this| mcp_card_id(this).is_none());
    let reply = call.join().expect("client thread");
    assert!(
        is_tool_error(&reply),
        "the timed-out request is a tool error"
    );
    assert!(edit_script(&env).contains("Sat;"), "file unchanged");
    cx.update(|_, cx| {
        assert_eq!(
            crate::agent_window_support::session_pending(shell.read(cx)),
            0
        );
    });
}

#[gpui_kit::test]
fn listen_failure_shows_a_message_and_the_app_keeps_working(cx: &mut TestAppContext) {
    let folder = TempFolder::new("busy");
    fs::create_dir_all(&folder.0).expect("folder");
    // Another copy of the app: a live socket already holds the path.
    let _other = UnixListener::bind(folder.0.join(SOCKET_FILE_NAME)).expect("other listener");
    let provider = Script::provider(vec![reply("Still here.", Vec::new())]);
    cx.update(|cx| cx.set_global(McpFolderOverride(folder.0.clone())));
    let (_env, shell, cx) = open_mission_window(
        cx,
        "mcp-busy",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    pump_until(cx, &shell, |this| {
        this.notice().is_some_and(|text| {
            text.starts_with(START_FAILED_PREFIX) && text.contains("another app is serving")
        })
    });
    cx.update(|_, cx| assert!(!mcp_socket_started(shell.read(cx))));
    send(&shell, cx, "hello");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
}

#[gpui_kit::test]
fn socket_path_too_long_shows_the_real_cause(cx: &mut TestAppContext) {
    let folder = TempFolder::new(&format!("long-{}", "x".repeat(120)));
    fs::create_dir_all(&folder.0).expect("folder");
    cx.update(|cx| cx.set_global(McpFolderOverride(folder.0.clone())));
    let (_env, shell, cx) = open_mission_window(
        cx,
        "mcp-long",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    pump_until(cx, &shell, |this| {
        this.notice()
            .is_some_and(|text| text.contains("macOS allows at most"))
    });
    let notice = cx.update(|_, cx| shell.read(cx).notice().map(str::to_owned));
    let notice = notice.expect("a notice");
    assert!(notice.starts_with(START_FAILED_PREFIX), "got: {notice}");
}

#[gpui_kit::test]
fn closing_the_window_removes_the_socket_and_token_files(cx: &mut TestAppContext) {
    let folder = TempFolder::new("close");
    let (_env, shell, cx) = open_socket_window(
        cx,
        "mcp-close",
        &folder,
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    assert!(folder.0.join(TOKEN_FILE_NAME).exists());
    cx.update(|_, cx| shell.update(cx, |this, cx| this.agent_on_quit(cx)));
    let socket = folder.0.join(SOCKET_FILE_NAME);
    let token = folder.0.join(TOKEN_FILE_NAME);
    wait_for("the socket and token files to go", || {
        !socket.exists() && !token.exists()
    });
}

#[gpui_kit::test]
fn socket_restart_leaves_one_listener_that_serves_clients(cx: &mut TestAppContext) {
    let folder = TempFolder::new("restart");
    let (_env, shell, cx) = open_socket_window(
        cx,
        "mcp-restart",
        &folder,
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.mcp_sync(cx);
            this.mcp_sync(cx);
        });
    });
    pump_until(cx, &shell, mcp_socket_started);
    settle(cx);
    let mut client = Client::connect(&folder.0);
    client.initialize();
    let listed = client.call("tools/list", json!({}));
    assert!(
        listed["result"]["tools"].is_array(),
        "the live socket serves"
    );
}

#[gpui_kit::test]
fn agent_request_queued_behind_an_mcp_card_is_answered_by_its_own_card(cx: &mut TestAppContext) {
    let folder = TempFolder::new("queue-agent");
    let provider = Script::provider(vec![
        reply("", vec![call("a1", "script_edit", edit_args())]),
        reply("done", Vec::new()),
    ]);
    let (env, shell, cx) = open_socket_window(
        cx,
        "mcp-queue-agent",
        &folder,
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mcp = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let mcp_id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("MCP card");
    send(&shell, cx, "edit it");
    // The agent's request waits in the queue while the MCP card is on screen.
    pump_until(cx, &shell, |this| this.mcp.deferred.len() == 1);
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let cards = this
            .agent
            .items
            .iter()
            .filter(|item| matches!(item, ConversationItem::Approval(_)))
            .count();
        assert_eq!(cards, 1, "only the MCP card is on screen");
        assert_eq!(this.agent.pending_id(), Some(mcp_id.as_str()));
    });
    decide(&shell, cx, &mcp_id, ApprovalDecision::Refuse);
    assert!(is_tool_error(&mcp.join().expect("MCP client")));
    pump_until(cx, &shell, |this| {
        this.agent.pending_id().is_some_and(|id| id != mcp_id)
    });
    cx.update(|_, cx| {
        let card = pending_card(shell.read(cx)).expect("agent card");
        assert!(
            !card
                .arguments
                .iter()
                .any(|(_, value)| value == "MCP client"),
            "the agent's card is not the MCP card"
        );
    });
    let agent_id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &agent_id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert!(
        edit_script(&env).contains("Sat2;"),
        "the agent's own edit ran"
    );
}

#[gpui_kit::test]
fn mcp_request_queued_behind_an_agent_card_is_answered_by_its_own_card(cx: &mut TestAppContext) {
    let folder = TempFolder::new("queue-mcp");
    let provider = Script::provider(vec![
        reply("", vec![call("a1", "script_edit", edit_args())]),
        reply("done", Vec::new()),
    ]);
    let (env, shell, cx) = open_socket_window(
        cx,
        "mcp-queue-mcp",
        &folder,
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "edit it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let agent_id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    let mcp = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_queued(this) == 1);
    cx.update(|_, cx| assert!(mcp_card_id(shell.read(cx)).is_none()));
    decide(&shell, cx, &agent_id, ApprovalDecision::Refuse);
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let mcp_id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("MCP card");
    assert_ne!(mcp_id, agent_id);
    decide(&shell, cx, &mcp_id, ApprovalDecision::Refuse);
    assert!(is_tool_error(&mcp.join().expect("MCP client")));
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert!(edit_script(&env).contains("Sat;"), "neither edit ran");
}

#[gpui_kit::test]
fn mcp_allow_edits_for_session_does_not_allow_the_agents_edits(cx: &mut TestAppContext) {
    let folder = TempFolder::new("allowance");
    // The MCP edit makes "Sat2;". The agent's edit needs its own old text to find.
    let agent_edit = json!({
        "path": "Alpha.script",
        "old_text": "Create Spacecraft Sat2;",
        "new_text": "Create Spacecraft Sat3;"
    });
    let provider = Script::provider(vec![
        reply("", vec![call("a1", "script_edit", agent_edit)]),
        reply("done", Vec::new()),
    ]);
    let (env, shell, cx) = open_socket_window(
        cx,
        "mcp-allowance",
        &folder,
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    let mcp = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let mcp_id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("MCP card");
    decide(&shell, cx, &mcp_id, ApprovalDecision::AllowEditsForSession);
    let _ = mcp.join().expect("MCP client");
    send(&shell, cx, "edit it");
    pump_until(cx, &shell, |this| pending_card(this).is_some());
    cx.update(|_, _| {
        let text = edit_script(&env);
        assert!(text.contains("Sat2;"), "the MCP edit ran");
        assert!(!text.contains("Sat3;"), "the agent's edit did not run");
    });
}
