//! An MCP client's run waits while an Apply is in progress, as the agent's run does. The server
//! asks before the call reaches the session, so the permission check, and the card when there
//! is one, come after the Apply and read the applied script.

use std::time::Duration;

use gpui_kit::{AsyncApp, Context, WeakEntity};
use tokio::sync::oneshot;

use crate::shell::MainWindow;

/// How often the wait looks again.
const RECHECK: Duration = Duration::from_millis(50);
/// What the notice says will happen when the Apply ends.
const THEN: &str = "The MCP client's run is checked when it ends";

impl MainWindow {
    /// Answers once no Apply is in progress. A client that leaves ends the wait. A socket stop,
    /// a mission switch or a closed window drop `reply`, which starts nothing.
    pub(super) fn mcp_hold_run(&mut self, reply: oneshot::Sender<()>, cx: &mut Context<Self>) {
        if !self.apply_holds(THEN, cx) {
            let _ = reply.send(());
            return;
        }
        let generation = self.mcp.generation();
        cx.spawn(async move |this, cx| release_after_apply(this, cx, generation, reply).await)
            .detach();
    }

    /// Whether an Apply still holds a run of socket `generation`. `None` once that socket is
    /// gone.
    fn mcp_run_held(&self, generation: u64) -> Option<bool> {
        let served = self.mcp.generation() == generation;
        served.then(|| self.resource_book.applying.is_some())
    }
}

async fn release_after_apply(
    this: WeakEntity<MainWindow>,
    cx: &mut AsyncApp,
    generation: u64,
    reply: oneshot::Sender<()>,
) {
    while !reply.is_closed() {
        cx.background_executor().timer(RECHECK).await;
        match this.read_with(cx, |this, _| this.mcp_run_held(generation)) {
            Ok(Some(true)) => {}
            Ok(Some(false)) => break,
            Ok(None) | Err(_) => return,
        }
    }
    // Fails when the client left, and then nothing waits for it.
    let _ = reply.send(());
}
