//! Main window hooks for the plot workspace.

use gpui_kit::Context;

use crate::shell::MainWindow;

impl MainWindow {
    pub(crate) fn clear_plots(&mut self, cx: &mut Context<Self>) {
        self.plot_workspace.update(cx, |plots, cx| plots.clear(cx));
    }

    pub(crate) fn start_plot_updates(&self, run_id: &str, cx: &mut Context<Self>) {
        let Some(session) = self
            .runner
            .as_ref()
            .and_then(|runner| runner.session.clone())
        else {
            return;
        };
        let run_id = run_id.to_owned();
        self.plot_workspace.update(cx, |plots, cx| {
            plots.start(session, run_id, cx);
        });
    }
}
