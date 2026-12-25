//! Blocking agent work, run off the interface thread: provider lookup, the session thread,
//! approval cards, stop work and the run follower. Nothing here touches gpui entities except
//! through `WeakEntity` updates in `follow_session_runs`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent::{ActionTools, SessionConfig, SessionLink, SessionOutcome, run_session};
use app_core::actions::{ActionError, ActionOutput, ActionSession};
use app_core::audit::Actor;
use providers::{Message, Provider};
use ui::components::{ApprovalRequest, PermissionMode};

use crate::agent_chat::AgentChat;
use crate::{
    agent_chat::{approval_card, panel_risk},
    agent_run_gate::{ApplyAsk, RunGate},
    agent_wiring::permissions::apply_desired_mode,
    provider_settings_store::ProviderStorage,
    run_controller::stop_wait::run_stop_blocking,
    shell::MainWindow,
};

/// How often the run follower checks for runs the session started. It has no check limit: it
/// ends with its mission, or when the session is finished and every run is followed.
const WATCH_EVERY: Duration = Duration::from_millis(250);
/// How long a stop waits for the session thread to finish, and how often it looks meanwhile.
pub(crate) const SESSION_STOP_WAIT: Duration = Duration::from_secs(15);
const STOP_POLL: Duration = Duration::from_millis(50);

/// Everything the session thread needs. Built on the interface thread, used on the session thread.
pub(crate) struct WorkerJob {
    pub(crate) session: Arc<ActionSession>,
    pub(crate) provider: Arc<dyn Provider>,
    pub(crate) tools: Arc<ActionTools>,
    pub(crate) messages: Vec<Message>,
    /// The chat has no tool call yet: the agent's "Allow edits for this session" is dropped
    /// first.
    pub(crate) new_chat: bool,
    pub(crate) desired: Arc<Mutex<PermissionMode>>,
    /// Asks the window to say when no Apply is in progress, before a run starts.
    pub(crate) apply_ask: ApplyAsk,
}

/// Loads the saved provider. Blocking: call it off the interface thread.
pub(crate) fn resolve_provider(
    storage: Option<ProviderStorage>,
    injected: Option<Arc<dyn Provider>>,
) -> Result<Arc<dyn Provider>, String> {
    if let Some(provider) = injected {
        return Ok(provider);
    }
    let Some(storage) = storage else {
        return Err("Provider settings storage is not set up. Open Settings to set it up.".into());
    };
    let document = storage
        .settings
        .load()
        .map_err(|err| format!("Saved settings could not be read: {err}."))?;
    let Some(selected) = document.selected.clone() else {
        return Err(
            "No provider is selected. Open Settings, choose a provider and save its key.".into(),
        );
    };
    let Some(saved) = document.providers.iter().find(|saved| saved.id == selected) else {
        return Err("The selected provider is not saved. Open Settings and save it again.".into());
    };
    let provider = providers::build_provider(saved, storage.keys.as_ref()).map_err(|err| {
        format!("The provider could not start: {err}. Open Settings to check it.")
    })?;
    Ok(Arc::new(provider))
}

/// Approves on the session thread: optionally grants edits for the session, then runs the action.
pub(crate) fn approve_on_session(
    session: &ActionSession,
    request_id: &str,
    grant_edits: bool,
) -> Result<ActionOutput, ActionError> {
    if grant_edits {
        let _ = session.allow_edit_for_session();
    }
    session.approve(request_id)
}

/// Runs one session on the current thread. Returns the outcome, or the reason it could not start.
pub(crate) fn run_worker(job: &WorkerJob, link: &SessionLink) -> Result<SessionOutcome, String> {
    apply_desired_mode(Arc::clone(&job.session), Arc::clone(&job.desired))?;
    // Before the first tool call, so a chat that looks new never edits or runs without a card.
    if job.new_chat {
        job.session
            .revoke_session_allowance(Actor::Agent)
            .map_err(|err| format!("The agent could not drop the earlier allowance: {err}."))?;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("The agent runtime could not start: {err}."))?;
    let config = SessionConfig::default();
    let tools = RunGate::new(
        Arc::clone(&job.tools),
        link.stop.clone(),
        job.apply_ask.clone(),
    );
    Ok(runtime.block_on(run_session(
        job.provider.as_ref(),
        &tools,
        job.messages.clone(),
        &config,
        link,
    )))
}

