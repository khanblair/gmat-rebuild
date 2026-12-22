//! Connects the script pane to the main window: a mission that opens loads its script,
//! and save requests from the editor go to the pane. The pane saves through the session
//! that opened its own mission, so the window passes nothing with a save.

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use std::sync::Arc;

use crate::script_pane::{
    SaveIntent, ScriptPane, ScriptPaneEvent, SessionHold, Source, recovery_path,
};
use crate::shell::MainWindow;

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
        let pane = self.script_pane.clone();
        pane.update(cx, |pane, cx| pane.save(intent, window, cx));
    }

    /// Asks the pane to show the open mission's script. The pane reads it on its next
    /// render, which has a window. Called when a mission opens or starts.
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
        let pane = self.script_pane.clone();
        pane.update(cx, |pane, cx| pane.request_open(source, cx));
    }
}
