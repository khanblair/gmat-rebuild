//! Window handling for a run started by the agent or an MCP client.

use std::time::Instant;

use gpui_kit::Context;
use ui::components::{RunPhase, RunStatus};

use crate::run_controller::ActiveRun;
use crate::shell::MainWindow;

impl MainWindow {
    /// Follows an external run through the same polling and output flow as a toolbar run.
    /// Returns false when another run is still live or no runner exists.
    pub(crate) fn follow_agent_run(&mut self, run_id: String, cx: &mut Context<Self>) -> bool {
        let Some(runner) = self.runner.as_ref() else {
            return false;
        };
        if runner.has_busy_run() {
            return false;
        }
        self.clear_plots(cx);
        let Some(runner) = self.runner.as_mut() else {
            return false;
        };
        let mission_name = runner.mission_name().unwrap_or_default().to_owned();
        runner.clear_solver_progress();
        let epoch = runner.generation;
        runner.active_run = Some(ActiveRun {
            id: run_id.clone(),
            mission_name,
            started_instant: Instant::now(),
            started_utc: None,
            live: true,
        });
        runner.status_message = Some("Running".to_owned());
        self.run_status = RunStatus::new(RunPhase::Queued);
        self.start_poll_loop(epoch, run_id.clone(), cx);
        self.start_plot_updates(&run_id, cx);
        self.summary_run_started(cx);
        cx.notify();
        true
    }
}
