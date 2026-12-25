//! The main window's document tabs: which tab shows, and how a tab is focused, kept, closed and
//! renamed. The list and its rules are in `documents.rs`; the tab row is drawn in
//! `panels/doc_tabs.rs`. Moved here from `shell.rs` to keep that file within its line limit.

use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use crate::documents::{DocKind, Documents};
use crate::panels::work_area::WorkTab;
use crate::plots::PlotWorkspace;
use crate::resource_ops::WriteOp;
use crate::shell::MainWindow;

/// The key of the mission's script tab. A file's key is its absolute path, so the two never clash.
pub(crate) const MISSION_KEY: &str = "mission";
/// The key of the plot tab. There is one plot view.
pub(crate) const PLOT_KEY: &str = "plot";
/// The key of the report tab. There is one report viewer.
pub(crate) const REPORT_KEY: &str = "report";

/// The tabs at startup: the mission's script, focused.
pub(crate) fn startup_documents() -> Documents {
    let mut documents = Documents::new();
    documents.set_home(DocKind::Script, MISSION_KEY, "Mission script");
    documents
}

impl MainWindow {
    /// The plot view. Its first plot adds the Plot tab.
    pub(crate) fn build_plot_workspace(cx: &mut Context<Self>) -> Entity<PlotWorkspace> {
        let plots = cx.new(PlotWorkspace::new);
        cx.observe(&plots, |this, plots, cx| {
            let available = plots.read(cx).has_plots();
            if this.documents.offer_plot(PLOT_KEY, available) {
                cx.notify();
            }
        })
        .detach();
        plots
    }

    /// The kind of the focused tab, in the older names of the work area's views. A focused command
    /// summary, or no tab at all, reads as the Script view.
    pub fn active_tab(&self) -> WorkTab {
        match self.documents.focused().map(|tab| tab.kind) {
            Some(DocKind::Resource) => WorkTab::Resource,
            Some(DocKind::Plot) => WorkTab::Plot,
            Some(DocKind::Report | DocKind::Record) => WorkTab::Report,
            Some(DocKind::Script | DocKind::Command) | None => WorkTab::Script,
        }
    }

    /// Shows the tab for a view. The agent's view actions, the Output tree and a run's results
    /// all come here. Script shows the shown script pane's tab; Plot and Report open their one tab.
    pub fn set_active_tab(&mut self, tab: WorkTab, cx: &mut Context<Self>) {
        match tab {
            WorkTab::Script => {
                let pane = self.script_pane.clone();
                if let Some(key) = self.script_key_of(&pane) {
                    self.documents.focus(DocKind::Script, &key);
                }
            }
            WorkTab::Resource => {
                let selected = self
                    .resource_book
                    .tree
                    .read(cx)
                    .selected()
                    .map(str::to_owned);
                let first = self
                    .documents
                    .tabs()
                    .iter()
                    .find(|tab| tab.kind == DocKind::Resource)
                    .map(|tab| tab.key.clone());
                if let Some(name) = selected.or(first) {
                    self.open_resource_preview(&name, cx);
                }
            }
            WorkTab::Plot => self.documents.open(DocKind::Plot, PLOT_KEY, "Plot"),
            WorkTab::Report => self.documents.open(DocKind::Report, REPORT_KEY, "Report"),
        }
        self.sync_shown_script();
        cx.notify();
    }

    /// Focuses an open tab, and shows its script when it is a script tab. Returns false if the
    /// tab is not open.
    pub(crate) fn focus_doc(&mut self, kind: DocKind, key: &str, cx: &mut Context<Self>) -> bool {
        let found = self.documents.focus(kind, key);
        self.sync_shown_script();
        cx.notify();
        found
    }

    /// Makes the focused script tab the shown script pane, so the editor follows the tab.
    pub(crate) fn sync_shown_script(&mut self) {
        let Some(tab) = self.documents.focused() else {
            return;
        };
        if tab.kind != DocKind::Script {
            return;
        }
        let key = tab.key.clone();
        if let Some(pane) = self.script_pane_for_key(&key) {
            self.script_pane = pane;
        }
    }

