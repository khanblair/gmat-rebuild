//! Connects the agent panel to the agent loop, for the window.
//!
//! A send resolves the saved provider off the interface thread, then runs one session on
//! its own thread with a small tokio runtime. Session events come back to the interface
//! thread tagged with the session's generation, and events for an older generation are
//! dropped. Approvals, stop and mode changes reach the session through the same
//! generation check. Stop, a mission switch and app quit all end the live session the same way.
//! The blocking work itself is in `agent_jobs`.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use agent::{
    ActionTools, ApprovalDesk, DEFAULT_SYSTEM_PROMPT, QuestionDesk, SessionEvent, SessionLink,
    SessionOutcome, StopHandle,
};
use app_core::actions::ActionSession;
use gpui_kit::{Context, Task};
use providers::{Message, Provider};
use tokio::sync::{mpsc, oneshot};
use ui::components::{
    AgentPanelEvent, AgentTurnState, ApprovalDecision, ApprovalRequest, ConversationItem,
    ProviderKind,
};

#[path = "agent_tokens.rs"]
mod agent_tokens;
mod answer;
pub(crate) mod permissions;
mod plan;
mod question;
mod stop;
mod thinking;

use crate::{
    agent_chat::PendingApproval,
    agent_jobs::{WorkerJob, approval_request_for, resolve_provider},
    agent_relay::{reject_in_session, relay_events},
    agent_run_gate::answer_apply_asks,
    agent_spawn::{spawn_run_follower, spawn_session_thread, turn_tools},
    provider_settings_store::{ProviderStorage, adopt_default_model},
    shell::MainWindow,
    view_wiring::{ViewLink, start_view_link},
};

/// Test-only provider used in place of the saved one. The app never sets it.
#[cfg(test)]
pub struct AgentProviderOverride(pub Arc<dyn Provider>);

#[cfg(test)]
impl gpui_kit::Global for AgentProviderOverride {}

/// Message shown when no mission is open.
pub const NO_MISSION_MESSAGE: &str = "Open a mission first. The agent works on the open mission.";

/// Shown when a send comes before the stopped session's thread has finished.
pub const PREVIOUS_STILL_STOPPING: &str =
    "The last session is still stopping. Wait a moment, then send again.";

/// The session that is running now.
pub struct LiveTurn {
    pub session: Arc<ActionSession>,
    pub stop: StopHandle,
    pub desk: ApprovalDesk,
    /// Where the agent's questions wait for the user's answer.
    pub questions: QuestionDesk,
    /// Where the agent's view requests wait for the window's answer.
    pub views: ViewLink,
    pub tools: Arc<ActionTools>,
    /// True while the session thread runs. Stop waits on it.
    pub running: Arc<AtomicBool>,
    /// Forwards events to the window. Dropping it stops the forwarding.
    _forward: Task<()>,
}

/// The test provider, when a test set one. Always `None` in the app.
#[cfg(test)]
fn injected_provider(cx: &gpui_kit::App) -> Option<Arc<dyn Provider>> {
    cx.try_global::<AgentProviderOverride>()
        .map(|slot| Arc::clone(&slot.0))
}

/// A `driver` build only ever gets the scripted provider, so it opens no connection.
#[cfg(all(not(test), feature = "driver"))]
fn injected_provider(_: &gpui_kit::App) -> Option<Arc<dyn Provider>> {
    Some(crate::driver_provider::scripted())
}

#[cfg(all(not(test), not(feature = "driver")))]
fn injected_provider(_: &gpui_kit::App) -> Option<Arc<dyn Provider>> {
    None
}

