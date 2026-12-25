//! Window tests for the agent's guards: closing the window, a withdrawn approval card, and
//! an approval card that could not be built. Each test ends with the session stopped or
//! the request refused in the session, never left waiting.

use std::sync::Arc;

use gpui_kit::TestAppContext;
use ui::components::{
    AgentPanelEvent, AgentTurnState, ApprovalDecision, ApprovalState, PermissionMode, TurnEnd,
};

use crate::agent_window_support::{
    Script, Stall, approval_card, call, decide, edit_args, end_detail, open_mission_window, reply,
    send, session_pending, stop,
};
use crate::run_test_support::{FakePlan, ScriptedLauncher, pump_until};

fn edit_provider() -> Arc<dyn providers::Provider> {
    Script::provider(vec![
        reply("", vec![call("c1", "script_edit", edit_args())]),
        reply("Understood.", Vec::new()),
    ])
}

#[gpui_kit::test]
fn window_close_stops_the_session(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-close",
        Some(Arc::new(Stall)),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "work");
    pump_until(cx, &shell, |this| this.agent.is_busy());
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.handle_window_should_close(window, cx);
        });
    });
    pump_until(cx, &shell, |this| this.agent_live.is_none());
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).agent.turn,
            AgentTurnState::Ended(TurnEnd::Stopped),
            "closing the window stops the agent"
        );
    });
}

#[gpui_kit::test]
fn mode_change_withdraws_the_approval_card(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-mode-card",
        Some(edit_provider()),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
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
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(this.agent.pending_id().is_none(), "no request is waiting");
        let card = approval_card(this).expect("card kept in the chat");
        assert_eq!(card.id, id);
        assert_eq!(
            card.state,
            ApprovalState::Expired,
            "the card no longer reads Pending"
        );
    });
    // The card's buttons are inert now: an answer for it changes nothing.
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    cx.update(|_, cx| {
        assert_eq!(
            approval_card(shell.read(cx)).unwrap().state,
            ApprovalState::Expired
        );
    });
    stop(&shell, cx);
    pump_until(cx, &shell, |this| !this.agent.is_busy());
}

#[gpui_kit::test]
fn stop_withdraws_the_approval_card(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-stop-card",
        Some(edit_provider()),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    stop(&shell, cx);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Stopped)
    });
    cx.update(|_, cx| {
        let card = approval_card(shell.read(cx)).expect("card kept in the chat");
        assert_eq!(
            card.state,
            ApprovalState::ExpiredByStop,
            "stop expires the card"
        );
    });
}

#[gpui_kit::test]
fn stop_reports_a_session_that_does_not_finish(cx: &mut TestAppContext) {
    use std::time::Duration;

    use crate::agent_spawn::AgentStopWait;
    use crate::agent_window_support::Blocking;

    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-stop-stuck",
        Some(Arc::new(Blocking {
            pause: Duration::from_millis(1500),
        })),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| cx.set_global(AgentStopWait(Duration::from_millis(300))));
    send(&shell, cx, "work");
    pump_until(cx, &shell, |this| this.agent.is_busy());
    stop(&shell, cx);
    pump_until(cx, &shell, |this| {
        end_detail(this).is_some_and(|text| text.contains("did not finish"))
    });
}

#[gpui_kit::test]
fn card_that_cannot_be_built_is_refused_in_the_session(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-card-missing",
        Some(edit_provider()),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    assert_eq!(cx.update(|_, cx| session_pending(shell.read(cx))), 1);
    // The card build returned nothing for the request on screen.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let live = this
                .agent_live
                .as_ref()
                .map(|live| (Arc::clone(&live.session), live.desk.clone()))
                .expect("live session");
            this.agent_card_ready(None, &live.0, &live.1, cx);
        });
    });
    pump_until(cx, &shell, |this| session_pending(this) == 0);
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let card = approval_card(this).expect("card kept in the chat");
        assert_eq!(card.state, ApprovalState::Refused);
    });
    stop(&shell, cx);
    pump_until(cx, &shell, |this| !this.agent.is_busy());
}
