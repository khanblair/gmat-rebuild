//! Window tests that click the agent panel's own controls, so each one is known to do its
//! work: Retry, Open Providers, New chat, a suggestion, the mode chip, "Keep planning", the
//! card's "Undo edit" (also on a card that waited its turn), "Allow edits for this session",
//! and Allow while an Apply is in progress.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use gpui_kit::{
    Entity, Modifiers, TestAppContext, VisualTestContext, px, size, test::TestWindowExt as _,
};
use providers::{EventStream, Message, Provider, ProviderError, Reply, StreamEvent, ToolDef};
use serde_json::json;
use ui::components::{
    AgentPanelEvent, AgentTurnState, ApprovalDecision, ApprovalState, ConversationItem, ModelOffer,
    PermissionMode, PlanStatus, ProviderKind, ToolCallState, TurnEnd,
};

use crate::agent_panel_tests::settle;
use crate::agent_window_support::{
    Script, approval_card, call, decide, edit_args, edit_script, has_text, open_mission_window,
    reply, send, user_message_count,
};
use crate::mcp_run_window_tests::open_socket_window;
use crate::mcp_window_tests::{Client, TempFolder, edit_call};
use crate::mcp_wiring::mcp_card_id;
use crate::resource_events::hold::{Apply, ApplyStep};
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, pump_until};
use crate::shell::MainWindow;

/// Fails the first request, then answers. Keeps what each later request was sent.
struct FailsOnce {
    calls: AtomicUsize,
    sent: Arc<Mutex<Vec<String>>>,
}

impl Provider for FailsOnce {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let first = self.calls.fetch_add(1, Ordering::SeqCst) == 0;
        if !first {
            let users = messages.iter().filter_map(|message| match message {
                Message::User(text) => Some(text.clone()),
                _ => None,
            });
            self.sent.lock().expect("sent").extend(users);
        }
        Box::pin(async move {
            if first {
                return Err(ProviderError::IncompleteStream);
            }
            let done: Reply = reply("Second try.", Vec::new());
            let events = vec![
                Ok(StreamEvent::TextDelta(done.text.clone())),
                Ok(StreamEvent::Done(done)),
            ];
            Ok(Box::pin(futures::stream::iter(events)) as EventStream<'a>)
        })
    }
}

pub(crate) type Opened<'a> = (LiveEnv, Entity<MainWindow>, &'a mut VisualTestContext);

pub(crate) fn open<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    provider: Arc<dyn Provider>,
) -> Opened<'a> {
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    open_with(cx, label, provider, launcher)
}

/// A window tall enough to show every item of a short chat at once.
pub(crate) fn open_with<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    provider: Arc<dyn Provider>,
    launcher: Arc<ScriptedLauncher>,
) -> Opened<'a> {
    let (env, shell, cx) = open_mission_window(cx, label, Some(provider), launcher);
    cx.simulate_resize(size(px(1440.0), px(2400.0)));
    settle(cx);
    (env, shell, cx)
}

pub(crate) fn click(cx: &mut VisualTestContext, id: &str) {
    settle(cx);
    let at = cx.update(|window, _| window.find(id.to_owned()).bounds().center());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

pub(crate) fn ended(turn: TurnEnd) -> impl FnMut(&MainWindow) -> bool {
    move |this| this.agent.turn == AgentTurnState::Ended(turn)
}

/// Starts or ends the state of an Apply in progress.
pub(crate) fn hold_apply(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, held: bool) {
    cx.update(|_, cx| {
        shell.update(cx, |this, _| {
            this.resource_book.applying = held.then(|| Apply {
                resource: "Sat".to_owned(),
                step: ApplyStep::Checking,
            });
        });
    });
}

fn card_state(window: &MainWindow) -> Option<ApprovalState> {
    approval_card(window).map(|card| card.state)
}

#[gpui_kit::test]
fn retry_sends_the_failed_message_to_the_provider_once(cx: &mut TestAppContext) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(FailsOnce {
        calls: AtomicUsize::new(0),
        sent: Arc::clone(&sent),
    });
    let (_env, shell, cx) = open(cx, "controls-retry", provider);
    send(&shell, cx, "hi there");
    pump_until(cx, &shell, ended(TurnEnd::Error));
    click(cx, "agent-retry");
    pump_until(cx, &shell, ended(TurnEnd::Done));
    cx.update(|_, cx| assert!(has_text(shell.read(cx), "Second try.")));
    assert_eq!(*sent.lock().expect("sent"), vec!["hi there".to_owned()]);
}