impl MainWindow {
    /// Routes one event from the agent panel.
    pub(crate) fn on_agent_panel_event(&mut self, event: &AgentPanelEvent, cx: &mut Context<Self>) {
        match event {
            AgentPanelEvent::SendMessage { text } => self.agent_send(text.clone(), cx),
            AgentPanelEvent::StopTurn => self.agent_stop(cx),
            AgentPanelEvent::ModeChanged { mode } => self.agent_set_mode(*mode, cx),
            AgentPanelEvent::RemoveSessionAllowance { key } => {
                self.agent_remove_allowance(key, cx);
            }
            AgentPanelEvent::RuleChanged { action, rule } => {
                self.agent_change_rule(action, *rule, cx);
            }
            AgentPanelEvent::ThinkingEffortChanged { effort } => {
                self.agent_set_thinking_effort(*effort, cx);
            }
            AgentPanelEvent::ApprovalAction { id, decision } => {
                self.agent_answer(id, *decision, cx);
            }
            AgentPanelEvent::QuestionAnswered { id, answer } => {
                self.agent_question_answer(id, answer, cx);
            }
            AgentPanelEvent::PlanAnswered { id, approved } => {
                self.agent_plan_answer(id, *approved, cx);
            }
            AgentPanelEvent::ToggleToolCall { .. } => {}
            AgentPanelEvent::UndoEdit { .. } => self.agent_undo_edit(event, cx),
            AgentPanelEvent::Retry => self.agent_retry(cx),
            AgentPanelEvent::NewChat => self.agent_new_chat(cx),
        }
    }

    /// Ends the turn with a message and redraws the agent panel.
    fn agent_fail_turn(&mut self, message: &str, cx: &mut Context<Self>) {
        self.agent.fail_turn(message);
        self.agent_render(cx);
    }

    fn agent_send(&mut self, text: String, cx: &mut Context<Self>) {
        let text = text.trim().to_owned();
        if text.is_empty() || self.agent.is_busy() {
            return;
        }
        let Some(session) = self.open_mission_session() else {
            self.agent.notice(NO_MISSION_MESSAGE);
            self.agent_render(cx);
            return;
        };
        if self.agent.session_thread_running() {
            // The stopped session still has a tool running on this ActionSession.
            self.agent.notice(PREVIOUS_STILL_STOPPING);
            self.agent_render(cx);
            return;
        }
        // Before its first tool call a chat cannot hold an allowance of its own, so any the
        // agent still has came from an earlier chat. This also covers a first turn that failed.
        let new_chat =
            !(self.agent.items.iter()).any(|item| matches!(item, ConversationItem::ToolCall(_)));
        if new_chat {
            self.agent_remove_allowance("agent", cx);
        }
        self.agent.begin_turn(&text);
        self.agent_render(cx);
        self.agent_load_thinking_effort(cx);

        let mut messages = self.agent.history.clone();
        if messages.is_empty() {
            messages.push(Message::System(DEFAULT_SYSTEM_PROMPT.to_owned()));
        }
        messages.push(Message::User(text));

        self.agent_generation += 1;
        let generation = self.agent_generation;
        let storage = cx.try_global::<ProviderStorage>().cloned();
        let injected = injected_provider(cx);
        self.agent_start_task = Some(background_then(
            cx,
            move || resolve_for_send(storage, injected),
            move |this, (resolved, adopted), cx| {
                if let Some((provider, model)) = adopted {
                    this.agent_show_model(provider, model, cx);
                }
                let job = StartJob {
                    generation,
                    session,
                    messages,
                    new_chat,
                };
                this.agent_begin_session(job, resolved, cx);
            },
        ));
    }

    /// Shows the model the app saved for a provider that had none.
    fn agent_show_model(&mut self, provider: ProviderKind, model: String, cx: &mut Context<Self>) {
        self.provider_settings.update(cx, |view, cx| {
            if let Some(mut entry) = view.state().entry(provider).cloned() {
                entry.model = model;
                view.set_entry(entry, cx);
            }
        });
    }

    pub(crate) fn open_mission_session(&self) -> Option<Arc<ActionSession>> {
        self.runner
            .as_ref()
            .and_then(|runner| runner.active_session())
    }