/// Finds a pending request and builds its card. Blocking: call it off the interface thread.
pub(crate) fn approval_request_for(
    session: &ActionSession,
    request_id: &str,
) -> Option<(String, ApprovalRequest)> {
    let pending = session.pending_requests().ok()?;
    let request = pending.iter().find(|request| request.id == request_id)?;
    // The risk is the one the permission check used (`PendingRequest::risk`). For a run start
    // it is the class after the pre-run check, so a clean check shows `edit`, not `external`.
    Some((
        request.id.clone(),
        approval_card(request, panel_risk(request.risk)),
    ))
}

/// Rejects the pending requests, then stops every run the session starts. A run whose start
/// completes after an earlier read is still stopped: the reads go on until the session thread
/// has finished. Waits at most `wait`. Returns the problems to report.
pub(crate) fn stop_session_work(
    session: &Arc<ActionSession>,
    tools: &ActionTools,
    running: &AtomicBool,
    wait: Duration,
) -> Vec<String> {
    let mut problems = Vec::new();
    if let Ok(pending) = session.pending_requests() {
        for request in pending {
            if let Err(err) = session.reject(&request.id) {
                problems.push(err.to_string());
            }
        }
    }
    let deadline = Instant::now() + wait;
    let mut stopped: Vec<String> = Vec::new();
    loop {
        // Read the flag first: a run started before the thread ended is seen in this pass.
        let finished = !running.load(Ordering::SeqCst);
        for run_id in tools.started_runs() {
            if stopped.contains(&run_id) {
                continue;
            }
            stopped.push(run_id.clone());
            if let Err(err) = run_stop_blocking(session, &run_id) {
                problems.push(err);
            }
        }
        if finished {
            return problems;
        }
        if Instant::now() >= deadline {
            problems.push(
                "The agent session did not finish after stop. A run it started may still be running. Check the run status."
                    .to_owned(),
            );
            return problems;
        }
        std::thread::sleep(STOP_POLL);
    }
}

/// Follows, in order, the runs one session starts, for as long as its mission is open. Each run
/// is followed once. A run that cannot be followed yet (another run is live) is tried again on
/// the next check. The follower ends when the mission changes (or the window closes), or when
/// the session has finished and every run is followed.
pub(crate) async fn follow_session_runs(
    this: gpui_kit::WeakEntity<MainWindow>,
    cx: &mut gpui_kit::AsyncApp,
    tools: Arc<ActionTools>,
    running: Arc<AtomicBool>,
    generation: u64,
) {
    let bg = cx.background_executor().clone();
    let mut next = 0;
    loop {
        if !mission_still_open(&this, cx, generation) {
            return;
        }
        let worker = Arc::clone(&tools);
        let runs = bg.spawn(async move { worker.started_runs() }).await;
        while let Some(run_id) = runs.get(next).cloned() {
            if !follow_if_wanted(&this, cx, generation, run_id) {
                break;
            }
            next += 1;
        }
        let finished = !running.load(Ordering::SeqCst);
        if finished && next >= runs.len() {
            return;
        }
        bg.timer(WATCH_EVERY).await;
    }
}

/// Follows `run_id` in the window, if the mission that asked for it is still open. Returns
/// `true` when the run is now followed.
fn follow_if_wanted(
    this: &gpui_kit::WeakEntity<MainWindow>,
    cx: &mut gpui_kit::AsyncApp,
    generation: u64,
    run_id: String,
) -> bool {
    this.update(cx, |this, cx| {
        this.agent_generation == generation && this.follow_agent_run(run_id, cx)
    })
    .unwrap_or(false)
}

/// True while the mission that `generation` names is still open. A session's turn may already
/// have ended: its runs are still followed then, so they stay visible and stoppable. Stop and
/// mission switch bump the generation, which ends the follower.
fn mission_still_open(
    this: &gpui_kit::WeakEntity<MainWindow>,
    cx: &mut gpui_kit::AsyncApp,
    generation: u64,
) -> bool {
    this.update(cx, |this, _| this.agent_generation == generation)
        .unwrap_or(false)
}

impl AgentChat {
    /// True while a session thread is still running, stopped or not.
    pub fn session_thread_running(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|running| running.load(Ordering::SeqCst))
    }
}
