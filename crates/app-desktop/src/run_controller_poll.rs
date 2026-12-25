//! Background polling, window-close, and quit coordination for `RunController`.

use std::collections::HashMap;
use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::run_progress::RunProgress;
use app_core::runs::{RunOutcome as CoreOutcome, RunRecord};
use gpui_kit::{App, AsyncApp, BackgroundExecutor, Context, Task, WeakEntity, Window};
use ui::components::{MessageListState, MessageRun, RunOutcome, RunPhase, RunStatus};

use crate::header_miss::miss_note;
use crate::record_sheet::achieve_tolerances;
use crate::record_sheet::run_duration;
use crate::run_config::{map_run_status, run_rows};
use crate::run_controller::{
    POLL_INTERVAL, PollOutcome, RunController, read_poll_once, read_progress_once,
};
use crate::script_gate::AfterConfirm;
use crate::script_pane::ScriptPane;
use crate::shell::MainWindow;

pub(crate) struct PollTarget {
    pub(crate) session: Arc<ActionSession>,
    pub(crate) epoch: u64,
    pub(crate) run_id: String,
}

impl MainWindow {
    /// Pauses or resumes the live run through `run.pause` or `run.resume`. The engine reports
    /// the new state in a run-state frame, so the status is not set here.
    pub fn pause_or_resume_run(&mut self, pause: bool, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        let target = runner
            .active_run
            .as_ref()
            .filter(|run| run.live)
            .map(|run| run.id.clone());
        let (Some(session), Some(run_id)) = (runner.session.clone(), target) else {
            return;
        };
        let action = if pause { "run.pause" } else { "run.resume" };
        if let Err(err) = session.run_as_user(action, serde_json::json!({ "run_id": run_id })) {
            runner.status_message = Some(err.to_string());
        }
        cx.notify();
    }

    pub(crate) fn start_poll_loop(&mut self, epoch: u64, run_id: String, cx: &mut Context<Self>) {
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        let Some(session) = runner.session.clone() else {
            return;
        };
        let bg = cx.background_executor().clone();
        let target = PollTarget {
            session,
            epoch,
            run_id,
        };
        let task = cx.spawn(
            async move |this, cx| {
                while poll_step(&this, cx, &bg, &target).await {}
            },
        );
        runner.poll_task = Some(task);
    }

    pub(crate) fn apply_poll_outcome(
        &mut self,
        epoch: u64,
        run_id: &str,
        poll: Result<PollOutcome, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(runner) = self.runner.as_ref() else {
            return false;
        };
        let matches_run = runner
            .active_run
            .as_ref()
            .is_some_and(|run| run.id == run_id);
        if runner.generation != epoch || !matches_run {
            return false;
        }
        let outcome = match poll {
            Ok(outcome) => outcome,
            Err(err) => return self.fail_poll(err, cx),
        };
        self.apply_poll_record(run_id, outcome, cx)
    }

    /// Applies the solver progress one poll read. Ignored unless the run is still
    /// the active run of this epoch, the same check the status read uses.
    pub(crate) fn apply_progress_read(
        &mut self,
        epoch: u64,
        run_id: &str,
        read: Result<RunProgress, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        let matches_run = runner
            .active_run
            .as_ref()
            .is_some_and(|run| run.id == run_id);
        if runner.generation != epoch || !matches_run {
            return;
        }
        match read {
            Ok(progress) => {
                if runner.apply_solver_progress(progress) {
                    cx.notify();
                }
            }
            Err(err) => runner.status_message = Some(err),
        }
    }

    fn fail_poll(&mut self, err: String, cx: &mut Context<Self>) -> bool {
        if let Some(runner) = self.runner.as_mut() {
            if let Some(run) = runner.active_run.as_mut() {
                run.live = false;
            }
            runner.poll_task = None;
            runner.status_message = Some("Run status unavailable".to_owned());
        }
        self.run_status = RunStatus::new(RunPhase::Ended(RunOutcome::RunError)).with_detail(err);
        cx.notify();
        false
    }

