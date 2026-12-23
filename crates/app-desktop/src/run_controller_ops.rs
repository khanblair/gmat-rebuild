//! `MainWindow` methods that dispatch startup, open, run, and stop actions
//! onto background threads and GPUI's background executor via `RunController`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{Context, PathPromptOptions, Window};
use ui::components::{MessageRun, RunOutcome, RunPhase, RunStatus};

use crate::run_config::{RunAppConfig, messages_from_record};
use crate::run_controller::{
    ActiveRun, OpenOutcome, RunController, StartupOutcome, run_open_work, run_startup_work,
    stop_wait::{StartOutcome, StartSlot, StopCall, drop_session_detached},
};
use crate::shell::MainWindow;

impl MainWindow {
    /// Creates the main window wired to a real `ActionSession` runner.
    pub fn new_with_config(
        config: RunAppConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::new(window, cx);
        let mut controller = RunController::new(config);
        controller.quit_sub = Some(cx.on_app_quit(|this, cx| this.begin_app_quit(cx)));
        this.runner = Some(controller);
        let close_weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            close_weak
                .update(cx, |this, cx| this.handle_window_should_close(window, cx))
                .unwrap_or(true)
        });
        this.start_runner(cx);
        this
    }

    pub fn open_focus(&self) -> &gpui_kit::FocusHandle {
        &self.open_focus
    }

    pub fn has_runner(&self) -> bool {
        self.runner.is_some()
    }

    pub fn mission_name(&self) -> Option<&str> {
        self.runner.as_ref().and_then(RunController::mission_name)
    }

    pub fn runner_message(&self) -> Option<&str> {
        self.runner.as_ref().and_then(RunController::status_message)
    }

    pub fn engine_version(&self) -> Option<&str> {
        self.runner.as_ref().and_then(RunController::engine_version)
    }

    pub fn run_actions_blocked(&self) -> bool {
        self.provider_settings_open() || self.runner.as_ref().is_some_and(RunController::is_closing)
    }

    #[cfg(test)]
    pub fn runner(&self) -> Option<&RunController> {
        self.runner.as_ref()
    }

    pub(crate) fn is_epoch_current(&self, epoch: u64) -> bool {
        self.runner
            .as_ref()
            .is_some_and(|r| r.generation == epoch && !r.is_closing())
    }

    pub(crate) fn start_runner(&mut self, cx: &mut Context<Self>) {
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.generation = runner.generation.wrapping_add(1);
        let epoch = runner.generation;
        let config = runner.config.clone();
        self.run_status = RunStatus::idle().with_run_blocked("Checking configuration.");
        let bg = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = bg.spawn(async move { run_startup_work(&config) }).await;
            let _ = this.update(cx, |this, cx| {
                this.apply_startup_outcome(epoch, outcome, cx);
            });
        });
        if let Some(runner) = self.runner.as_mut() {
            runner.op_task = Some(task);
        }
    }

    fn apply_startup_outcome(
        &mut self,
        epoch: u64,
        outcome: StartupOutcome,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) {
            if let Some(Ok(session)) = outcome.session {
                drop_session_detached(session);
            }
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.op_task = None;
        runner.apply_config_results(Some(outcome.audit), Some(outcome.engine));
        runner.apply_mission_and_session(outcome.mission, outcome.session);
        self.run_status = runner.idle_status();
        self.refresh_output(cx);
        self.mcp_sync(cx);
        self.agent_refresh_rows(cx);
        self.script_mission_changed(cx);
        self.resource_mission_changed(cx);
        cx.notify();
    }

    /// Opens the platform file dialog and loads the selected mission.
    pub fn open_mission_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        if self.runner.is_none() {
            self.set_notice("Open mission is not available yet.", cx);
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open mission".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let reply = receiver.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.handle_dialog_reply(reply, window, cx)
            });
        })
        .detach();
    }

    fn handle_dialog_reply(
        &mut self,
        reply: Result<gpui_kit::Result<Option<Vec<PathBuf>>>, impl std::fmt::Display>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_actions_blocked() {
            return;
        }
        match reply {
            Ok(Ok(Some(mut paths))) => {
                if let Some(path) = paths.pop() {
                    self.request_open_mission(path, window, cx);
                }
            }
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(err)) => {
                self.show_runner_error(format!("Could not open file dialog: {err}."), cx);
            }
        }
    }

    /// Waits for any in-flight start, live run, or prior stop to finish, drops
    /// the previous session off the UI thread, and opens `path`.
    pub fn open_mission(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        // The editor and the run controls must keep to one mission: unsaved text or a save in
        // flight blocks the switch. The window asks the user first (`request_open_mission`).
        if self.script_blocks_change(cx) {
            self.set_notice(
                "Save or discard the script before opening another mission.",
                cx,
            );
            return;
        }
        // A different mission ends the agent session and clears its conversation.
        self.agent_switch_mission(cx);
        self.clear_plots(cx);
        let bg = cx.background_executor().clone();
        let Some(runner) = self.runner.as_mut() else {
            self.set_notice("Open mission is not available yet.", cx);
            return;
        };
        runner.generation = runner.generation.wrapping_add(1);
        let epoch = runner.generation;
        let had_busy = runner.has_busy_run();
        let stop_wait = runner.begin_stop_current(&bg);
        let config = runner.config.clone();
        let cached_audit = runner.audit.clone();
        let cached_engine = runner.engine.clone();
        self.show_open_pending(had_busy, cx);

        let task = cx.spawn(async move |this, cx| {
            let stopped = match stop_wait {
                Some(wait) => wait.wait(&bg).await,
                None => None,
            };
            let still_current = this
                .update(cx, |this, _| this.is_epoch_current(epoch))
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let outcome = bg
                .spawn(async move {
                    run_open_work(&path, &config, cached_audit, cached_engine, stopped)
                })
                .await;
            let _ = this.update(cx, |this, cx| this.apply_open_outcome(epoch, outcome, cx));
        });
        if let Some(runner) = self.runner.as_mut() {
            runner.op_task = Some(task);
        }
    }

    fn show_open_pending(&mut self, stopping_live: bool, cx: &mut Context<Self>) {
        if let Some(runner) = self.runner.as_mut() {
            if stopping_live {
                self.run_status =
                    RunStatus::new(RunPhase::Stopping).with_detail("Stopping current run.");
                runner.status_message = Some("Stopping current run".to_owned());
            } else {
                runner.status_message = Some("Opening mission".to_owned());
            }
        }
        cx.notify();
    }

    pub(crate) fn apply_open_outcome(
        &mut self,
        epoch: u64,
        outcome: OpenOutcome,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) {
            if let Some(Ok(session)) = outcome.session {
                drop_session_detached(session);
            }
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.op_task = None;
        if let Some(stopped) = outcome.stopped_record {
            let messages =
                messages_from_record(&stopped.record, false, stopped.follow_error.as_deref());
            if let Some(read) = &stopped.log {
                runner.apply_run_log(&stopped.record.id, read);
            }
            runner.store_message_run(MessageRun {
                id: stopped.record.id,
                mission_name: stopped.record.mission,
                started_at: stopped.record.started,
                messages,
            });
        }
        runner.active_run = None;
        runner.clear_solver_progress();
        runner.apply_config_results(outcome.audit, outcome.engine);
        runner.apply_mission_and_session(Some(outcome.mission), outcome.session);
        self.run_status = runner.idle_status();
        self.refresh_messages(false, cx);
        self.reset_output(cx);
        self.mcp_sync(cx);
        self.agent_refresh_rows(cx);
        self.script_mission_changed(cx);
        self.resource_mission_changed(cx);
        cx.notify();
    }

    /// Starts the open mission through `ActionSession::run_as_user("run.start", ...)`.
    pub fn start_run(&mut self, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        let shown = self.runner.as_ref().and_then(|runner| {
            Some((runner.mission_relative_path()?, runner.mission_file_path()?))
        });
        if !shown.is_some_and(|(path, file)| self.script_pane.read(cx).shows_mission(path, &file)) {
            self.set_notice("Wait for the mission script to load before running.", cx);
            return;
        }
        let (session, mission, epoch) = {
            let Some(runner) = self.runner.as_mut() else {
                self.set_notice("Run mission is not available yet.", cx);
                return;
            };
            if runner.has_busy_run() || runner.op_task.is_some() {
                return;
            }
            if let Some(blocked) = runner.blocked_reason() {
                self.run_status = RunStatus::idle()
                    .with_detail(blocked.clone())
                    .with_run_blocked(blocked);
                cx.notify();
                return;
            }
            let (Some(session), Some(mission)) = (runner.session.clone(), runner.mission.clone())
            else {
                return;
            };
            (session, mission, runner.generation)
        };
        self.clear_plots(cx);
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.clear_solver_progress();
        let slot = StartSlot::spawn(session, mission.relative_path.clone());
        runner.starting_run = Some(Arc::clone(&slot));
        self.run_status = RunStatus::new(RunPhase::Queued);
        runner.status_message = Some(format!("Starting {}", mission.display_name));
        cx.notify();

        let display_name = mission.display_name;
        let bg = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            slot.wait_done(&bg).await;
            let Some(outcome) = slot.take_result() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.apply_start_outcome(epoch, display_name, outcome, cx);
            });
        });
        if let Some(runner) = self.runner.as_mut() {
            runner.op_task = Some(task);
        }
    }

    fn apply_start_outcome(
        &mut self,
        epoch: u64,
        mission_name: String,
        outcome: StartOutcome,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) {
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.op_task = None;
        runner.starting_run = None;
        match outcome.result {
            Ok(run_id) => {
                runner.active_run = Some(ActiveRun {
                    id: run_id.clone(),
                    mission_name,
                    started_instant: Instant::now(),
                    started_utc: None,
                    live: true,
                });
                let phase = if outcome.stop_requested {
                    runner.status_message = Some("Stopping run".to_owned());
                    RunPhase::Stopping
                } else {
                    runner.status_message = Some("Running".to_owned());
                    RunPhase::Queued
                };
                self.run_status = RunStatus::new(phase);
                if outcome.stop_requested && !outcome.stop_sent {
                    self.dispatch_stop_call(epoch, run_id.clone(), cx);
                }
                self.start_poll_loop(epoch, run_id.clone(), cx);
                self.start_plot_updates(&run_id, cx);
            }
            Err(err) => {
                runner.active_run = None;
                runner.status_message = Some("Could not start run".to_owned());
                self.run_status =
                    RunStatus::new(RunPhase::Ended(RunOutcome::RunError)).with_detail(err);
            }
        }
        cx.notify();
    }

    /// Shows a run the agent started, as if the user had started it: run status, polling,
    /// then Messages and Output through the same poll. Stop still goes through `stop_run`.
    /// Points the window at a run the agent started. Returns `false` when it could not: no
    /// runner, or another run is still live. The caller can try again later.
    pub(crate) fn follow_agent_run(&mut self, run_id: String, cx: &mut Context<Self>) -> bool {
        let Some(runner) = self.runner.as_ref() else {
            return false;
        };
        if runner.has_busy_run() {
            return false;
        }
        self.clear_plots(cx);
        let Some(runner) = self.runner.as_mut() else {
            return false;
        };
        let mission_name = runner.mission_name().unwrap_or_default().to_owned();
        runner.clear_solver_progress();
        let epoch = runner.generation;
        runner.active_run = Some(ActiveRun {
            id: run_id.clone(),
            mission_name,
            started_instant: Instant::now(),
            started_utc: None,
            live: true,
        });
        runner.status_message = Some("Running".to_owned());
        self.run_status = RunStatus::new(RunPhase::Queued);
        self.start_poll_loop(epoch, run_id.clone(), cx);
        self.start_plot_updates(&run_id, cx);
        cx.notify();
        true
    }

    /// Stops the live or starting run through `ActionSession::run_as_user("run.stop", ...)`.
    pub fn stop_run(&mut self, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            self.set_notice("Stop run is not available yet.", cx);
            return;
        };
        if let Some(slot) = &runner.starting_run {
            if !slot.stop_requested() {
                slot.request_stop();
                self.run_status = RunStatus::new(RunPhase::Stopping);
                runner.status_message = Some("Stopping run".to_owned());
                cx.notify();
            }
            return;
        }
        let Some(run) = runner.active_run.as_ref().filter(|run| run.live) else {
            return;
        };
        let run_id = run.id.clone();
        let epoch = runner.generation;
        self.run_status =
            RunStatus::new(RunPhase::Stopping).with_duration(run.started_instant.elapsed());
        runner.status_message = Some("Stopping run".to_owned());
        cx.notify();
        self.dispatch_stop_call(epoch, run_id, cx);
    }

    fn dispatch_stop_call(&self, epoch: u64, run_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.runner.as_ref().and_then(|r| r.session.clone()) else {
            return;
        };
        let bg = cx.background_executor().clone();
        let call = StopCall::spawn(session, run_id.clone());
        cx.spawn(async move |this, cx| {
            let result = call.wait_bounded(&bg).await;
            let _ = this.update(cx, |this, cx| {
                this.apply_stop_outcome(epoch, &run_id, result, cx);
            });
        })
        .detach();
    }

    pub(crate) fn apply_stop_outcome(
        &mut self,
        epoch: u64,
        run_id: &str,
        result: Result<(), String>,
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
        if let Err(err) = result {
            runner.status_message = Some(err);
            cx.notify();
        }
    }

    pub(crate) fn show_runner_error(&mut self, message: String, cx: &mut Context<Self>) {
        if let Some(runner) = self.runner.as_mut() {
            runner.status_message = Some("Error".to_owned());
            let detail = match runner.blocked_reason() {
                Some(reason) => format!("{message} {reason}"),
                None => message,
            };
            self.run_status = RunStatus::idle()
                .with_detail(detail.clone())
                .with_run_blocked(detail);
        }
        cx.notify();
    }
}
