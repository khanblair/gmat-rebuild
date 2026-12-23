//! Connects the script pane to the main window: a mission that opens loads its script,
//! and save requests from the editor go to the pane. The pane saves through the session
//! that opened its own mission, so the window passes nothing with a save.

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::script_pane::{
    SaveIntent, ScriptPane, ScriptPaneEvent, SessionHold, Source, recovery_path,
};
use crate::shell::MainWindow;
use crate::workspace_files::PYTHON_NO_MISSION_NOTICE;

impl MainWindow {
    /// Creates the script pane and the subscription that routes its events to the window.
    pub(crate) fn build_script_pane(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<ScriptPane>, Subscription) {
        let script_pane = cx.new(|cx| ScriptPane::new(window, cx));
        let sub = cx.subscribe_in(&script_pane, window, |this, _, event, window, cx| {
            this.on_script_event(*event, window, cx);
        });
        (script_pane, sub)
    }

    pub(crate) fn on_script_event(
        &mut self,
        event: ScriptPaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ScriptPaneEvent::SaveRequested(intent) => self.save_script(intent, window, cx),
            ScriptPaneEvent::SavedForRun => self.start_run(cx),
            ScriptPaneEvent::SaveFinished(ok) => self.on_script_save_finished(ok, window, cx),
        }
    }

    fn save_script(&mut self, intent: SaveIntent, window: &mut Window, cx: &mut Context<Self>) {
        // A run from a `.py` file runs the mission from disk. It does not save the `.py` file.
        if intent == SaveIntent::SyncAndRun && self.script_shows_python(cx) {
            self.start_run(cx);
            return;
        }
        let pane = self.script_pane.clone();
        pane.update(cx, |pane, cx| pane.save(intent, window, cx));
    }

    /// The folder the open mission works in: its file path without the mission's relative path.
    pub(crate) fn mission_workspace(&self) -> Option<PathBuf> {
        let runner = self.runner.as_ref()?;
        let file = runner.mission_file_path()?;
        let depth = Path::new(runner.mission_relative_path()?)
            .components()
            .count();
        file.ancestors().nth(depth).map(Path::to_path_buf)
    }

    /// Shows a `.py` file of the open mission's workspace in the Script tab. The mission and its
    /// run do not change. The caller has already asked about unsaved text.
    pub(crate) fn show_python_file(&mut self, rel: String, cx: &mut Context<Self>) {
        let (Some(workspace), Some(session)) =
            (self.mission_workspace(), self.open_mission_session())
        else {
            self.set_notice(PYTHON_NO_MISSION_NOTICE, cx);
            return;
        };
        let file = workspace.join(&rel);
        // Keyed by the `.py` path, so its unsaved text survives a system quit like mission text.
        let recovery_file = self
            .runner
            .as_ref()
            .and_then(|runner| runner.config.audit_path.as_ref().ok())
            .and_then(|audit| recovery_path(audit, &file));
        let source = Source {
            file,
            path: rel,
            recovery_file,
            session: Arc::new(SessionHold::new(session)),
        };
        let pane = self.script_pane.clone();
        pane.update(cx, |pane, cx| pane.request_open(Some(source), cx));
    }

    /// Asks the pane to show the open mission's script. The pane reads it on its next
    /// render, which has a window. Called when a mission opens or starts.
    pub(crate) fn script_mission_changed(&mut self, cx: &mut Context<Self>) {
        // A `.py` file with unsaved text stays up. A mission write does not replace it.
        if self.script_pane.read(cx).holds_python_edits(cx) {
            return;
        }
        let source = self.runner.as_ref().and_then(|runner| {
            let file = runner.mission_file_path()?;
            let path = runner.mission_relative_path()?.to_owned();
            let session = self.open_mission_session()?;
            Some(Source {
                path,
                recovery_file: runner
                    .config
                    .audit_path
                    .as_ref()
                    .ok()
                    .and_then(|audit| recovery_path(audit, &file)),
                file,
                session: Arc::new(SessionHold::new(session)),
            })
        });
        let pane = self.script_pane.clone();
        pane.update(cx, |pane, cx| pane.request_open(source, cx));
    }
}
