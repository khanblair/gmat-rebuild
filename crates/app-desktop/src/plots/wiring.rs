//! Main window hooks for the plot workspace.

use gpui_kit::Context;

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
        let folder = runner
            .installed_folder()
            .map(gmat_install::texture_dir)
            .or_else(|| {
                runner
                    .engine
                    .as_ref()
                    .map(|engine| textures::texture_folder(&engine.engine))
            });
        let run_id = run_id.to_owned();
        self.plot_workspace.update(cx, |plots, cx| {
            plots.set_texture_folder(folder);
            plots.start(session, run_id, cx);
        });
    }
}
