//! Connects the MCP socket to the window, for the open mission.
//!
//! A socket starts when a mission opens and stops when the mission changes or the window
//! closes. An MCP request that needs approval is shown as one card in the agent panel, in the
//! same slot as an agent request, so only one card is on screen. Requests that wait for the
//! slot queue up. Runs an MCP client starts are followed in the window whether or not they
//! needed an approval, and they stop with the mission. Blocking work runs off the interface
//! thread.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use app_core::audit::Actor;
use gpui_kit::{Context, Task};
use mcp::Verdict;
use tokio::sync::mpsc;
use ui::components::{ApprovalDecision, ApprovalRequest};

use crate::{
    agent_chat::PendingApproval,
    agent_jobs::approval_request_for,
    agent_wiring::background_then,
    mcp_approval::{McpAsk, McpEvent, approved_run},
    mcp_socket::{
        SocketJob, SocketOutcome, SocketSlot, SocketStart, lock_slot, stop_older_sockets,
    },
    run_controller::stop_wait::run_stop_blocking,
    shell::MainWindow,
};

mod hold;

/// Starts every notice about a socket that cannot start. The error's own text follows it.
pub(crate) const START_FAILED_PREFIX: &str = "MCP clients cannot connect: ";
/// Shown when the app has no background runtime to serve the socket.
pub(crate) const NO_RUNTIME: &str =
    "MCP clients cannot connect: the app could not start its background runtime.";
/// The reason an MCP client sees when the user refuses its request.
pub(crate) const REFUSED_BY_USER: &str = "The user refused the request in the app.";
/// The reason an MCP client sees when its request is no longer pending.
pub(crate) const NO_LONGER_PENDING: &str = "The request is no longer pending.";
/// How often the window checks for runs an MCP client has started.
const FOLLOW_EVERY: Duration = Duration::from_millis(250);

/// Test-only: the folder the socket is made in. The app never sets it, so no test touches
/// the real MCP folder in the user's home.
#[cfg(test)]
pub struct McpFolderOverride(pub PathBuf);

#[cfg(test)]
impl gpui_kit::Global for McpFolderOverride {}

/// Test-only: a shorter time limit for an approval. The app keeps the server's default.
#[cfg(test)]
pub struct McpApprovalLimit(pub Duration);

#[cfg(test)]
impl gpui_kit::Global for McpApprovalLimit {}

/// The folder for the socket. Tests set one; with none, the app starts no socket.
#[cfg(test)]
fn socket_folder(cx: &gpui_kit::App) -> Option<PathBuf> {
    cx.try_global::<McpFolderOverride>()
        .map(|slot| slot.0.clone())
}

#[cfg(not(test))]
fn socket_folder(_: &gpui_kit::App) -> Option<PathBuf> {
    mcp::default_folder()
}

/// The approval time limit override, if a test set one.
#[cfg(test)]
fn approval_limit(cx: &gpui_kit::App) -> Option<Duration> {
    cx.try_global::<McpApprovalLimit>().map(|slot| slot.0)
}

#[cfg(not(test))]
fn approval_limit(_: &gpui_kit::App) -> Option<Duration> {
    None
}

/// The MCP state of the window: the socket for the open mission and the requests it holds.
#[derive(Default)]
pub(crate) struct McpState {
    runtime: Option<Arc<tokio::runtime::Runtime>>,
    /// The live socket. Only socket jobs touch it, one at a time, under this lock.
    slot: SocketSlot,
    /// Bumped on every start and stop. A job or event of an older value does nothing.
    current: Arc<AtomicU64>,
    relay: Option<Task<()>>,
    watch_task: Option<Task<()>>,
    card_task: Option<Task<()>>,
    /// The MCP request on screen. Its id is also the agent panel's pending id.
    pub(crate) card: Option<McpAsk>,
    pub(crate) queue: VecDeque<McpAsk>,
    /// Agent requests that arrived while a card was on screen, in order.
    pub(crate) deferred: VecDeque<String>,
    /// Runs an MCP client started that the window has followed.
    followed: Vec<String>,
}

impl McpState {
    /// The runtime that serves the socket. Made on first use.
    fn runtime(&mut self) -> Option<Arc<tokio::runtime::Runtime>> {
        if self.runtime.is_none() {
            let built = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .ok()?;
            self.runtime = Some(Arc::new(built));
        }
        self.runtime.clone()
    }

