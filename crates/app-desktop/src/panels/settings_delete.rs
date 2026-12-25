//! "Delete all sessions and runs": the confirmation's answer, the delete itself off the
//! interface thread, and what is cleared from the window when it ends.

use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::{DeletedRuns, RunDeleteError};
use gpui_kit::{Context, Window};
use ui::components::PermissionMode;

use super::settings_data::run_count;
use crate::documents::DocKind;
use crate::record_wiring::RECORD_KEY;
use crate::run_controller::stop_wait::drop_session_detached;
use crate::shell::MainWindow;
use crate::shell_documents::REPORT_KEY;
use crate::ui_settings::NewChatMode;

impl MainWindow {
    pub(crate) fn ask_delete_data(&mut self, cx: &mut Context<Self>) {
        self.settings.data.note = None;
        self.settings.data.confirm = true;
        cx.notify();
    }

    pub(crate) fn cancel_delete_data(&mut self, cx: &mut Context<Self>) {
        self.settings.data.confirm = false;
        cx.notify();
    }

    /// Deletes this workspace's runs, then clears them and the chat from the window. Nothing is
    /// cleared when the delete is refused or removes nothing.
    pub(crate) fn delete_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.data.deleting {
            return;
        }
        let busy = self
            .runner
            .as_ref()
            .is_some_and(|runner| runner.has_busy_run());
        let session = self.open_mission_session();
        if let Some(session) = session.as_ref().filter(|_| busy) {
            note_refused_delete(Arc::clone(session), cx);
        }
        let Some(session) = session.filter(|_| !busy) else {
            let reason = if busy {
                "Stop the run first. Nothing was deleted."
            } else {
                "Open a mission first. Nothing was deleted."
            };
            self.finish_delete(Err(reason.to_owned()), cx);
            return;
        };
        self.settings.data.deleting = true;
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let worker = Arc::clone(&session);
            let deleted = bg.spawn(async move { worker.delete_all_runs() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.delete_done(&session, deleted, window, cx);
            });
            // Another mission may be open by now, which makes this the last handle.
            drop_session_detached(session);
        })
        .detach();
    }

    /// Shows what a delete did. It clears only the views and the chat of the mission it was
    /// asked for: a mission opened since then keeps its own.
    fn delete_done(
        &mut self,
        asked: &Arc<ActionSession>,
        deleted: Result<DeletedRuns, RunDeleteError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.open_mission_session();
        if !current.as_ref().is_some_and(|now| Arc::ptr_eq(now, asked)) {
            let shared = current.is_some_and(|now| now.workspace() == asked.workspace());
            self.delete_done_elsewhere(shared, deleted, cx);
            return;
        }
        match deleted {
            Ok(done) => {
                self.clear_run_views(window, cx);
                self.clear_chat_after_delete(cx);
                let text = format!(
                    "Deleted {} and cleared the chat.{}",
                    run_count(done.removed),
                    audit_note(done.audit_problem.as_deref())
                );
                self.finish_delete(Ok(text), cx);
            }
            Err(err @ RunDeleteError::Partial { .. }) => {
                // Some runs are gone, so what shows them is cleared. The chat stays.
                self.clear_run_views(window, cx);
                self.load_stored_data(cx);
                self.finish_delete(Err(partial_note(&err)), cx);
            }
            Err(err) => self.finish_delete(Err(err.to_string()), cx),
        }
    }

    /// Another mission is open by now. The outcome is a notice; only a list of runs that the
    /// two missions share is read again.
    fn delete_done_elsewhere(
        &mut self,
        shared: bool,
        deleted: Result<DeletedRuns, RunDeleteError>,
        cx: &mut Context<Self>,
    ) {
        let text = match &deleted {
            Ok(done) => format!(
                "Deleted {} of the workspace that was open.{}",
                run_count(done.removed),
                audit_note(done.audit_problem.as_deref())
            ),
            Err(err @ RunDeleteError::Partial { .. }) => partial_note(err),
            Err(err) => err.to_string(),
        };
        if self.settings.data.deleting {
            self.settings.data.deleting = false;
            self.settings.data.confirm = false;
        }
        if shared {
            self.reset_output(cx);
        }
        self.set_notice(text, cx);
    }

    fn finish_delete(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        let data = &mut self.settings.data;
        data.confirm = false;
        data.deleting = false;
        if result.is_ok() {
            data.runs = Some(Ok(0));
        }
        data.note = Some(result);
        cx.notify();
    }

    /// Clears what the window holds of past runs: run messages and logs, the record and report
    /// tabs, plots and the command summary.
    pub(crate) fn clear_run_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(runner) = self.runner.as_mut() {
            runner.active_run = None;
            runner.message_runs.clear();
            runner.run_logs.clear();
            runner.clear_solver_progress();
            // The last run's words would stay in the status bar.
            runner.status_message = None;
            self.run_status = runner.idle_status();
        }
        self.refresh_messages(false, cx);
        self.reset_output(cx);
        self.clear_plots(cx);
        self.summary_mission_changed(cx);
        self.close_doc(DocKind::Report, REPORT_KEY, window, cx);
        self.close_doc(DocKind::Record, RECORD_KEY, window, cx);
    }

    /// Ends the conversation and starts a new chat with the defaults of new chats. A request an
    /// MCP client waits on stays on screen. When the new chat goes back to Ask, that change of
    /// mode refuses the request, as any change of mode does, and the chat says so.
    fn clear_chat_after_delete(&mut self, cx: &mut Context<Self>) {
        let refused_by_mode = self.settings.prefs.new_chat_mode == NewChatMode::Ask
            && self.agent.mode != PermissionMode::Ask
            && self.mcp_request_open();
        self.agent_stop(cx);
        self.agent.clear();
        self.apply_new_chat_defaults(cx);
        self.mcp_show_card_again(cx);
        if refused_by_mode {
            self.agent.notice(
                "The waiting MCP request was refused, because a new chat goes back to Ask.",
            );
        }
        self.agent_render(cx);
        self.agent_show_tokens(cx);
    }
}

/// Puts a delete refused by the window in the audit log, off the interface thread.
fn note_refused_delete(session: Arc<ActionSession>, cx: &mut Context<MainWindow>) {
    let bg = cx.background_executor().clone();
    bg.spawn(async move { session.note_delete_refused() })
        .detach();
}

/// The words for an audit log that could not take the result of a delete that went through.
fn audit_note(problem: Option<&str>) -> String {
    problem.map_or_else(String::new, |problem| {
        format!(" The audit log could not record the result: {problem}.")
    })
}

fn partial_note(err: &RunDeleteError) -> String {
    match err {
        RunDeleteError::Partial {
            removed,
            total,
            source,
        } => {
            format!("Removed {removed} of {total} runs, then stopped: {source}. The chat was kept.")
        }
        other => other.to_string(),
    }
}
