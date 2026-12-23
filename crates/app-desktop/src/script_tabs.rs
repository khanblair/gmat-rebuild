//! The Script tab's open files. The mission's script is always the first pane. Each other file
//! the owner opens (a `.py` file, or a `.script` or `.gmf` file "for editing") gets its own pane,
//! so every open buffer keeps its own text and unsaved state. One pane is shown at a time:
//! `script_pane`. Switching never prompts and never drops text. Quit, recovery, mission change
//! and Run look at every open pane, not only the shown one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{App, Context, Entity, Subscription, Window};

use crate::documents::DocKind;
use crate::script_gate::AfterConfirm;
use crate::script_pane::{ScriptPane, SessionHold, Source, files_to_offer, recovery_path};
use crate::shell::MainWindow;
use crate::shell_documents::MISSION_KEY;
use crate::workspace_files::PYTHON_NO_MISSION_NOTICE;

/// Most files open in the Script tab at once, the mission's script included.
pub(crate) const MAX_SCRIPT_TABS: usize = 8;

/// An open file after the mission's script: its path, its pane, and the subscription that routes
/// the pane's events to the window. The subscription lives as long as the tab does.
pub(crate) struct ScriptFileTab {
    file: PathBuf,
    pub(crate) pane: Entity<ScriptPane>,
    _sub: Subscription,
}

/// The document key of a file's tab: its path. The mission's script uses `MISSION_KEY`.
pub(crate) fn script_file_key(file: &Path) -> String {
    file.to_string_lossy().into_owned()
}

