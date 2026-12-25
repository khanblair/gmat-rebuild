//! Changes the engine of an open session. The session stays the same object, so the agent and
//! MCP handles keep the permission mode, rules, session allowances, pending approvals and undo
//! history, and use the new engine from their next call.

use std::path::PathBuf;
use std::sync::PoisonError;

use crate::actions::ActionSession;

impl ActionSession {
    /// Points the session at another engine and GMAT install, or at none. Later runs, checks,
    /// help pages and catalog reads use it, with the plugins that are turned off by then. A run
    /// that is live keeps what it was started with. Blocking: it closes the kept host of the
    /// last run.
    pub fn reconfigure_engine(&self, engine: Option<(PathBuf, PathBuf)>, install: Option<PathBuf>) {
        self.runs.set_engine(engine, install);
        *self.catalog.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// True while a run of this session is live or reserved, whoever started it. Never waits.
    #[must_use]
    pub fn has_open_runs(&self) -> bool {
        !self.runs.registry().is_idle()
    }
}