    fn generation(&self) -> u64 {
        self.current.load(Ordering::SeqCst)
    }

    /// Starts a new generation. Every older socket job is now stale.
    fn bump(&self) -> u64 {
        self.current.fetch_add(1, Ordering::SeqCst) + 1
    }
}

/// On window close the socket and runtime are not dropped on the interface thread: a helper
/// thread stops the socket, then drops the runtime, which waits for its running tasks.
impl Drop for McpState {
    fn drop(&mut self) {
        let Some(runtime) = self.runtime.take() else {
            return;
        };
        let socket = lock_slot(&self.slot).take();
        std::thread::spawn(move || {
            if let Some((_, socket)) = socket {
                runtime.block_on(socket.stop());
            }
            drop(runtime);
        });
    }
}

/// Checks for followed runs until the socket it watches is replaced or stopped.
async fn watch_mcp(
    this: gpui_kit::WeakEntity<MainWindow>,
    cx: &mut gpui_kit::AsyncApp,
    generation: u64,
) {
    loop {
        cx.background_executor().timer(FOLLOW_EVERY).await;
        let live = this.update(cx, |this, cx| this.mcp_tick(generation, cx));
        if !matches!(live, Ok(true)) {
            return;
        }
    }
}

/// Passes MCP events to the window until the socket's relay is dropped.
async fn relay_mcp(
    this: gpui_kit::WeakEntity<MainWindow>,
    cx: &mut gpui_kit::AsyncApp,
    generation: u64,
    mut events: mpsc::UnboundedReceiver<McpEvent>,
) {
    while let Some(event) = events.recv().await {
        if this
            .update(cx, |this, cx| this.mcp_event(generation, event, cx))
            .is_err()
        {
            return;
        }
    }
}

impl MainWindow {
    /// Restarts the socket for the open mission. The old socket is stopped before the new one
    /// starts, both on one background job, so two listeners never share the folder.
    pub(crate) fn mcp_sync(&mut self, cx: &mut Context<Self>) {
        self.mcp_stop(cx);
        let Some(session) = self.open_mission_session() else {
            return;
        };
        let Some(folder) = socket_folder(cx) else {
            return;
        };
        let Some(runtime) = self.mcp.runtime() else {
            self.set_notice(NO_RUNTIME, cx);
            return;
        };
        let generation = self.mcp.bump();
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        self.mcp.relay = Some(cx.spawn(async move |this, cx| {
            relay_mcp(this, cx, generation, events_rx).await;
        }));
        let job = SocketJob {
            generation,
            current: Arc::clone(&self.mcp.current),
            slot: Arc::clone(&self.mcp.slot),
            runtime,
            start: SocketStart {
                folder,
                session,
                desired: Arc::clone(&self.desired_agent_mode),
                events: events_tx,
                limit: approval_limit(cx),
            },
        };
        background_then(
            cx,
            move || job.run(),
            move |this, outcome, cx| this.mcp_started(generation, outcome, cx),
        )
        .detach();
    }

    /// Shows the outcome of a socket job. A stale job changes nothing.
    fn mcp_started(&mut self, generation: u64, outcome: SocketOutcome, cx: &mut Context<Self>) {
        let newest = generation == self.mcp.generation();
        match outcome {
            SocketOutcome::Live if newest => self.mcp_watch(cx),
            SocketOutcome::Failed(err) if newest => {
                self.set_notice(format!("{START_FAILED_PREFIX}{err}"), cx);
            }
            _ => {}
        }
        self.agent_render(cx);
    }

    /// Stops the socket and ends every MCP request it holds. Each request is refused by
    /// dropping it, so the server rejects it in the session. The runs MCP clients started in
    /// this session stop too, as agent runs do.
    pub(crate) fn mcp_stop(&mut self, cx: &mut Context<Self>) {
        let before = self.mcp.bump();
        self.mcp.relay = None;
        self.mcp.watch_task = None;
        self.mcp.followed.clear();
        self.mcp_drop_asks();
        if let Some(runtime) = self.mcp.runtime.clone() {
            // A plain thread: the socket stop waits on the runtime, not on the window.
            let slot = Arc::clone(&self.mcp.slot);
            drop(std::thread::spawn(move || {
                stop_older_sockets(&slot, &runtime, before);
            }));
        }
        self.mcp_stop_runs(cx);
        self.agent_render(cx);
    }

