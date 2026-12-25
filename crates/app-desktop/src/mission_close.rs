//! Closing the mission's script tab. The pane stays alive, so the tab comes back as it was from
//! the Files section, the File menu's open, or anything else that shows the script. Unsaved text
//! is asked about first: it is saved or discarded, never dropped without a word.

use std::path::PathBuf;

use gpui_kit::{Context, Entity, Window};
use ui::components::escape_visible_text;

use crate::confirm_dialog::Question;
use crate::documents::DocKind;
use crate::script_pane::{SaveIntent, ScriptPane, clear_recovery};
use crate::shell::MainWindow;
use crate::shell_documents::MISSION_KEY;

/// Positions of the answers that change something. The first answer is "Cancel".
const DISCARD: usize = 1;
const SAVE: usize = 2;

impl MainWindow {
    /// Close, asked of the mission's script tab.
    pub(crate) fn close_mission_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.mission_pane.clone();
        if pane.read(cx).is_saving() {
            self.set_notice("Wait for the script save to finish.", cx);
            return;
        }
        if !pane.read(cx).is_dirty(cx) {
            self.drop_mission_tab(cx);
            return;
        }
        if self.script_prompt_open {
            return;
        }
        // The question is about the text behind it, so that text is what shows.
        self.show_script_pane(pane, cx);
        let name = escape_visible_text(self.mission_name().unwrap_or("The script")).text;
        let question = Question {
            title: format!("{name} has unsaved changes"),
            body: "Closing the tab hides the script. Save your changes first, or discard them."
                .to_owned(),
            choices: &["Cancel", "Discard changes", "Save and close"],
        };
        self.script_prompt_open = true;
        self.ask(question, window, cx, |this, choice, window, cx| {
            this.script_prompt_open = false;
            match choice {
                Some(DISCARD) => this.discard_and_close_mission_tab(window, cx),
                Some(SAVE) => this.save_and_close_mission_tab(window, cx),
                _ => {}
            }
            cx.notify();
        });
    }

    fn discard_and_close_mission_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.mission_pane.clone();
        let recovery = pane.update(cx, |pane, cx| pane.discard_edits(window, cx));
        if let Some(path) = recovery {
            self.clear_discarded_recovery(path, cx);
        }
        if !pane.read(cx).is_dirty(cx) {
            self.drop_mission_tab(cx);
        }
    }

    /// Removes the kept copy of discarded text, so it is not offered again.
    fn clear_discarded_recovery(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let cleared = bg.spawn(async move { clear_recovery(&path) }).await;
            let _ = this.update(cx, |this, cx| this.report_recovery_clear(cleared, cx));
        })
        .detach();
    }

    fn report_recovery_clear(&mut self, cleared: Result<(), String>, cx: &mut Context<Self>) {
        if cleared.is_err() {
            self.set_notice("Could not clear saved script recovery.", cx);
        }
    }

    /// Saves through the pane. The tab closes when the save succeeds (`finish_mission_close`).
    fn save_and_close_mission_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.documents.closing_home = true;
        let pane = self.mission_pane.clone();
        pane.update(cx, |pane, cx| pane.save(SaveIntent::Save, window, cx));
    }

    /// A save ended. A close that waited for it goes on only if the text is now in the file.
    pub(crate) fn finish_mission_close(
        &mut self,
        pane: &Entity<ScriptPane>,
        saved: bool,
        cx: &mut Context<Self>,
    ) {
        if pane.entity_id() != self.mission_pane.entity_id()
            || !std::mem::take(&mut self.documents.closing_home)
        {
            return;
        }
        if saved && !pane.read(cx).blocks_change(cx) {
            self.drop_mission_tab(cx);
        }
    }

    fn drop_mission_tab(&mut self, cx: &mut Context<Self>) {
        self.documents.remove(DocKind::Script, MISSION_KEY);
        // A neighbouring resource is selected, so its form shows.
        let neighbour = self
            .documents
            .focused()
            .filter(|tab| tab.kind == DocKind::Resource)
            .map(|tab| tab.key.clone());
        if let Some(name) = neighbour {
            self.select_pending(&name, cx);
        }
        self.sync_shown_script();
        cx.notify();
    }
}