    fn apply_poll_record(
        &mut self,
        run_id: &str,
        outcome: PollOutcome,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(runner) = self.runner.as_mut() else {
            return false;
        };
        let (elapsed, mission_name) = match runner.active_run.as_mut() {
            Some(run) if run.id == run_id => {
                run.live = outcome.live;
                if run.started_utc.is_none() {
                    run.started_utc = Some(outcome.record.started.clone());
                }
                (
                    Some(run.started_instant.elapsed()),
                    run.mission_name.clone(),
                )
            }
            _ => return false,
        };
        if let Some(version) = outcome.record.engine_version.clone() {
            runner.engine_version = Some(version);
        }
        let blocked = runner.blocked_reason();
        let before = self.run_status.phase;
        // An ended run shows the duration its record holds, as the record view does.
        let elapsed = run_duration(&outcome.record)
            .filter(|_| !outcome.live)
            .or(elapsed);
        self.run_status = map_run_status(
            &outcome.record,
            outcome.live,
            elapsed,
            outcome.follow_error.as_deref(),
            blocked.as_deref(),
        );
        // A run that is no longer live is the last read, so the list refreshes even
        // when nothing new arrived.
        let mut changed = !outcome.live;
        changed |= runner.follow_phase(before, self.run_status.phase);
        match outcome.log {
            Ok(read) => changed |= runner.apply_run_log(run_id, &read),
            Err(err) => runner.status_message = Some(err),
        }
        let messages = run_rows(
            &outcome.record,
            outcome.live,
            outcome.follow_error.as_deref(),
        );
        changed |= runner.store_message_run(MessageRun {
            id: outcome.record.id.clone(),
            mission_name,
            started_at: outcome.record.started.clone(),
            messages,
        });
        if !outcome.live {
            runner.poll_task = None;
            runner.status_message = Some(self.run_status.phase.label().to_owned());
        }
        self.follow_run_script(&outcome.record, outcome.live, cx);
        self.refresh_after_poll(outcome.live, changed, cx);
        if !outcome.live {
            self.summary_run_ended(cx);
        }
        outcome.live
    }

    /// Keeps the script of a live run, and for an ended one notes what it missed and marks the
    /// script with its result.
    fn follow_run_script(&mut self, record: &RunRecord, live: bool, cx: &mut Context<Self>) {
        let pane = self.mission_pane.clone();
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        if live {
            let shown = pane.read(cx);
            if runner.run_script.is_none() && shown.shows_saved_digest(&record.script_sha256, cx) {
                runner.run_script = Some(shown.editor().read(cx).text(cx).to_string());
            }
            return;
        }
        // The status read leaves the frames out of the record; they are read beside it.
        let progress = runner.solver_progress.as_ref();
        let progress = progress.unwrap_or(&record.solver_progress);
        runner.miss_note = header_note(record, progress, pane.read(cx), cx);
        pane.update(cx, |pane, cx| pane.apply_run_result(record, cx));
    }

    /// Refreshes the message list when the poll changed it, and the output list when the
    /// run is no longer live.
    fn refresh_after_poll(&mut self, live: bool, changed: bool, cx: &mut Context<Self>) {
        if changed {
            // A paused run sends nothing, so it does not say that it is receiving.
            let receiving = live && self.run_status.phase != RunPhase::Paused;
            self.refresh_messages(receiving, cx);
        }
        if !live {
            self.refresh_output(cx);
        }
        cx.notify();
    }