impl MainWindow {
    /// Finds recoverable file tabs when a mission opens, then offers each in turn.
    pub(crate) fn restore_file_tabs(&mut self, cx: &mut Context<Self>) {
        self.pending_recovery_files.clear();
        let Some(workspace) = self.mission_workspace() else {
            return;
        };
        let Some(runner) = self.runner.as_ref() else {
            return;
        };
        let (Some(mission), Ok(audit)) = (runner.mission_file_path(), &runner.config.audit_path)
        else {
            return;
        };
        let (epoch, audit) = (runner.generation, audit.clone());
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let files = bg
                .spawn(async move { files_to_offer(&audit, &workspace, &mission) })
                .await;
            let _ = this.update(cx, |this, cx| this.finish_recovery_scan(epoch, files, cx));
        })
        .detach();
    }

    fn finish_recovery_scan(&mut self, epoch: u64, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        if !self.is_epoch_current(epoch) {
            return;
        }
        self.pending_recovery_files = files.into_iter().rev().collect();
        let Some(handle) = self.window_handle else {
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                shell.update(cx, |this, cx| this.offer_next_recovery(window, cx));
            });
        });
    }

    pub(crate) fn offer_next_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(file) = self.pending_recovery_files.pop() {
            let Some(workspace) = self.mission_workspace() else {
                return;
            };
            let Ok(rel) = file.strip_prefix(&workspace) else {
                continue;
            };
            let Some(rel) = rel.to_str() else {
                continue;
            };
            if self.script_files.iter().any(|tab| tab.file == file) {
                continue;
            }
            self.open_script_file(rel.replace(std::path::MAIN_SEPARATOR, "/"), window, cx);
            return;
        }
    }
    /// Every open pane: the mission's script first, then the other files in the order opened.
    pub(crate) fn script_panes(&self) -> Vec<Entity<ScriptPane>> {
        std::iter::once(self.mission_pane.clone())
            .chain(self.script_files.iter().map(|tab| tab.pane.clone()))
            .collect()
    }

    /// The document key of an open pane's tab, or `None` if the pane is not open.
    pub(crate) fn script_key_of(&self, pane: &Entity<ScriptPane>) -> Option<String> {
        if pane.entity_id() == self.mission_pane.entity_id() {
            return Some(MISSION_KEY.to_owned());
        }
        self.script_files
            .iter()
            .find(|tab| tab.pane.entity_id() == pane.entity_id())
            .map(|tab| script_file_key(&tab.file))
    }

    /// The open pane for a script tab's document key.
    pub(crate) fn script_pane_for_key(&self, key: &str) -> Option<Entity<ScriptPane>> {
        if key == MISSION_KEY {
            return Some(self.mission_pane.clone());
        }
        self.script_files
            .iter()
            .find(|tab| script_file_key(&tab.file) == key)
            .map(|tab| tab.pane.clone())
    }

    /// True when the shown pane is the mission's script.
    pub(crate) fn shown_is_mission(&self) -> bool {
        self.script_pane.entity_id() == self.mission_pane.entity_id()
    }

    /// The first open pane that holds unsaved text or a running save. The mission's script comes
    /// first, so a prompt about it is asked before the others.
    pub(crate) fn first_blocking_pane(&self, cx: &App) -> Option<Entity<ScriptPane>> {
        self.script_panes()
            .into_iter()
            .find(|pane| pane.read(cx).blocks_change(cx))
    }

    /// Shows `pane` in the Script tab, and focuses its tab. Switching never prompts.
    pub(crate) fn show_script_pane(&mut self, pane: Entity<ScriptPane>, cx: &mut Context<Self>) {
        if let Some(key) = self.script_key_of(&pane) {
            self.documents.focus(DocKind::Script, &key);
        }
        self.script_pane = pane;
        cx.notify();
    }

    /// Shows the open file at `index` in the tab row. Index 0 is the mission's script.
    #[cfg(test)]
    pub(crate) fn show_script_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(pane) = self.script_panes().get(index).cloned() {
            self.show_script_pane(pane, cx);
        }
    }

    /// Opens `rel`, a path under the open mission's workspace, in its own tab. A file that is
    /// already open shows its tab. The mission's own script shows the mission tab. The mission
    /// does not change, and no prompt is needed: no text is dropped.
    pub(crate) fn open_script_file(
        &mut self,
        rel: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_mission = self
            .runner
            .as_ref()
            .and_then(|runner| runner.mission_relative_path())
            .is_some_and(|mission| mission == rel);
        if is_mission {
            let mission = self.mission_pane.clone();
            self.show_script_pane(mission, cx);
            return;
        }
        let Some(workspace) = self.mission_workspace() else {
            self.set_notice(PYTHON_NO_MISSION_NOTICE, cx);
            return;
        };
        let file = workspace.join(&rel);
        let existing = self
            .script_files
            .iter()
            .find(|tab| tab.file == file)
            .map(|tab| tab.pane.clone());
        if let Some(pane) = existing {
            self.show_script_pane(pane, cx);
            return;
        }
        if self.script_files.len() + 1 >= MAX_SCRIPT_TABS {
            self.set_notice("Close a script tab before opening another file.", cx);
            return;
        }
        self.add_script_file(file, rel, window, cx);
    }

    /// Creates the pane for a file, asks it to load the file, and shows it.
    fn add_script_file(
        &mut self,
        file: PathBuf,
        rel: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.open_mission_session() else {
            self.set_notice(PYTHON_NO_MISSION_NOTICE, cx);
            return;
        };
        // Keyed by the file's own path, so its unsaved text survives a system quit.
        let recovery_file = self
            .runner
            .as_ref()
            .and_then(|runner| runner.config.audit_path.as_ref().ok())
            .and_then(|audit| recovery_path(audit, &file));
        let title = rel.clone();
        let source = Source {
            file: file.clone(),
            path: rel,
            recovery_file,
            session: Arc::new(SessionHold::new(session)),
        };
        let (pane, sub) = Self::build_script_pane(window, cx);
        pane.update(cx, |pane, cx| pane.request_open(Some(source), cx));
        self.documents
            .open(DocKind::Script, &script_file_key(&file), &title);
        self.script_files.push(ScriptFileTab {
            file,
            pane: pane.clone(),
            _sub: sub,
        });
        self.show_script_pane(pane, cx);
    }

    /// Drops the file tabs with no unsaved text when the mission changes. A tab that holds
    /// unsaved text stays open, so its text is not lost. If the shown pane is dropped, the
    /// mission's script is shown.
    pub(crate) fn prune_clean_script_files(&mut self, cx: &App) {
        let mut dropped = Vec::new();
        self.script_files.retain(|tab| {
            let pane = tab.pane.read(cx);
            let keep = pane.blocks_change(cx) || pane.is_unsynchronized();
            if !keep {
                dropped.push(script_file_key(&tab.file));
            }
            keep
        });
        for key in &dropped {
            self.documents.remove(DocKind::Script, key);
        }
        let shown_open = self
            .script_panes()
            .iter()
            .any(|pane| pane.entity_id() == self.script_pane.entity_id());
        if !shown_open {
            self.script_pane = self.mission_pane.clone();
        }
        self.sync_shown_script();
    }

    /// Closes the shown file tab. The mission's script has no close. Unsaved text is asked about
    /// first, on this tab only.
    pub(crate) fn close_script_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown_is_mission() {
            return;
        }
        let Some(file) = self.script_pane.read(cx).open_file() else {
            return;
        };
        if self.script_pane.read(cx).blocks_change(cx) {
            // The prompt is about the shown tab: it is the pane that blocks. Its answer resumes
            // the close for this path (see `resume_after`).
            self.confirm_script_change(AfterConfirm::CloseFile(file), window, cx);
            return;
        }
        self.remove_script_file(&file, cx);
    }

    /// Removes the file tab for `file`, if its text is clean. A tab with unsaved text stays, and
    /// the mission's script is shown when the shown tab is removed.
    pub(crate) fn remove_script_file(&mut self, file: &Path, cx: &mut Context<Self>) {
        let Some(pane) = self
            .script_files
            .iter()
            .find(|tab| tab.file.as_path() == file)
            .map(|tab| tab.pane.clone())
        else {
            return;
        };
        if pane.read(cx).blocks_change(cx) {
            self.set_notice("The file has unsaved text, so it stays open.", cx);
            return;
        }
        let id = pane.entity_id();
        self.script_files.retain(|tab| tab.pane.entity_id() != id);
        self.documents
            .remove(DocKind::Script, &script_file_key(file));
        if self.script_pane.entity_id() == id {
            self.script_pane = self.mission_pane.clone();
        }
        self.sync_shown_script();
        cx.notify();
    }
}
