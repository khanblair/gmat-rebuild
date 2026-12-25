//! Window tests of what a new chat starts with: no "Allow edits for this session" of the agent,
//! the Settings choices for new chats and thinking rows, and an empty panel after a delete.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app_core::actions::ActionSession;
use app_core::audit::Actor;
use futures::future::BoxFuture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use providers::{EventStream, Message, Provider, ProviderError, StreamEvent, ToolDef};
use serde_json::json;
use ui::components::{
    AgentPanelEvent, AgentTurnState, ConversationItem, PermissionMode, PlanRequest, PlanStatus,
    TurnEnd,
};
use ui::kit::display_prefs;

use crate::agent_controls_window_tests::{Opened, click, ended, open};
use crate::agent_panel_tests::settle;
use crate::agent_window_support::{
    Script, approval_card, call, edit_args, edit_script, reply, send,
};
use crate::panels::settings_overlay::SettingsSection;
use crate::run_test_support::pump_until;
use crate::shell::MainWindow;
use crate::ui_settings::NewChatMode;

/// Thinks, then answers, on every request.
struct Thinks;

impl Provider for Thinks {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let events = vec![
            Ok(StreamEvent::ReasoningDelta(
                "Weigh the two burns.".to_owned(),
            )),
            Ok(StreamEvent::TextDelta("Done thinking.".to_owned())),
            Ok(StreamEvent::Done(reply("Done thinking.", Vec::new()))),
        ];
        Box::pin(async move { Ok(Box::pin(futures::stream::iter(events)) as EventStream<'a>) })
    }
}

/// An edit that still applies after `edit_args` has been written.
fn second_edit_args() -> serde_json::Value {
    json!({
        "path": "Alpha.script",
        "old_text": "Create Spacecraft Sat2;",
        "new_text": "Create Spacecraft Sat3;",
    })
}

/// Two edits, each in its own turn.
fn two_edit_turns() -> Arc<dyn Provider> {
    Script::provider(vec![
        reply("", vec![call("c1", "script_edit", edit_args())]),
        reply("First.", Vec::new()),
        reply("", vec![call("c2", "script_edit", second_edit_args())]),
        reply("Second.", Vec::new()),
    ])
}

fn session(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Arc<ActionSession> {
    cx.update(|_, cx| shell.read(cx).open_mission_session().expect("session"))
}

/// Sends the first edit and answers its card with "Allow edits for this session".
fn allow_edits_for_session(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    send(shell, cx, "rename the satellite");
    pump_until(cx, shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| approval_card(shell.read(cx)).expect("card").id);
    click(cx, &format!("approval-session-{id}"));
    pump_until(cx, shell, ended(TurnEnd::Done));
}

/// The next edit shows a card and writes nothing.
fn assert_the_next_edit_asks(
    (env, shell, cx): (
        &crate::run_test_support::LiveEnv,
        &Entity<MainWindow>,
        &mut VisualTestContext,
    ),
) {
    let before = edit_script(env);
    send(shell, cx, "rename it again");
    pump_until(cx, shell, |this| this.agent.pending_id().is_some());
    pump_until(cx, shell, |this| approval_card(this).is_some());
    assert_eq!(edit_script(env), before, "nothing was written");
}

fn set_mode(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, mode: PermissionMode) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(&AgentPanelEvent::ModeChanged { mode }, cx);
        });
    });
    settle(cx);
}

fn modes(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> [PermissionMode; 2] {
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let desired = *this.desired_agent_mode.lock().expect("mode");
        [this.agent.mode, desired]
    })
}

#[gpui_kit::test]
fn new_chat_drops_the_agents_allowance_and_keeps_the_mode_and_the_mcp_allowance(
    cx: &mut TestAppContext,
) {
    let (env, shell, cx): Opened = open(cx, "new-chat-allowance", two_edit_turns());
    allow_edits_for_session(&shell, cx);
    let session = session(&shell, cx);
    session
        .allow_edit_for_session_as(Actor::Mcp)
        .expect("allow");
    let held = session.session_allowances().expect("list");
    assert_eq!(held, [Actor::Agent, Actor::Mcp]);

    click(cx, "agent-new-chat");
    pump_until(cx, &shell, |_| {
        session.session_allowances().expect("list") == [Actor::Mcp]
    });
    assert_eq!(modes(&shell, cx), [PermissionMode::Ask; 2]);
    assert_the_next_edit_asks((&env, &shell, cx));
}

/// A stopped turn can still be granting when "New chat" is pressed. The first turn of the new
/// chat drops the allowance again before its first tool call.
#[gpui_kit::test]
fn a_grant_that_lands_after_new_chat_is_dropped_before_the_first_tool_call(
    cx: &mut TestAppContext,
) {
    let provider = Script::provider(vec![reply(
        "",
        vec![call("c1", "script_edit", edit_args())],
    )]);
    let (env, shell, cx) = open(cx, "new-chat-late-grant", provider);
    click(cx, "agent-new-chat");
    session(&shell, cx).allow_edit_for_session().expect("allow");
    assert_the_next_edit_asks((&env, &shell, cx));
}