    /// Handles Cmd+Q (`Quit` action): stops any live, starting, or stopping run
    /// before closing the window and quitting the app.
    pub(crate) fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Quitting now would drop the edit without a word.
        if self.apply_holds("Quit again when it ends", cx) {
            return;
        }
        if !self.confirm_script_change(AfterConfirm::Quit, window, cx) {
            return;
        }
        if self.runner.is_none() {
            cx.quit();
            return;
        }
        if self.begin_shutdown(true, window, cx) {
            window.remove_window();
            cx.quit();
        }
    }

    /// Handles window close requests: stops any live, starting, or stopping run
    /// before allowing the window to close.
    pub(crate) fn handle_window_should_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.apply_holds("Close the window when it ends", cx) {
            return false;
        }
        // Unsaved script text is asked about first; Cancel leaves the agent and runs alone.
        if !self.confirm_script_change(AfterConfirm::CloseWindow, window, cx) {
            return false;
        }
        // The agent stops on close, even when no run runner exists.
        self.agent_on_quit(cx);
        if self.runner.is_none() {
            return true;
        }
        self.begin_shutdown(false, window, cx)
    }

    /// Handles app-level quit (`cx.on_app_quit` / `cx.shutdown()`) so quits that
    /// bypass the `Quit` action still wait for any live or starting run to stop.
    pub(crate) fn begin_app_quit(&mut self, cx: &mut Context<Self>) -> Task<()> {
        // Every open script pane keeps its unsaved text, shown or not.
        let snapshots: Vec<_> = self
            .script_panes()
            .iter()
            .filter_map(|pane| pane.read(cx).recovery_snapshot(cx))
            .collect();
        for (path, mission, text) in snapshots {
            if let Err(error) = crate::script_pane::save_recovery(&path, &mission, &text) {
                eprintln!("Could not save script recovery: {error}");
            }
        }
        self.agent_on_quit(cx);
        self.remove_staged_copy_of_an_apply();
        let bg = cx.background_executor().clone();
        let wait = self.runner.as_mut().and_then(|runner| {
            runner.quit_after_close = true;
            if runner.can_close_immediately() {
                runner.close_ready = true;
                return None;
            }
            runner.close_in_progress = true;
            runner.generation = runner.generation.wrapping_add(1);
            let wait = runner.begin_stop_current(&bg);
            self.run_status =
                RunStatus::new(RunPhase::Stopping).with_detail("Stopping run before quitting.");
            cx.notify();
            wait
        });
        cx.spawn(async move |this, cx| {
            if let Some(wait) = wait {
                let _ = wait.wait(&bg).await;
            }
            let _ = this.update(cx, |this, cx| this.mark_close_ready(cx));
        })
    }

    fn begin_shutdown(
        &mut self,
        quit_app: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let bg = cx.background_executor().clone();
        let Some(runner) = self.runner.as_mut() else {
            return true;
        };
        runner.quit_after_close |= quit_app;
        if runner.can_close_immediately() {
            runner.close_ready = true;
            return true;
        }
        if runner.close_in_progress {
            return false;
        }
        runner.close_in_progress = true;
        runner.generation = runner.generation.wrapping_add(1);
        let wait = runner.begin_stop_current(&bg);
        let detail = if runner.quit_after_close {
            "Stopping run before quitting."
        } else {
            "Stopping run before closing."
        };
        self.run_status = RunStatus::new(RunPhase::Stopping).with_detail(detail);
        cx.notify();

        let window_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            if let Some(wait) = wait {
                let _ = wait.wait(&bg).await;
            }
            let should_quit = this
                .update(cx, |this, cx| this.mark_close_ready(cx))
                .unwrap_or(false);
            let _ = window_handle.update(cx, |_, window, _| window.remove_window());
            if should_quit {
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        false
    }

    fn mark_close_ready(&mut self, cx: &mut Context<Self>) -> bool {
        let mut should_quit = false;
        if let Some(runner) = self.runner.as_mut() {
            runner.active_run = None;
            runner.starting_run = None;
            runner.close_ready = true;
            runner.close_in_progress = false;
            should_quit = runner.quit_after_close;
        }
        cx.notify();
        should_quit
    }

    pub(crate) fn refresh_messages(&self, streaming: bool, cx: &mut Context<Self>) {
        let Some(runner) = self.runner.as_ref() else {
            return;
        };
        let runs = runner.display_message_runs();
        self.message_list.update(cx, |list, cx| {
            if runs.is_empty() {
                list.set_state(MessageListState::Empty, cx);
            } else if streaming {
                list.set_state(MessageListState::Streaming(runs), cx);
            } else {
                list.set_state(MessageListState::Filled(runs), cx);
            }
        });
    }
}

impl RunController {
    /// The footer's word follows a new phase, such as a pause or a resume. True when it did,
    /// so the Messages bar is drawn again.
    fn follow_phase(&mut self, before: RunPhase, now: RunPhase) -> bool {
        if now == before {
            return false;
        }
        self.status_message = Some(now.label().to_owned());
        true
    }
}

/// What the header says a run that did not converge missed. The tolerances are read from the
/// editor only while it shows the text that ran.
fn header_note(
    record: &RunRecord,
    progress: &RunProgress,
    pane: &ScriptPane,
    cx: &App,
) -> Option<String> {
    if record.outcome != Some(CoreOutcome::NotConverged) {
        return None;
    }
    let tolerances = if pane.shows_saved_digest(&record.script_sha256, cx) {
        achieve_tolerances(&pane.editor().read(cx).text(cx))
    } else {
        HashMap::new()
    };
    miss_note(record, progress, &tolerances)
}

async fn poll_step(
    this: &WeakEntity<MainWindow>,
    cx: &mut AsyncApp,
    bg: &BackgroundExecutor,
    target: &PollTarget,
) -> bool {
    bg.timer(POLL_INTERVAL).await;
    let Ok(after_seq) = this.update(cx, |this, _| {
        this.runner
            .as_ref()
            .map_or(0, |runner| runner.log_cursor(&target.run_id))
    }) else {
        return false;
    };
    let sess = Arc::clone(&target.session);
    let id = target.run_id.clone();
    let poll = bg
        .spawn(async move { read_poll_once(&sess, &id, after_seq) })
        .await;
    let progress_sess = Arc::clone(&target.session);
    let progress_id = target.run_id.clone();
    let progress = bg
        .spawn(async move { read_progress_once(&progress_sess, &progress_id) })
        .await;
    this.update(cx, |this, cx| {
        this.apply_progress_read(target.epoch, &target.run_id, progress, cx);
        this.apply_poll_outcome(target.epoch, &target.run_id, poll, cx)
    })
    .unwrap_or(false)
}
