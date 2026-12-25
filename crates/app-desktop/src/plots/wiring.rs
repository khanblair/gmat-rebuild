//! Main window hooks for the plot workspace.

use std::path::PathBuf;

use gpui_kit::Context;

use crate::documents::DocKind;
use crate::gmat_install;
use crate::shell::MainWindow;

use super::textures;

impl MainWindow {
    pub(crate) fn clear_plots(&mut self, cx: &mut Context<Self>) {
        self.plot_workspace.update(cx, |plots, cx| plots.clear(cx));
    }

    pub(crate) fn start_plot_updates(&self, run_id: &str, cx: &mut Context<Self>) {
        let Some(runner) = self.runner.as_ref() else {
            return;
        };
        let Some(session) = runner.session.clone() else {
            return;
        };
        let folder = self.plot_texture_folder();
        let run_id = run_id.to_owned();
        self.plot_workspace.update(cx, |plots, cx| {
            plots.set_texture_folder(folder);
            plots.start(session, run_id, cx);
        });
    }

    fn plot_texture_folder(&self) -> Option<PathBuf> {
        let runner = self.runner.as_ref()?;
        runner
            .installed_folder()
            .map(gmat_install::texture_dir)
            .or_else(|| {
                runner
                    .engine
                    .as_ref()
                    .map(|engine| textures::texture_folder(&engine.engine))
            })
    }

    /// Opens the tab of one plot of a run. An earlier run's plots are read and shown in place
    /// of the open run's, which stay as they are.
    pub(crate) fn open_run_plot(&mut self, run_id: &str, name: &str, cx: &mut Context<Self>) {
        let Some(session) = self
            .runner
            .as_ref()
            .and_then(|runner| runner.session.clone())
        else {
            return;
        };
        let folder = self.plot_texture_folder();
        let (run_id, plot) = (run_id.to_owned(), name.to_owned());
        self.plot_workspace.update(cx, |plots, cx| {
            if plots.run_id() == Some(run_id.as_str()) {
                plots.show_current(cx);
                plots.reopen(&plot, session, cx);
                return;
            }
            plots.set_texture_folder(folder);
            plots.show_past(session.clone(), run_id, cx);
            if let Some(past) = plots.past().cloned() {
                past.update(cx, |past, cx| past.reopen(&plot, session, cx));
            }
        });
        self.show_plot_tab(name, cx);
    }

    /// Focuses the tab of the plot `name`, and opens it first when it is closed.
    pub(crate) fn show_plot_tab(&mut self, name: &str, cx: &mut Context<Self>) {
        self.documents.open(DocKind::Plot, name, name);
        self.label_plot_runs(cx);
        cx.notify();
    }

    /// Tells the plot bars which run their data is from, once the runs are listed.
    pub(crate) fn label_plot_runs(&self, cx: &mut Context<Self>) {
        let tree = self.output_tree.clone();
        let label = move |run_id: Option<&str>, cx: &mut Context<Self>| {
            let number = tree.read(cx).run_number(run_id?)?;
            Some(format!("run {number}"))
        };
        let plots = self.plot_workspace.clone();
        let current = label(plots.read(cx).run_id().map(str::to_owned).as_deref(), cx);
        plots.update(cx, |plots, cx| plots.set_run_label(current, cx));
        let Some(past) = plots.read(cx).past().cloned() else {
            return;
        };
        let earlier = label(past.read(cx).run_id().map(str::to_owned).as_deref(), cx);
        past.update(cx, |past, cx| past.set_run_label(earlier, cx));
    }
}
