//! Solver progress reads for the user's run panel.

use crate::action_types::ActionError;
use crate::actions::ActionSession;
use crate::run_progress::RunProgress;

impl ActionSession {
    /// The bounded solver progress of a run. No audit line is written because
    /// this is a read for the user's panel.
    pub fn run_progress(&self, run_id: &str) -> Result<RunProgress, ActionError> {
        Ok(self.runs.registry().run_progress(run_id)?)
    }
}