/// Fails the first request, then edits.
struct FailsThenEdits {
    calls: AtomicUsize,
}

impl Provider for FailsThenEdits {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let first = self.calls.fetch_add(1, Ordering::SeqCst) == 0;
        Box::pin(async move {
            if first {
                return Err(ProviderError::IncompleteStream);
            }
            let edit = reply("", vec![call("c1", "script_edit", edit_args())]);
            let events = vec![Ok(StreamEvent::Done(edit))];
            Ok(Box::pin(futures::stream::iter(events)) as EventStream<'a>)
        })
    }
}

#[gpui_kit::test]
fn a_retry_after_a_failed_first_turn_still_drops_the_allowance(cx: &mut TestAppContext) {
    let provider = Arc::new(FailsThenEdits {
        calls: AtomicUsize::new(0),
    });
    let (env, shell, cx) = open(cx, "new-chat-retry", provider);
    let before = edit_script(&env);
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, ended(TurnEnd::Error));
    session(&shell, cx).allow_edit_for_session().expect("allow");
    click(cx, "agent-retry");
    pump_until(cx, &shell, |this| approval_card(this).is_some());
    assert_eq!(edit_script(&env), before, "nothing was written");
}

#[gpui_kit::test]
fn a_delete_empties_the_panel_and_the_new_chat_asks_again(cx: &mut TestAppContext) {
    let (env, shell, cx) = open(cx, "new-chat-delete", two_edit_turns());
    allow_edits_for_session(&shell, cx);
    // The rows a chat can also hold: an open plan card and the error card with Retry.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.agent.items.push(ConversationItem::Plan(PlanRequest {
                id: "p1".to_owned(),
                text: "1. Read the script.".to_owned(),
                status: PlanStatus::Waiting,
            }));
            this.agent.items.push(ConversationItem::EndLine {
                kind: TurnEnd::Error,
                detail: Some("The provider stopped.".to_owned()),
            });
            this.agent.turn = AgentTurnState::Ended(TurnEnd::Error);
            this.agent_render(cx);
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("agent-entry-list").is_some());
        assert!(window.try_find("plan-keep-p1").is_some());
        assert!(window.try_find("agent-retry").is_some());
    });

    shell.update_in(cx, |this, window, cx| this.delete_data(window, cx));
    pump_until(cx, &shell, |this| this.settings.data.note.is_some());
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("agent-panel-empty").is_some());
        assert!(window.try_find("agent-entry-list").is_none());
        assert!(window.try_find("plan-keep-p1").is_none());
        assert!(window.try_find("agent-retry").is_none());
    });
    assert_the_next_edit_asks((&env, &shell, cx));
}

#[gpui_kit::test]
fn a_new_chat_takes_the_mode_setting(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open(cx, "new-chat-mode", Script::provider(Vec::new()));
    set_mode(&shell, cx, PermissionMode::Bypass);
    click(cx, "agent-new-chat");
    assert_eq!(modes(&shell, cx), [PermissionMode::Bypass; 2], "Keep");

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.change_settings(|prefs| prefs.new_chat_mode = NewChatMode::Ask, cx);
        });
    });
    set_mode(&shell, cx, PermissionMode::Bypass);
    click(cx, "agent-new-chat");
    assert_eq!(modes(&shell, cx), [PermissionMode::Ask; 2], "Ask");
}

#[gpui_kit::test]
fn the_thinking_rows_setting_hides_and_shows_the_rows_on_screen(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open(cx, "new-chat-thinking", Arc::new(Thinks));
    send(&shell, cx, "plan the burns");
    pump_until(cx, &shell, ended(TurnEnd::Done));
    settle(cx);
    let row_shown = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.try_find("thinking-row-toggle").is_some())
    };
    assert!(row_shown(cx));
    shell.update_in(cx, |this, window, cx| {
        this.open_settings_dialog(SettingsSection::Agent, window, cx);
    });
    click(cx, "settings-thinking-rows");
    assert!(!cx.update(|_, cx| display_prefs(cx).thinking_rows));
    assert!(!row_shown(cx), "off hides the row");
    click(cx, "settings-thinking-rows");
    assert!(row_shown(cx), "on shows it again");
}

#[gpui_kit::test]
fn a_mode_chosen_with_no_mission_is_remembered(cx: &mut TestAppContext) {
    let (env, shell, cx) = open(cx, "new-chat-no-mission", Script::provider(Vec::new()));
    let file = env
        .mission_a
        .parent()
        .expect("folder")
        .join("permission-mode.json");
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.settings.mode_file = Some(file.clone());
            this.runner = None;
            this.on_agent_panel_event(
                &AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Bypass,
                },
                cx,
            );
        });
    });
    settle(cx);
    assert_eq!(
        app_core::mode_store::load(&file),
        app_core::permissions::PermissionMode::Bypass
    );
}