    fn agent_begin_session(
        &mut self,
        job: StartJob,
        resolved: Result<Arc<dyn Provider>, String>,
        cx: &mut Context<Self>,
    ) {
        if job.generation != self.agent_generation {
            return;
        }
        let provider = match resolved {
            Ok(provider) => provider,
            Err(message) => {
                self.agent_fail_turn(&message, cx);
                return;
            }
        };
        let stop = StopHandle::new();
        let desk = ApprovalDesk::new();
        let questions = QuestionDesk::new();
        let running = Arc::new(AtomicBool::new(true));
        let views = start_view_link(cx, job.generation, Arc::clone(&running));
        let tools = turn_tools(&job.session, &desk, &stop, &questions, &views.desk);
        let (apply_ask, apply_asks) = mpsc::unbounded_channel();
        answer_apply_asks(cx, apply_asks);
        let worker = WorkerJob {
            session: Arc::clone(&job.session),
            provider,
            tools: Arc::clone(&tools),
            messages: job.messages,
            new_chat: job.new_chat,
            desired: Arc::clone(&self.desired_agent_mode),
            apply_ask,
        };
        let Some((events_rx, done_rx)) = start_worker(worker, &stop, &running) else {
            self.agent_fail_turn("The agent could not start its session thread.", cx);
            return;
        };
        self.agent.worker = Some(Arc::clone(&running));

        let generation = job.generation;
        let forward = cx.spawn(async move |this, cx| {
            relay_events(this, cx, generation, events_rx, done_rx).await;
        });
        // Every run the session starts is followed, whether or not it needed an approval.
        // Detached on purpose: it ends by itself (mission change, or its last check), and it
        // must keep going after the turn ends, when `agent_live` is cleared.
        spawn_run_follower(cx, Arc::clone(&tools), Arc::clone(&running), generation).detach();
        self.agent_live = Some(LiveTurn {
            session: job.session,
            stop,
            desk,
            questions,
            views,
            tools,
            running,
            _forward: forward,
        });
    }

    pub(crate) fn agent_event(
        &mut self,
        generation: u64,
        event: SessionEvent,
        cx: &mut Context<Self>,
    ) {
        if generation != self.agent_generation {
            return;
        }
        // One card at a time: an agent request waits while an MCP card or another card is up.
        if let SessionEvent::ApprovalNeeded { request_id, .. } = &event
            && self.mcp_slot_busy()
        {
            self.mcp.deferred.push_back(request_id.clone());
            self.agent_record_waiting(event, cx);
            return;
        }
        // An MCP card on screen owns the pending slot. The agent's own events must not clear it.
        let mcp_owned = self.mcp.card.as_ref().map(|ask| PendingApproval {
            request_id: ask.id.clone(),
        });
        let delta = match &event {
            SessionEvent::TextDelta(delta) => Some(delta.clone()),
            _ => None,
        };
        let approval = match &event {
            SessionEvent::ApprovalNeeded { request_id, .. } => Some(request_id.clone()),
            _ => None,
        };
        let thought = self.agent.is_thinking();
        self.agent.apply(event);
        if mcp_owned.is_some() {
            self.agent.pending = mcp_owned;
        }
        // Only the trailing text row grows. The rest of the conversation is not rebuilt,
        // except once when the text ends the reasoning, so its row shows how long it took.
        if let Some(delta) = delta.filter(|_| !thought) {
            self.agent_panel
                .update(cx, |panel, cx| panel.append_agent_text(&delta, cx));
            return;
        }
        self.agent_render(cx);
        let Some(request_id) = approval else {
            return;
        };
        let Some(live) = self.agent_live.as_ref() else {
            return;
        };
        let session = Arc::clone(&live.session);
        let desk = live.desk.clone();
        let card_session = Arc::clone(&session);
        self.agent_card_task = Some(background_then(
            cx,
            move || approval_request_for(&session, &request_id),
            move |this, card, cx| this.agent_card_ready(card, &card_session, &desk, cx),
        ));
    }

    /// Records the tool call of a card that waits its turn, as for a card shown at once, so
    /// it has "Undo edit" and a denied row reads as denied. The card on screen stays.
    fn agent_record_waiting(&mut self, event: SessionEvent, cx: &mut Context<Self>) {
        let shown = self.agent.pending.take();
        self.agent.apply(event);
        self.agent.pending = shown;
        self.agent_render(cx);
    }

