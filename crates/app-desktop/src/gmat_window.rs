//! The GMAT folder choice on the GMAT engine page of Settings: the folder picker, the check and
//! save of the chosen folder, and the session built again with the open mission kept.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::actions::ActionSession;
use gpui_kit::{Context, PathPromptOptions};

use crate::gmat_wiring::install_row_text;
use crate::run_controller::stop_wait::drop_session_detached;
use crate::run_setup::build_session;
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

    /// A run, a start or a stop in progress, an open session change, or a closing window
    /// blocks a new choice. The Settings screen, where the choice is made, does not.
    pub(crate) fn gmat_choice_blocked(&self) -> bool {
        self.runner.as_ref().is_some_and(|runner| {
            runner.is_closing() || runner.has_busy_run() || runner.op_task.is_some()
        })
    }

    fn handle_gmat_folder_reply(
        &mut self,
        reply: Result<gpui_kit::Result<Option<Vec<PathBuf>>>, impl std::fmt::Display>,
        cx: &mut Context<Self>,
    ) {
        if self.gmat_choice_blocked() {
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

    /// Applies a chosen folder. A valid one is saved, and the session is built again with it. An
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

    /// Builds the session again for the open mission, with the install in use. It runs on the
    /// background executor, and its result is dropped when the mission changed meanwhile.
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
        let launcher = runner.config.launcher.clone();
        let checker = runner.config.run_checker.clone();
        let bg = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let built = bg
                .spawn(async move {
                    build_session(
                        &mission.workspace,
                        audit,
                        &setup,
                        launcher.as_ref(),
                        checker.as_ref(),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| this.apply_rebuilt_session(epoch, built, cx));
        });
        if let Some(runner) = self.runner.as_mut() {
            runner.op_task = Some(task);
        }
    }

    fn apply_rebuilt_session(
        &mut self,
        epoch: u64,
        built: Result<Arc<ActionSession>, String>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) {
            if let Ok(session) = built {
                drop_session_detached(session);
            }
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        runner.op_task = None;
        match built {
            Ok(session) => {
                runner.set_session(Some(session));
                self.run_status = runner.idle_status();
                cx.notify();
            }
            Err(err) => {
                runner.set_session(None);
                self.show_runner_error(err, cx);
            }
        }
    }
}