#[gpui_kit::test]
fn open_providers_on_the_error_card_opens_provider_settings(cx: &mut TestAppContext) {
    let provider = Arc::new(FailsOnce {
        calls: AtomicUsize::new(0),
        sent: Arc::default(),
    });
    let (_env, shell, cx) = open(cx, "controls-providers", provider);
    send(&shell, cx, "hi");
    pump_until(cx, &shell, ended(TurnEnd::Error));
    click(cx, "agent-open-providers");
    cx.update(|_, cx| assert!(shell.read(cx).provider_settings_open()));
}

#[gpui_kit::test]
fn new_chat_waits_for_an_open_card_then_empties_the_chat(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply(
        "",
        vec![call("c1", "script_edit", edit_args())],
    )]);
    let (_env, shell, cx) = open(cx, "controls-new-chat", provider);
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    click(cx, "agent-new-chat");
    let id = cx.update(|_, cx| {
        let this = shell.read(cx);
        assert_eq!(card_state(this), Some(ApprovalState::Pending));
        approval_card(this).expect("card").id
    });
    click(cx, &format!("approval-refuse-{id}"));
    pump_until(cx, &shell, ended(TurnEnd::Done));
    click(cx, "agent-new-chat");
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert!(this.agent.items.is_empty());
        assert!(this.agent.history.is_empty());
    });
}

#[gpui_kit::test]
fn a_suggestion_sends_its_own_words(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply("Sure.", Vec::new())]);
    let (_env, shell, cx) = open(cx, "controls-suggestion", provider);
    let words = "Explain the mission sequence";
    // The test window has no saved provider and no engine to read commands, so the panel is
    // given both directly. The click then takes the same path as in the app.
    cx.update(|_, cx| {
        let panel = shell.read(cx).agent_panel().clone();
        panel.update(cx, |panel, cx| {
            let offer = ModelOffer {
                provider: ProviderKind::Claude,
                model: "test-model".to_owned(),
                has_key: true,
            };
            panel.set_model_choice(vec![offer], Some(ProviderKind::Claude), None, cx);
            panel.set_mission_context(Some("Alpha".to_owned()), vec![words.to_owned()], cx);
        });
    });
    click(cx, "agent-suggestion-0");
    pump_until(cx, &shell, ended(TurnEnd::Done));
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert_eq!(user_message_count(this), 1);
        assert!(this.agent.items.iter().any(
            |item| matches!(item, ConversationItem::UserMessage { text, .. } if text == words)
        ));
    });
}

fn pick_bypass(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let mode = PermissionMode::Bypass;
            this.on_agent_panel_event(&AgentPanelEvent::ModeChanged { mode }, cx);
        });
    });
    settle(cx);
}

/// With no banner, the chip is what keeps Bypass in view, and its menu is the way out.
#[gpui_kit::test]
fn the_chip_shows_bypass_and_its_menu_leaves_it(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open(cx, "controls-bypass", Script::provider(Vec::new()));
    pick_bypass(&shell, cx);
    cx.update(|window, _| {
        let chip = window.find("mode-menu-trigger").label().map(str::to_owned);
        assert_eq!(chip.as_deref(), Some("Permission mode: Bypass"));
        assert!(
            window.try_find("agent-bypass-banner").is_none(),
            "no banner"
        );
    });
    click(cx, "mode-menu-trigger");
    click(cx, "mode-menu-option-ask");
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let mode = *this.desired_agent_mode.lock().expect("mode");
        assert_eq!(mode, PermissionMode::Ask);
    });
}

