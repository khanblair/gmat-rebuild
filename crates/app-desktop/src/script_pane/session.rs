//! The action session the script pane reads and writes through. The pane's copies of it are
//! shared through `Arc<SessionHold>`, so dropping the last pane copy on the interface thread
//! never drops the session there: `Drop` hands the session to a detached thread, as the run
//! controller does.

use std::ops::Deref;
use std::sync::Arc;

use app_core::actions::ActionSession;

use crate::run_controller::stop_wait::drop_session_copy_detached;

pub(crate) struct SessionHold(Option<Arc<ActionSession>>);

impl SessionHold {
    pub(crate) fn new(session: Arc<ActionSession>) -> Self {
        Self(Some(session))
    }
}

impl Deref for SessionHold {
    type Target = ActionSession;

    fn deref(&self) -> &ActionSession {
        self.0.as_deref().expect("the session is held until drop")
    }
}

impl Drop for SessionHold {
    fn drop(&mut self) {
        if let Some(session) = self.0.take() {
            drop_session_copy_detached(session);
        }
    }
}
