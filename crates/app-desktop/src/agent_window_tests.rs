//! Window tests for the agent panel wired to a real `ActionSession` on a temp mission.
//! A scripted provider replaces the saved one, and a fake run launcher stands in for the
//! engine. Nothing touches the network. The saved-provider tests use a `MemoryKeyStore`.

use std::sync::Arc;

use app_core::permissions::PermissionMode as CoreMode;
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use serde_json::json;
use ui::components::{
    AgentTurnState, ApprovalDecision, ConversationItem, PermissionMode, ToolCallState, TurnEnd,
};

use crate::agent_window_support::{
    Failing, Script, Stall, approval_card, call, decide, edit_args, edit_script, end_detail,
    has_text, open_mission_window, reply, send, session_pending, stop, tool_row,
    user_message_count,
};
use crate::agent_wiring::NO_MISSION_MESSAGE;
use crate::run_test_support::{FakePlan, ScriptedLauncher, pump_until};
use crate::shell::MainWindow;
use crate::{actions, agent_wiring::PREVIOUS_STILL_STOPPING};
use gpui_kit::{base::Root, px, size};
use ui::components::AgentPanelEvent;

#[gpui_kit::test]
fn text_answer_streams_and_ends_done(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply("Hello from the agent.", Vec::new())]);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-text",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "hi");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(has_text(this, "Hello from the agent."));
        assert!(
            !this.agent.history.is_empty(),
            "history is kept for the next message"
        );
    });
}

#[gpui_kit::test]
fn tool_call_shows_row_with_result(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply(
            "",
            vec![call("c1", "script_read", json!({ "path": "Alpha.script" }))],
        ),
        reply("I read it.", Vec::new()),
    ]);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-tool",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "read the script");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let (state, detail) = tool_row(this, "script_read").expect("tool row");
        assert_eq!(state, ToolCallState::Done);
        assert!(detail.is_some_and(|text| !text.is_empty()));
    });
}

#[gpui_kit::test]
fn approve_runs_the_edit_and_card_shows_its_risk(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply("", vec![call("c1", "script_edit", edit_args())]),
        reply("Edited.", Vec::new()),
    ]);
    let (env, shell, cx) = open_mission_window(
        cx,
        "agent-approve",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| {
        let this = shell.read(cx);
        let card = approval_card(this).expect("card shown");
        assert_eq!(
            card.risk,
            ui::components::RiskClass::Edit,
            "risk comes from the script edit action"
        );
        card.id
    });
    assert!(
        edit_script(&env).contains("Sat;"),
        "nothing changed before approval"
    );
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert!(
        edit_script(&env).contains("Sat2;"),
        "approved edit was written"
    );
}

#[gpui_kit::test]
fn reject_leaves_the_file_and_tells_the_agent(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply("", vec![call("c1", "script_edit", edit_args())]),
        reply("Understood.", Vec::new()),
    ]);
    let (env, shell, cx) = open_mission_window(
        cx,
        "agent-reject",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert!(
        edit_script(&env).contains("Sat;"),
        "file unchanged after refusal"
    );
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let (state, _) = tool_row(this, "script_edit").expect("tool row");
        assert_eq!(state, ToolCallState::Refused);
        assert_eq!(session_pending(this), 0);
    });
}

#[gpui_kit::test]
fn stop_with_pending_request_rejects_it_and_ends(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply(
        "",
        vec![call("c1", "script_edit", edit_args())],
    )]);
    let (env, shell, cx) = open_mission_window(
        cx,
        "agent-stop",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    stop(&shell, cx);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Stopped)
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert_eq!(session_pending(this), 0, "pending request was rejected");
        assert!(this.agent_live.is_none(), "session is gone");
        assert!(this.agent.pending_id().is_none());
    });
    assert!(edit_script(&env).contains("Sat;"));
}

#[gpui_kit::test]
fn mission_switch_stops_and_clears_conversation(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply("First answer.", Vec::new())]);
    let (env, shell, cx) = open_mission_window(
        cx,
        "agent-switch",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "hi");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    let target = env.mission_b.clone();
    cx.update(|_, cx| shell.update(cx, |this, cx| this.open_mission(target, cx)));
    pump_until(cx, &shell, |this| {
        this.agent.items.is_empty() && this.agent.history.is_empty()
    });
}

#[gpui_kit::test]
fn no_mission_says_what_to_do_and_sends_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });
    let mut shell_slot: Option<Entity<MainWindow>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell_slot = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual.simulate_resize(size(px(1280.0), px(800.0)));
    let shell = shell_slot.expect("window");
    send(&shell, visual, "hi");
    visual.run_until_parked();
    let message_ok = visual.update(|_, cx| {
        shell.read(cx).agent.items.iter().any(|item| {
            matches!(item, ConversationItem::EndLine { detail: Some(text), .. } if text == NO_MISSION_MESSAGE)
        })
    });
    assert!(message_ok, "the panel says to open a mission");
    let sent = visual.update(|_, cx| !shell.read(cx).agent.history.is_empty());
    assert!(!sent, "nothing was sent");
}

#[gpui_kit::test]
fn no_provider_says_what_to_do(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-noprov",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "hi");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Error)
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(this.agent.history.is_empty(), "nothing was sent");
        let text = end_detail(this);
        assert!(text.is_some_and(|t| t.contains("not set up") || t.contains("Settings")));
    });
}

#[gpui_kit::test]
fn mode_change_sets_the_session_mode(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-mode",
        Some(Script::provider(Vec::new())),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(
                &AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Auto,
                },
                cx,
            );
        });
    });
    pump_until(cx, &shell, |this| {
        this.open_mission_session()
            .and_then(|session| session.mode().ok())
            == Some(CoreMode::Auto)
    });
    cx.update(|_, cx| assert_eq!(shell.read(cx).agent.mode, PermissionMode::Auto));
}