/// The agent may name the run action by either spelling, and both are held.
#[gpui_kit::test]
fn a_run_asked_for_by_its_dotted_name_waits_for_an_apply_too(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply(
            "",
            vec![call("c1", "run.start", json!({ "path": "Alpha.script" }))],
        ),
        reply("Started.", Vec::new()),
    ]);
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_env, shell, cx) = open_with(cx, "controls-dotted", provider, Arc::clone(&launcher));
    pick_bypass(&shell, cx);
    hold_apply(&shell, cx, true);
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| {
        this.notice()
            .is_some_and(|text| text.contains("The agent's run starts when it ends"))
    });
    assert_eq!(launcher.launches(), 0, "the run waits for the Apply");
    hold_apply(&shell, cx, false);
    pump_until(cx, &shell, |this| has_text(this, "Started."));
    assert_eq!(launcher.launches(), 1);
}

/// Opens a window where the agent's edit waits behind an MCP card, refuses the MCP card and
/// waits for the agent's own. Gives the agent card's id.
fn queued_agent_card<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    folder: &TempFolder,
) -> (Opened<'a>, String) {
    let provider = Script::provider(vec![
        reply("", vec![call("a1", "script_edit", edit_args())]),
        reply("Done.", Vec::new()),
    ]);
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (env, shell, cx) = open_socket_window(cx, label, folder, Some(provider), launcher);
    cx.simulate_resize(size(px(1440.0), px(2400.0)));
    let mcp = edit_call(Client::connect(&folder.0));
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let mcp_id = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("MCP card");
    send(&shell, cx, "edit it");
    pump_until(cx, &shell, |this| this.mcp.deferred.len() == 1);
    decide(&shell, cx, &mcp_id, ApprovalDecision::Refuse);
    let _ = mcp.join();
    pump_until(cx, &shell, |this| {
        this.agent.pending_id().is_some_and(|id| id != mcp_id)
    });
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().map(str::to_owned));
    ((env, shell, cx), id.expect("agent card"))
}

#[gpui_kit::test]
fn a_queued_agent_card_keeps_its_undo_edit(cx: &mut TestAppContext) {
    let folder = TempFolder::new("queue-undo");
    let ((env, shell, cx), id) = queued_agent_card(cx, "controls-queue-undo", &folder);
    let before = edit_script(&env);
    click(cx, &format!("approval-allow-{id}"));
    pump_until(cx, &shell, ended(TurnEnd::Done));
    assert_ne!(edit_script(&env), before, "the edit was written");
    click(cx, &format!("approval-undo-{id}"));
    pump_until(cx, &shell, |_| edit_script(&env) == before);
}

#[gpui_kit::test]
fn a_denied_queued_agent_card_leaves_a_refused_row(cx: &mut TestAppContext) {
    let folder = TempFolder::new("queue-deny");
    let ((_env, shell, cx), id) = queued_agent_card(cx, "controls-queue-deny", &folder);
    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    pump_until(cx, &shell, ended(TurnEnd::Done));
    cx.update(|_, cx| {
        let states: Vec<_> = shell
            .read(cx)
            .agent
            .items
            .iter()
            .filter_map(|item| match item {
                ConversationItem::ToolCall(row) => Some(row.state),
                _ => None,
            })
            .collect();
        assert_eq!(states, [ToolCallState::Refused]);
    });
}

#[gpui_kit::test]
fn keep_planning_on_the_plan_card_stays_in_plan_mode(cx: &mut TestAppContext) {
    let plan = json!({ "plan": "1. Read the script." });
    let provider = Script::provider(vec![
        reply("", vec![call("p1", "propose_plan", plan)]),
        reply("The plan is ready.", Vec::new()),
    ]);
    let (_env, shell, cx) = open(cx, "controls-keep", provider);
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let mode = PermissionMode::Plan;
            this.on_agent_panel_event(&AgentPanelEvent::ModeChanged { mode }, cx);
        });
    });
    send(&shell, cx, "plan it");
    pump_until(cx, &shell, ended(TurnEnd::Done));
    click(cx, "plan-keep-p1");
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert_eq!(this.agent.mode, PermissionMode::Plan);
        assert!(this.agent.items.iter().any(|item| matches!(
            item,
            ConversationItem::Plan(plan) if plan.status == PlanStatus::KeptPlanning
        )));
    });
}

