//! Connects the script panes to the main window: a mission that opens loads its script into the
//! mission's pane, and save requests from the editor go to the pane. Each pane saves through the
//! session that opened its own file, so the window passes nothing with a save.

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::script_pane::{
    SaveIntent, ScriptPane, ScriptPaneEvent, SessionHold, Source, recovery_path,
};
use crate::shell::MainWindow;

impl MainWindow {
    /// Creates a script pane and the subscription that routes its events to the window.
    pub(crate) fn build_script_pane(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<ScriptPane>, Subscription) {
        let script_pane = cx.new(|cx| ScriptPane::new(window, cx));
        let sender = script_pane.clone();
        let sub = cx.subscribe_in(&script_pane, window, move |this, _, event, window, cx| {
            this.on_script_event_from(&sender, *event, window, cx);
        });
        (script_pane, sub)
    }

    #[cfg(test)]
    pub(crate) fn on_script_event(
        &mut self,
        event: ScriptPaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.script_pane.clone();
        self.on_script_event_from(&pane, event, window, cx);
    }

    fn on_script_event_from(
        &mut self,
        pane: &Entity<ScriptPane>,
        event: ScriptPaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ScriptPaneEvent::SaveRequested(intent) => self.save_script(pane, intent, window, cx),
            ScriptPaneEvent::SavedForRun => self.start_run(cx),
            ScriptPaneEvent::SaveFinished(ok) => {
                self.finish_mission_close(pane, ok, cx);
                self.on_script_save_finished(pane, ok, window, cx);
            }
            ScriptPaneEvent::RecoveryResolved => self.offer_next_recovery(window, cx),
        }
    }

    fn save_script(
        &mut self,
        pane: &Entity<ScriptPane>,
        intent: SaveIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Every run asks before it saves the mission's script. A run from a file tab runs the
        // mission and never saves the file in the tab.
        if intent == SaveIntent::SyncAndRun {
            self.request_run(window, cx);
            return;
        }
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

    /// Reloads the mission's script without changing the other open files.
    pub(crate) fn script_mission_changed(&mut self, cx: &mut Context<Self>) {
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
        let pane = self.mission_pane.clone();
        if let (Some(handle), Some(source)) = (self.window_handle, source.clone()) {
            Self::defer_mission_pane_open(handle, pane, source, cx);
        } else {
            pane.update(cx, |pane, cx| pane.request_open(source, cx));
        }
        cx.notify();
    }

    fn defer_mission_pane_open(
        handle: gpui_kit::AnyWindowHandle,
        pane: Entity<ScriptPane>,
        source: Source,
        cx: &mut Context<Self>,
    ) {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                Self::open_mission_pane(pane, source, window, cx);
            });
        });
    }

    fn open_mission_pane(
        pane: Entity<ScriptPane>,
        source: Source,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        pane.update(cx, |pane, cx| pane.open(source, window, cx));
    }
}