    /// Stops the runs MCP clients started in the open session, off the interface thread. A run
    /// that already ended gives an error, which is not reported.
    fn mcp_stop_runs(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.open_mission_session() else {
            return;
        };
        let ids: Vec<String> = session
            .started_runs()
            .into_iter()
            .filter(|started| started.actor == Actor::Mcp)
            .map(|started| started.run_id)
            .collect();
        if ids.is_empty() {
            return;
        }
        background_then(
            cx,
            move || {
                for id in &ids {
                    let _ = run_stop_blocking(&session, id);
                }
            },
            |_, (), _| {},
        )
        .detach();
    }

    /// Ends the MCP requests the window holds: the card on screen and the queue. Used by a
    /// stop and by a permission mode change, which drops the session's requests.
    pub(crate) fn mcp_drop_asks(&mut self) {
        self.mcp.queue.clear();
        self.mcp.deferred.clear();
        self.mcp.card_task = None;
        if self.mcp.card.take().is_some() {
            self.agent.withdraw_pending();
        }
    }

    /// True while an MCP client waits for the user's answer, on screen or in the queue.
    pub(crate) fn mcp_request_open(&self) -> bool {
        self.mcp.card.is_some() || !self.mcp.queue.is_empty()
    }

    /// True while any request waits for the user's answer, the agent's included.
    pub(crate) fn mcp_approval_open(&self) -> bool {
        self.mcp_request_open() || self.mcp_slot_busy() || !self.mcp.deferred.is_empty()
    }

    /// Puts the request on screen back after the chat was cleared under it.
    pub(crate) fn mcp_show_card_again(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.mcp.card.take() else {
            return;
        };
        self.mcp.card_task = None;
        self.mcp.queue.push_front(ask);
        self.mcp_advance(cx);
    }

    /// True when `id` is the MCP request on screen.
    pub(crate) fn mcp_card_is(&self, id: &str) -> bool {
        self.mcp.card.as_ref().is_some_and(|ask| ask.id == id)
    }

    /// True when the approval slot is taken by a card or a request on screen.
    pub(crate) fn mcp_slot_busy(&self) -> bool {
        self.mcp.card.is_some() || self.agent.pending_id().is_some()
    }

    fn mcp_event(&mut self, generation: u64, event: McpEvent, cx: &mut Context<Self>) {
        if generation != self.mcp.generation() {
            return;
        }
        match event {
            McpEvent::Ask(ask) => {
                self.mcp.queue.push_back(ask);
                self.mcp_advance(cx);
            }
            McpEvent::Withdraw(id) => self.mcp_withdraw(&id, cx),
            McpEvent::Hold(reply) => self.mcp_hold_run(reply, cx),
        }
    }

    /// Shows the next request when the slot is free: a deferred agent request first, then the
    /// oldest MCP request. The card itself is read off the interface thread.
    pub(crate) fn mcp_advance(&mut self, cx: &mut Context<Self>) {
        if self.mcp_slot_busy() {
            return;
        }
        while let Some(id) = self.mcp.deferred.pop_front() {
            if self.agent_live.is_some() {
                self.show_deferred_agent(id, cx);
                return;
            }
        }
        let Some(ask) = self.mcp.queue.pop_front() else {
            self.agent_render(cx);
            return;
        };
        let id = ask.id.clone();
        let session = Arc::clone(&ask.session);
        self.agent.pending = Some(PendingApproval {
            request_id: id.clone(),
        });
        self.mcp.card = Some(ask);
        self.agent_render(cx);
        self.mcp.card_task = Some(background_then(
            cx,
            move || approval_request_for(&session, &id),
            move |this, found, cx| this.mcp_card_ready(found, cx),
        ));
    }