#[gpui_kit::test]
fn undo_edit_on_the_card_puts_the_script_back(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![
        reply("", vec![call("c1", "script_edit", edit_args())]),
        reply("Edited.", Vec::new()),
    ]);
    let (env, shell, cx) = open(cx, "controls-undo", provider);
    let before = edit_script(&env);
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| approval_card(shell.read(cx)).expect("card").id);
    click(cx, &format!("approval-allow-{id}"));
    pump_until(cx, &shell, ended(TurnEnd::Done));
    assert_ne!(edit_script(&env), before, "the edit was written");
    click(cx, &format!("approval-undo-{id}"));
    pump_until(cx, &shell, |_| edit_script(&env) == before);
}

/// A clean run is `edit` class (docs/security.md), so the allowance covers it too. With no
/// card to hold it, such a run waits at the session's own gate while an Apply is in progress.
#[gpui_kit::test]
fn a_session_allowance_covers_edits_and_clean_runs_which_still_wait_for_an_apply(
    cx: &mut TestAppContext,
) {
    let again = json!({
        "path": "Alpha.script",
        "old_text": "Create Spacecraft Sat2;",
        "new_text": "Create Spacecraft Sat3;",
    });
    let provider = Script::provider(vec![
        reply("", vec![call("c1", "script_edit", edit_args())]),
        reply("First.", Vec::new()),
        reply("", vec![call("c2", "script_edit", again)]),
        reply("Second.", Vec::new()),
        reply(
            "",
            vec![call("c3", "run_start", json!({ "path": "Alpha.script" }))],
        ),
        reply("Started.", Vec::new()),
    ]);
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (env, shell, cx) = open_with(cx, "controls-session", provider, Arc::clone(&launcher));
    send(&shell, cx, "rename the satellite");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| approval_card(shell.read(cx)).expect("card").id);
    click(cx, &format!("approval-session-{id}"));
    pump_until(cx, &shell, ended(TurnEnd::Done));
    cx.update(|_, cx| {
        let state = card_state(shell.read(cx));
        assert_eq!(state, Some(ApprovalState::AllowedForSession));
    });

    send(&shell, cx, "rename it again");
    pump_until(cx, &shell, |this| has_text(this, "Second."));
    pump_until(cx, &shell, ended(TurnEnd::Done));
    assert!(
        edit_script(&env).contains("Sat3;"),
        "the second edit did not ask"
    );

    hold_apply(&shell, cx, true);
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| {
        this.notice()
            .is_some_and(|text| text.contains("The agent's run starts when it ends"))
    });
    assert_eq!(launcher.launches(), 0, "the run waits for the Apply");
    hold_apply(&shell, cx, false);
    pump_until(cx, &shell, |this| has_text(this, "Started."));
    assert_eq!(launcher.launches(), 1);
}

#[gpui_kit::test]
fn a_run_card_cannot_be_allowed_while_an_apply_is_in_progress(cx: &mut TestAppContext) {
    let provider = Script::provider(vec![reply(
        "",
        vec![call("c1", "run_start", json!({ "path": "Alpha.script" }))],
    )]);
    let (_env, shell, cx) = open(cx, "controls-apply", provider);
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| approval_card(shell.read(cx)).expect("card").id);
    hold_apply(&shell, cx, true);
    click(cx, &format!("approval-allow-{id}"));
    cx.update(|_, cx| {
        let this = shell.read(cx);
        assert_eq!(card_state(this), Some(ApprovalState::Pending));
        assert_eq!(this.agent.pending_id(), Some(id.as_str()));
    });
    hold_apply(&shell, cx, false);
    click(cx, &format!("approval-allow-{id}"));
    pump_until(cx, &shell, ended(TurnEnd::Done));
    cx.update(|_, cx| {
        let state = card_state(shell.read(cx));
        assert_eq!(state, Some(ApprovalState::Allowed));
    });
}
