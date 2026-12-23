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
use ui::components::{AgentPanelEvent, AgentTurnState, ApprovalDecision, ApprovalRequest, TurnEnd};

#[path = "agent_tokens.rs"]
mod agent_tokens;
pub(crate) mod permissions;
mod plan;
mod question;
mod thinking;

use crate::{
    agent_chat::PendingApproval,
    agent_jobs::{
        WorkerJob, approval_request_for, approve_on_session, resolve_provider, stop_session_work,
    },
    agent_relay::{reject_in_session, relay_events},
    agent_spawn::{spawn_run_follower, spawn_session_thread, stop_wait, turn_tools},
    provider_settings_store::ProviderStorage,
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

#[cfg(not(test))]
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
            move || resolve_provider(storage, injected),
            move |this, resolved, cx| {
                let job = StartJob {
                    generation,
                    session,
                    messages,
                };
                this.agent_begin_session(job, resolved, cx);
            },
        ));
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
        let (events_tx, events_rx) = mpsc::unbounded_channel::<SessionEvent>();
        let (done_tx, done_rx) = oneshot::channel::<Result<SessionOutcome, String>>();
        let link = SessionLink {
            events: events_tx,
            stop: stop.clone(),
        };
        let worker = WorkerJob {
            session: Arc::clone(&job.session),
            provider,
            tools: Arc::clone(&tools),
            messages: job.messages,
            desired: Arc::clone(&self.desired_agent_mode),
        };
        // The session runs on its own thread. The interface thread only receives its events.
        let spawned = spawn_session_thread(worker, link, done_tx, Arc::clone(&running));
        if !spawned {
            self.agent_fail_turn("The agent could not start its session thread.", cx);
            return;
        }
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
            return;
        }
        // An MCP card on screen owns the pending slot. The agent's own events must not clear it.
        let mcp_owned = self.mcp.card.as_ref().map(|ask| PendingApproval {
            request_id: ask.id.clone(),
        });
        if let SessionEvent::TextDelta(delta) = &event {
            // Only the trailing text row grows. The rest of the conversation is not rebuilt.
            let delta = delta.clone();
            self.agent.apply(event);
            if mcp_owned.is_some() {
                self.agent.pending = mcp_owned;
            }
            self.agent_panel
                .update(cx, |panel, cx| panel.append_agent_text(&delta, cx));
            return;
        }
        let approval = match &event {
            SessionEvent::ApprovalNeeded { request_id, .. } => Some(request_id.clone()),
            _ => None,
        };
        self.agent.apply(event);
        if mcp_owned.is_some() {
            self.agent.pending = mcp_owned;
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

    /// Shows the problems a stop found, so a run that may still be going is never silent.
    fn report_stop_problems(&mut self, problems: &[String], cx: &mut Context<Self>) {
        if problems.is_empty() {
            return;
        }
        for problem in problems {
            self.agent.notice(problem);
        }
        self.agent_render(cx);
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

    fn agent_answer(&mut self, id: &str, decision: ApprovalDecision, cx: &mut Context<Self>) {
        if self.mcp_card_is(id) {
            self.mcp_answer(id, decision, cx);
            self.agent_refresh_rows(cx);
            return;
        }
        if !self.agent.answer(id, decision) {
            return;
        }
        self.agent_answer_routed(id, decision, cx);
        // Whatever the answer did, the slot is free now: show the next queued request.
        self.mcp_advance(cx);
    }

    /// Sends the agent's answer to the live session, or does nothing when no session is live.
    fn agent_answer_routed(
        &mut self,
        id: &str,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = self.agent_live.as_ref() else {
            return;
        };
        let session = Arc::clone(&live.session);
        let desk = live.desk.clone();
        let request_id = id.to_owned();
        match decision {
            ApprovalDecision::Allow | ApprovalDecision::AllowEditsForSession => {
                let grant = decision == ApprovalDecision::AllowEditsForSession;
                // The approval runs on the session thread, never on the interface thread.
                let reject_session = Arc::clone(&session);
                let reject_id = request_id.clone();
                let rows_session = Arc::clone(&session);
                let (done_tx, done_rx) = futures::channel::oneshot::channel();
                let accepted = desk.approve(
                    id,
                    Box::pin(async move {
                        let outcome = approve_on_session(&session, &request_id, grant);
                        // Tells the window that the approval ran, so it can read the lists again.
                        let _ = done_tx.send(());
                        outcome
                    }),
                );
                if !accepted {
                    // The desk no longer holds this request: the session must not wait for it.
                    reject_in_session(cx, reject_session, reject_id);
                }
                self.agent_refresh_rows_after(done_rx, rows_session, cx);
            }
            ApprovalDecision::Refuse => {
                desk.reject(id);
                background_then(cx, move || session.reject(&request_id), |_, _, _| {}).detach();
            }
        }
        self.agent_render(cx);
    }

    /// Ends the live session: stops it, rejects its pending requests and stops the runs it
    /// started. Work runs off the interface thread.
    pub(crate) fn agent_stop(&mut self, cx: &mut Context<Self>) {
        self.agent_generation += 1;
        self.agent_start_task = None;
        self.agent_card_task = None;
        self.mcp.deferred.clear();
        // An MCP card on screen belongs to the socket, not to this session.
        if self.mcp.card.is_none() {
            self.agent.withdraw_pending();
        }
        if self.agent.is_busy() {
            self.agent.turn = AgentTurnState::Ended(TurnEnd::Stopped);
        }
        self.agent.withdraw_question();
        if let Some(live) = self.agent_live.take() {
            live.stop.stop();
            live.desk.cancel_all();
            live.questions.cancel_all();
            live.views.desk.cancel_all();
            let session = live.session;
            let tools = live.tools;
            let running = live.running;
            let wait = stop_wait(cx);
            // Detached: the stop work must finish even if the window moves on. Problems are
            // shown in the panel, so a run that may still be going is never silent.
            background_then(
                cx,
                move || stop_session_work(&session, &tools, &running, wait),
                |this, problems: Vec<String>, cx| this.report_stop_problems(&problems, cx),
            )
            .detach();
        }
        self.mcp_advance(cx);
        self.agent_render(cx);
    }

    /// Called when a different mission is opened: stops the session and clears the chat.
    pub(crate) fn agent_switch_mission(&mut self, cx: &mut Context<Self>) {
        self.mcp_stop(cx);
        self.agent_stop(cx);
        self.agent.clear();
        self.agent_render(cx);
        self.agent_show_tokens(cx);
    }

    /// Called on app quit, so nothing keeps running unseen.
    pub(crate) fn agent_on_quit(&mut self, cx: &mut Context<Self>) {
        self.mcp_stop(cx);
        self.agent_stop(cx);
    }
}

/// What a send needs once the provider has been resolved.
struct StartJob {
    generation: u64,
    session: Arc<ActionSession>,
    messages: Vec<Message>,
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