    /// Shows the card for the request on screen. A request with no card is refused in the
    /// desk and in the session, so nothing is left waiting.
    pub(crate) fn agent_card_ready(
        &mut self,
        card: Option<(String, ApprovalRequest)>,
        session: &Arc<ActionSession>,
        desk: &ApprovalDesk,
        cx: &mut Context<Self>,
    ) {
        match card {
            Some((id, card)) if self.agent.pending_id() == Some(id.as_str()) => {
                self.agent.show_approval(card);
            }
            _ => self.refuse_pending_without_card(session, desk, cx),
        }
        self.agent_render(cx);
    }

    /// Refuses the request on screen in the desk and in the session.
    fn refuse_pending_without_card(
        &mut self,
        session: &Arc<ActionSession>,
        desk: &ApprovalDesk,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.agent.pending_id().map(str::to_owned) else {
            return;
        };
        self.agent.answer(&id, ApprovalDecision::Refuse);
        desk.reject(&id);
        reject_in_session(cx, Arc::clone(session), id);
        self.mcp_advance(cx);
    }

    pub(crate) fn agent_finished(
        &mut self,
        generation: u64,
        outcome: Result<SessionOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.agent_generation {
            return;
        }
        self.agent_live = None;
        // The turn is over, so no question on screen may still take an answer.
        self.agent.withdraw_question();
        self.mcp_advance(cx);
        match outcome {
            Ok(outcome) => {
                self.agent_add_tokens(outcome.reported_tokens, cx);
                self.agent.keep_history(outcome.messages);
            }
            Err(message) => self.agent.fail_turn(&message),
        }
        if self.agent.turn == AgentTurnState::Streaming
            || self.agent.turn == AgentTurnState::RunningTool
            || self.agent.turn == AgentTurnState::AwaitingApproval
            || self.agent.turn == AgentTurnState::AwaitingAnswer
        {
            self.agent
                .fail_turn("The agent session ended without a result.");
        }
        self.agent_render(cx);
    }
}

/// The provider, and the model the app had to save for it, if any.
type Resolved = (
    Result<Arc<dyn Provider>, String>,
    Option<(ProviderKind, String)>,
);

/// Gives the selected provider a model when it needs none from a list, then loads it.
/// Blocking: call it off the interface thread.
fn resolve_for_send(
    storage: Option<ProviderStorage>,
    injected: Option<Arc<dyn Provider>>,
) -> Resolved {
    let adopted = match storage.as_ref().filter(|_| injected.is_none()) {
        Some(storage) => match adopt_default_model(storage) {
            Ok(adopted) => adopted,
            Err(message) => return (Err(message), None),
        },
        None => None,
    };
    (resolve_provider(storage, injected), adopted)
}

/// What a send needs once the provider has been resolved.
struct StartJob {
    generation: u64,
    session: Arc<ActionSession>,
    messages: Vec<Message>,
    new_chat: bool,
}

type TurnEvents = mpsc::UnboundedReceiver<SessionEvent>;
type TurnOutcome = oneshot::Receiver<Result<SessionOutcome, String>>;

/// Runs the session on its own thread, so the interface thread only receives its events and
/// its outcome. `None` when the thread could not start.
fn start_worker(
    worker: WorkerJob,
    stop: &StopHandle,
    running: &Arc<AtomicBool>,
) -> Option<(TurnEvents, TurnOutcome)> {
    let (events_tx, events_rx) = mpsc::unbounded_channel();
    let (done_tx, done_rx) = oneshot::channel();
    let link = SessionLink {
        events: events_tx,
        stop: stop.clone(),
    };
    spawn_session_thread(worker, link, done_tx, Arc::clone(running)).then_some((events_rx, done_rx))
}

pub(crate) fn background_then<T, R>(
    cx: &mut Context<MainWindow>,
    job: impl FnOnce() -> R + Send + 'static,
    apply: impl FnOnce(&mut MainWindow, R, &mut Context<MainWindow>) -> T + 'static,
) -> Task<()>
where
    R: Send + 'static,
    T: 'static,
{
    let bg = cx.background_executor().clone();
    cx.spawn(async move |this, cx| {
        let value = bg.spawn(async move { job() }).await;
        let _ = this.update(cx, |this, cx| {
            apply(this, value, cx);
        });
    })
}