#[gpui_kit::test]
fn second_send_while_busy_is_refused(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-busy",
        Some(Arc::new(Stall)),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "first");
    pump_until(cx, &shell, |this| this.agent.is_busy());
    send(&shell, cx, "second");
    cx.update(|_, cx| {
        assert_eq!(
            user_message_count(shell.read(cx)),
            1,
            "the second send was not accepted"
        );
    });
    stop(&shell, cx);
    pump_until(cx, &shell, |this| !this.agent.is_busy());
}

#[gpui_kit::test]
fn quit_while_session_runs_stops_it(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-quit",
        Some(Arc::new(Stall)),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "work");
    pump_until(cx, &shell, |this| this.agent.is_busy());
    cx.update(|_, cx| shell.update(cx, |this, cx| this.agent_on_quit(cx)));
    pump_until(cx, &shell, |this| this.agent_live.is_none());
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).agent.turn,
            AgentTurnState::Ended(TurnEnd::Stopped)
        );
    });
}

#[gpui_kit::test]
fn provider_error_is_shown_in_the_panel(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-provider-error",
        Some(Arc::new(Failing)),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "hi");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Error)
    });
    cx.update(|_, cx| {
        let text = end_detail(shell.read(cx)).expect("error line shown");
        assert!(!text.is_empty(), "the error has text");
    });
}

#[gpui_kit::test]
fn tool_limit_is_shown_and_extra_calls_do_not_run(cx: &mut TestAppContext) {
    // 51 reads in one reply: the 51st is refused by the limit and the turn ends with it.
    let calls = (0..51)
        .map(|n| {
            call(
                &format!("c{n}"),
                "script_read",
                json!({ "path": "Alpha.script" }),
            )
        })
        .collect();
    let provider = Script::provider(vec![reply("", calls)]);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-limit",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "read many");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Error)
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let text = end_detail(this).expect("limit line shown");
        assert!(text.contains("tool call limit"), "limit text: {text}");
        let rows = this
            .agent
            .items
            .iter()
            .filter(|item| matches!(item, ConversationItem::ToolCall(row) if row.action == "script_read"))
            .count();
        assert_eq!(rows, 51, "every call has a row, the last one failed");
    });
}

#[gpui_kit::test]
fn no_saved_key_sends_nothing_and_shows_the_reason(cx: &mut TestAppContext) {
    use crate::provider_settings_store::{SaveRequest, run_remove, run_save};
    use crate::provider_settings_store_tests::Fixture;
    use ui::components::ProviderKind;

    const KEY: &str = "fake-window-key-for-no-key-test-0001";
    let fixture = Fixture::new("agent-nokey");
    // Save a provider with a key, then remove the key: the selection stays, the key does not.
    let _ = run_save(
        &fixture.storage,
        SaveRequest {
            provider: ProviderKind::OpenAi,
            api_key: Some(KEY.to_owned()),
            model: "model-a".to_owned(),
            base_url: None,
        },
    );
    let _ = run_remove(&fixture.storage, ProviderKind::OpenAi);
    let storage = fixture.storage.clone();
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-nokey",
        None,
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| cx.set_global(storage));
    send(&shell, cx, "hi");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Error)
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(this.agent.history.is_empty(), "nothing was sent");
        let text = end_detail(this).expect("reason shown");
        assert!(!text.contains(KEY), "the key never appears in the panel");
    });
}

#[gpui_kit::test]
fn events_from_an_old_session_are_dropped(cx: &mut TestAppContext) {
    use agent::SessionEvent;

    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-stale",
        Some(Script::provider(vec![reply("Current.", Vec::new())])),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "hi");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let stale = this.agent_generation.wrapping_sub(1);
            this.agent_event(stale, SessionEvent::TextDelta("stale".into()), cx);
        });
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(!has_text(this, "stale"), "old session text was dropped");
        assert!(has_text(this, "Current."));
    });
}

#[gpui_kit::test]
fn answer_for_a_request_not_on_screen_does_nothing(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply(
        "",
        vec![call("c1", "script_edit", edit_args())],
    )]);
    let (env, shell, cx) = open_mission_window(
        cx,
        "agent-wrong-id",
        Some(provider),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    decide(&shell, cx, "not-on-screen", ApprovalDecision::Allow);
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(
            this.agent.pending_id().is_some(),
            "the card on screen is still pending"
        );
        assert_eq!(session_pending(this), 1, "the session still waits for it");
    });
    assert!(edit_script(&env).contains("Sat;"), "nothing was approved");
    stop(&shell, cx);
    pump_until(cx, &shell, |this| !this.agent.is_busy());
}

#[gpui_kit::test]
fn second_send_is_refused_while_the_old_session_thread_runs(cx: &mut TestAppContext) {
    use std::sync::atomic::AtomicBool;

    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-old-thread",
        Some(Script::provider(vec![reply("Should not run.", Vec::new())])),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    // Simulate a stopped session whose thread is still in a tool call.
    cx.update(|_, cx| {
        shell.update(cx, |this, _| {
            this.agent.worker = Some(Arc::new(AtomicBool::new(true)));
        });
    });
    send(&shell, cx, "again");
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert_eq!(user_message_count(this), 0, "the send was refused");
        assert!(has_text_or_notice(this, PREVIOUS_STILL_STOPPING));
    });
}

fn has_text_or_notice(window: &MainWindow, text: &str) -> bool {
    window
        .agent
        .items
        .iter()
        .any(|item| matches!(item, ConversationItem::EndLine { detail: Some(t), .. } if t == text))
}