    /// Shows the card read for the request on screen. A request with no card is refused.
    fn mcp_card_ready(&mut self, found: Option<(String, ApprovalRequest)>, cx: &mut Context<Self>) {
        let Some(current) = self.mcp.card.as_ref().map(|ask| ask.id.clone()) else {
            return;
        };
        match found {
            Some((id, mut card)) if id == current => {
                card.arguments
                    .push(("Source".to_owned(), "MCP client".to_owned()));
                self.agent.show_approval(card);
            }
            _ => {
                self.mcp_refuse_card(NO_LONGER_PENDING);
                self.mcp_advance(cx);
            }
        }
        self.agent_render(cx);
    }

    /// Refuses the card on screen with `reason` and clears it.
    fn mcp_refuse_card(&mut self, reason: &str) {
        self.mcp.card_task = None;
        if let Some(ask) = self.mcp.card.take() {
            let _ = ask.reply.send(Verdict::Refuse(reason.to_owned()));
        }
        self.agent.withdraw_pending();
    }

    /// Answers the MCP request on screen. Allow approves through the server, which awaits the
    /// run and returns its output to the client.
    pub(crate) fn mcp_answer(
        &mut self,
        id: &str,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        if !self.agent.answer(id, decision) {
            return;
        }
        let Some(ask) = self.mcp.card.take() else {
            return;
        };
        self.mcp.card_task = None;
        let verdict = match decision {
            ApprovalDecision::Refuse => Verdict::Refuse(REFUSED_BY_USER.to_owned()),
            ApprovalDecision::Allow => Verdict::Approve(approved_run(&ask, false)),
            ApprovalDecision::AllowEditsForSession => Verdict::Approve(approved_run(&ask, true)),
        };
        let _ = ask.reply.send(verdict);
        self.mcp_advance(cx);
        self.agent_render(cx);
    }

    /// Removes the card for a request the server withdrew. A queued one is removed too.
    fn mcp_withdraw(&mut self, id: &str, cx: &mut Context<Self>) {
        self.mcp.queue.retain(|ask| ask.id != id);
        if self.mcp_card_is(id) {
            self.mcp.card = None;
            self.mcp.card_task = None;
            self.agent.withdraw_pending();
            self.mcp_advance(cx);
        }
        self.agent_render(cx);
    }

    /// Shows an agent request that waited for the slot.
    fn show_deferred_agent(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(live) = self.agent_live.as_ref() else {
            return;
        };
        let session = Arc::clone(&live.session);
        let desk = live.desk.clone();
        let card_session = Arc::clone(&session);
        self.agent.pending = Some(PendingApproval {
            request_id: id.clone(),
        });
        self.agent_render(cx);
        self.agent_card_task = Some(background_then(
            cx,
            move || approval_request_for(&session, &id),
            move |this, card, cx| this.agent_card_ready(card, &card_session, &desk, cx),
        ));
    }

    /// Starts the window's check for runs MCP clients start. It ends when the socket is
    /// replaced or stopped.
    fn mcp_watch(&mut self, cx: &mut Context<Self>) {
        let generation = self.mcp.generation();
        self.mcp.watch_task = Some(cx.spawn(async move |this, cx| {
            watch_mcp(this, cx, generation).await;
        }));
    }

    /// One check of the watch. Returns `false` when the socket it watches was replaced or stopped.
    fn mcp_tick(&mut self, generation: u64, cx: &mut Context<Self>) -> bool {
        let live = self.mcp.generation() == generation;
        if live {
            self.mcp_follow_new(cx);
        }
        live
    }

    /// Follows, in start order, the runs MCP clients started that are not followed yet. A run
    /// that cannot be followed yet (another run is live) is tried again on the next check.
    fn mcp_follow_new(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.open_mission_session() else {
            return;
        };
        for started in session.started_runs() {
            if started.actor != Actor::Mcp || self.mcp.followed.contains(&started.run_id) {
                continue;
            }
            if !self.follow_agent_run(started.run_id.clone(), cx) {
                break;
            }
            self.mcp.followed.push(started.run_id);
        }
    }
}

#[cfg(test)]
pub(crate) fn mcp_socket_started(window: &MainWindow) -> bool {
    lock_slot(&window.mcp.slot).is_some()
}

#[cfg(test)]
pub(crate) fn mcp_card_id(window: &MainWindow) -> Option<String> {
    window.mcp.card.as_ref().map(|ask| ask.id.clone())
}

#[cfg(test)]
pub(crate) fn mcp_queued(window: &MainWindow) -> usize {
    window.mcp.queue.len()
}
