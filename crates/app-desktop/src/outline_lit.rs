//! The outline fills the row of the document in front, and only that row. With the script, the
//! side by side plots or no tab in front, no row is filled.

use gpui_kit::Context;
use ui::components::OutputSelection;

use crate::documents::DocKind;
use crate::shell::MainWindow;

impl MainWindow {
    /// Tells the three trees which row to fill. Called on each draw, so every way of changing
    /// the front tab is covered. A tree is redrawn only when its row changes.
    pub(crate) fn light_outline(&mut self, cx: &mut Context<Self>) {
        let front = self
            .documents
            .focused()
            .map(|tab| (tab.kind, tab.key.clone()));
        let kind = front.as_ref().map(|(kind, _)| *kind);
        let resource = front
            .as_ref()
            .filter(|(kind, _)| *kind == DocKind::Resource)
            .map(|(_, name)| name.clone());
        let command = (kind == Some(DocKind::Command))
            .then(|| self.mission_book.summary.selected.clone())
            .flatten();
        let output = match kind {
            Some(DocKind::Record) => self
                .record
                .run_id
                .clone()
                .map(|run_id| OutputSelection::Record { run_id }),
            Some(DocKind::Report) => self
                .output
                .report_run
                .clone()
                .zip(self.output.report_file.clone())
                .map(|(run_id, file_id)| OutputSelection::File { run_id, file_id }),
            Some(DocKind::Plot) => front.map(|(_, name)| name).and_then(|name| {
                let plots = self.plot_workspace.read(cx);
                let shown = plots.past().map_or(plots, |past| past.read(cx));
                let run_id = shown.run_id()?.to_owned();
                Some(OutputSelection::Plot { run_id, name })
            }),
            _ => None,
        };
        self.resource_book
            .tree
            .update(cx, |tree, cx| tree.set_lit(resource, cx));
        self.mission_book
            .tree
            .update(cx, |tree, cx| tree.set_lit(command, cx));
        self.output_tree
            .update(cx, |tree, cx| tree.set_lit(output, cx));
    }
}

#[cfg(test)]
#[path = "outline_lit_tests.rs"]
mod tests;
