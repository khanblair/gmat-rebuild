//! Plot reads through the action session. These are reads, not actions: they
//! write no audit line.

use crate::action_types::ActionError;
use crate::actions::ActionSession;
use crate::run_plots::{PlotPointsRead, RunPlotList};

impl ActionSession {
    /// The plots of a run and their summaries. A run that is no longer held
    /// has no plots. An unknown run id is an error.
    pub fn run_plots(&self, run_id: &str) -> Result<RunPlotList, ActionError> {
        Ok(self.runs.registry().run_plots(run_id)?)
    }

    /// One plot's kept points numbered after `after_point` (0 for all kept).
    /// Returns `None` when the run has no plot with `plot_id`, or is no longer
    /// held. An unknown run id is an error.
    pub fn run_plot_points(
        &self,
        run_id: &str,
        plot_id: u64,
        after_point: u64,
    ) -> Result<Option<PlotPointsRead>, ActionError> {
        Ok(self
            .runs
            .registry()
            .run_plot_points(run_id, plot_id, after_point)?)
    }
}