    /// Goes to the next open tab, or the previous one, as a click on it does. A resource tab
    /// with unapplied values elsewhere asks first.
    pub(crate) fn step_doc(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some((kind, key)) = self.documents.neighbour(forward) {
            self.doc_clicked(kind, &key, 1, cx);
        }
    }

    /// Shows resource `name` in a preview tab. The preview is replaced by the next one. A tab that
    /// is already open only gets focus.
    pub(crate) fn open_resource_preview(&mut self, name: &str, cx: &mut Context<Self>) {
        self.documents.open_preview(DocKind::Resource, name, name);
        cx.notify();
    }

    /// A click on a tab. A resource tab also selects its resource in the tree, which shows the
    /// form. A double click keeps the tab, so the next preview leaves it alone.
    pub(crate) fn doc_clicked(
        &mut self,
        kind: DocKind,
        key: &str,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        if kind != DocKind::Resource {
            self.focus_doc(kind, key, cx);
            return;
        }
        if click_count >= 2 {
            self.documents.keep(kind, key);
        }
        let tree_on_it = self.resource_book.tree.read(cx).selected() == Some(key);
        if tree_on_it {
            self.focus_doc(kind, key, cx);
        } else {
            // The tree's select event runs `resource_select`, which focuses the tab.
            self.select_pending(key, cx);
        }
    }

    /// Closes a tab. A script tab asks first when it holds unsaved text. A resource tab with unapplied values stays open, and the window says why.
    pub(crate) fn close_doc(
        &mut self,
        kind: DocKind,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match kind {
            DocKind::Script => {
                if key == MISSION_KEY {
                    self.close_mission_tab(window, cx);
                    return;
                }
                self.focus_doc(kind, key, cx);
                self.close_script_file(window, cx);
            }
            DocKind::Resource => {
                if self.hold_tab_close(key, cx) {
                    return;
                }
                self.documents.remove(kind, key);
                // Focus moved to a neighbour. A neighbouring resource is selected, so its form shows.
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
            DocKind::Command => {
                // Closing the summary tab stops any read in progress, as closing the panel did.
                self.summary_close();
                cx.notify();
            }
            DocKind::Plot | DocKind::Report | DocKind::Record => {
                self.documents.remove(kind, key);
                self.sync_shown_script();
                cx.notify();
            }
        }
    }

    /// True, with a notice, when a resource tab must stay open: its values are not applied, or
    /// they are being applied.
    fn hold_tab_close(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if !self.resource_has_unapplied(key, cx) {
            return false;
        }
        if !self.apply_holds("Close the tab when it ends", cx) {
            self.set_notice(format!("Apply or discard the changes to {key} first."), cx);
        }
        true
    }

    /// True when the form shows this resource with typed values that are not applied.
    fn resource_has_unapplied(&self, key: &str, cx: &App) -> bool {
        let form = self.resource_book.panel.read(cx).form();
        form.resource() == key && !form.is_loading() && form.modified_count() > 0
    }

    /// Drops the resource, plot, report and record tabs when another mission opens. The focused script
    /// tab stays shown, and a closed mission script comes back.
    pub(crate) fn drop_mission_tabs(&mut self) {
        self.documents.drop_kinds(&[
            DocKind::Resource,
            DocKind::Plot,
            DocKind::Report,
            DocKind::Record,
        ]);
        self.documents.restore_home();
        self.sync_shown_script();
    }

    /// Follows the resources a successful write renamed or removed. A renamed resource keeps its
    /// tab under the new name. A removed one loses its tab.
    pub(crate) fn sync_resource_tabs(&mut self, changes: &[WriteOp]) {
        for op in changes {
            match op {
                WriteOp::Rename { name, new_name } => {
                    self.documents
                        .rename(DocKind::Resource, name, new_name, new_name);
                }
                WriteOp::Remove { name } => {
                    self.documents.remove(DocKind::Resource, name);
                }
                _ => {}
            }
        }
        self.sync_shown_script();
    }
}
