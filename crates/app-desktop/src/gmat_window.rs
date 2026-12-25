//! The GMAT folder choice on the GMAT engine page of Settings: the folder picker, the check and
//! save of the chosen folder, and the open session pointed at the new engine.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::actions::ActionSession;
use gpui_kit::{Context, PathPromptOptions};

use crate::gmat_wiring::install_row_text;
use crate::run_controller::stop_wait::drop_session_detached;
use crate::run_setup::{build_session, reconfigure_or_build};
use crate::shell::MainWindow;

impl MainWindow {
    /// Opens a folder picker for the GMAT install. Nothing changes until a folder is chosen.
    pub(crate) fn choose_gmat_folder(&mut self, cx: &mut Context<Self>) {
        if self.gmat_choice_blocked() {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose GMAT folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let reply = receiver.await;
            let _ = this.update(cx, |this, cx| this.handle_gmat_folder_reply(reply, cx));
        })
        .detach();
    }

    /// Why the GMAT folder and the plugins cannot change now, in the words the page shows. A
    /// change waits for runs, a form edit, the agent's turn and open approvals. The Settings
    /// screen, where the choice is made, does not block it.
    pub(crate) fn engine_change_block(&self) -> Option<&'static str> {
        let runner = self.runner.as_ref()?;
        let open_runs = runner
            .active_session()
            .is_some_and(|session| session.has_open_runs());
        if runner.is_closing() {
            Some("The GMAT folder and plugins cannot change while the window closes.")
        } else if runner.has_busy_run() || open_runs {
            Some(
                "The GMAT folder and plugins cannot change while a run is going. Stop it or \
                 wait for it to end.",
            )
        } else if self.resource_book.applying.is_some() {
            Some(
                "The GMAT folder and plugins cannot change while a form edit is being applied. \
                 Wait for it to finish.",
            )
        } else if runner.op_task.is_some() || self.settings.data.deleting {
            Some("The GMAT folder and plugins cannot change until the current change is done.")
        } else if self.agent.is_busy() || self.agent.session_thread_running() {
            Some(
                "The GMAT folder and plugins cannot change while the agent is working. Stop its \
                 turn or wait for it to end.",
            )
        } else if self.mcp_approval_open() {
            Some(
                "The GMAT folder and plugins cannot change while an approval is waiting. \
                 Answer it first.",
            )
        } else {
            None
        }
    }

    pub(crate) fn gmat_choice_blocked(&self) -> bool {
        self.engine_change_block().is_some()
    }

    fn handle_gmat_folder_reply(
        &mut self,
        reply: Result<gpui_kit::Result<Option<Vec<PathBuf>>>, impl std::fmt::Display>,
        cx: &mut Context<Self>,
    ) {
        // Something may have started while the folder picker was open.
        if let Some(reason) = self.engine_change_block() {
            self.set_notice(reason, cx);
            cx.notify();
            return;
        }
        match reply {
            Ok(Ok(Some(mut paths))) => {
                if let Some(folder) = paths.pop() {
                    self.apply_gmat_folder(&folder, cx);
                }
            }
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(err)) => {
                self.show_runner_error(format!("Could not open folder dialog: {err}."), cx);
            }
        }
    }

    /// Applies a chosen folder. A valid one is saved, and the session uses it from then on. An
    /// invalid one shows its reason on the GMAT engine page, and nothing else changes.
    pub(crate) fn apply_gmat_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        if self.gmat_choice_blocked() {
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        if let Err(reason) = runner.apply_chosen_folder(folder) {
            self.settings.engine.install = reason;
            cx.notify();
            return;
        }
        self.run_status = runner.idle_status();
        self.settings.engine.install = install_row_text(runner.install.as_ref());
        self.rebuild_session(cx);
        cx.notify();
    }

    /// Points the open mission's session at the engine and install in use. The session stays
    /// the same object, so the agent and MCP clients keep the user's mode, rules, allowances
    /// and undo history. A mission with no session gets one. It runs on the background
    /// executor, and its result is dropped when the mission changed meanwhile.
    pub(crate) fn rebuild_session(&mut self, cx: &mut Context<Self>) {
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        let (Some(mission), Some(audit)) = (runner.mission.clone(), runner.audit.clone()) else {
            return;
        };
        runner.generation = runner.generation.wrapping_add(1);
        let epoch = runner.generation;
        let setup = runner.launch_setup();
        let current = runner.active_session();
        let launcher = runner.config.launcher.clone();
        let checker = runner.config.run_checker.clone();
        let bg = cx.background_executor().clone();
        let work = move || {
            let build = || {
                let (launcher, checker) = (launcher.as_ref(), checker.as_ref());
                build_session(&mission.workspace, audit, &setup, launcher, checker)
            };
            reconfigure_or_build(current, &setup, build)
        };
        let task = cx.spawn(async move |this, cx| {
            let made = bg.spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| this.apply_rebuilt_session(epoch, made, cx));
        });
        if let Some(runner) = self.runner.as_mut() {
            runner.op_task = Some(task);
        }
    }

    /// `made` holds a session only when the mission had none before.
    fn apply_rebuilt_session(
        &mut self,
        epoch: u64,
        made: Result<Option<Arc<ActionSession>>, String>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) {
            if let Ok(Some(session)) = made {
                drop_session_detached(session);
            }
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.op_task = None;
        match made {
            Ok(session) => {
                let new = session.is_some();
                if new {
                    runner.set_session(session);
                }
                self.run_status = runner.idle_status();
                if new {
                    self.mcp_sync(cx);
                    self.agent_refresh_rows(cx);
                }
                self.resource_catalog_reread(cx);
                cx.notify();
            }
            Err(err) => {
                runner.set_session(None);
                self.show_runner_error(err, cx);
            }
        }
    }
}
