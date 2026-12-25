//! A run the agent starts waits while an Apply is in progress, as Run, open and quit do.
//!
//! A run that needs a card waits at the card: Allow does nothing until the Apply ends. This is
//! the gate for a run that starts with no card. The session thread asks the window, which
//! replies once no Apply is in progress. A stop ends the wait and nothing starts.

use std::sync::Arc;
use std::time::Duration;

use agent::{ActionTools, CallStart, StopHandle, ToolError, Tools};
use app_core::actions::action_name_of;
use futures::future::BoxFuture;
use gpui_kit::Context;
use providers::{ToolCall, ToolDef};
use tokio::sync::{mpsc, oneshot};

use crate::shell::MainWindow;

/// The action that starts a run. A call may name it by this or by its tool name.
const RUN_ACTION: &str = "run.start";
/// How often both sides look again while they wait.
const RECHECK: Duration = Duration::from_millis(50);
/// The result of a run that was asked for and never started.
const NOT_STARTED: &str = "The run did not start: the turn was stopped while an edit was being \
                           applied to the mission.";

/// Asks the window to reply once no Apply is in progress.
pub(crate) type ApplyAsk = mpsc::UnboundedSender<oneshot::Sender<()>>;

fn starts_a_run(name: &str) -> bool {
    action_name_of(name) == Some(RUN_ACTION)
}

/// The turn's tools, with `run.start` held back while an Apply is in progress.
pub(crate) struct RunGate {
    tools: Arc<ActionTools>,
    stop: StopHandle,
    window: ApplyAsk,
}

impl RunGate {
    pub(crate) fn new(tools: Arc<ActionTools>, stop: StopHandle, window: ApplyAsk) -> Self {
        Self {
            tools,
            stop,
            window,
        }
    }

    async fn may_start(&self) -> Result<(), ToolError> {
        wait_for_window(&self.stop, &self.window).await
    }
}

/// Waits for the window to say a run may start. An error when the turn stops first, or when
/// the window is gone.
async fn wait_for_window(stop: &StopHandle, window: &ApplyAsk) -> Result<(), ToolError> {
    let not_started = || ToolError::new(NOT_STARTED);
    let (reply, mut answer) = oneshot::channel();
    window.send(reply).map_err(|_| not_started())?;
    loop {
        if stop.is_stopped() {
            return Err(not_started());
        }
        match answer.try_recv() {
            Ok(()) => return Ok(()),
            Err(oneshot::error::TryRecvError::Empty) => tokio::time::sleep(RECHECK).await,
            Err(oneshot::error::TryRecvError::Closed) => return Err(not_started()),
        }
    }
}

impl Tools for RunGate {
    fn definitions(&self) -> Vec<ToolDef> {
        self.tools.definitions()
    }

    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        Box::pin(async move {
            if starts_a_run(&call.name) {
                self.may_start().await?;
            }
            self.tools.call(call).await
        })
    }

    fn start_call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, CallStart<'a>> {
        Box::pin(async move {
            if starts_a_run(&call.name)
                && let Err(err) = self.may_start().await
            {
                return CallStart::Run(Box::pin(std::future::ready(Err(err))));
            }
            self.tools.start_call(call).await
        })
    }

    fn plan_proposed(&self) -> bool {
        self.tools.plan_proposed()
    }
}

fn is_applying(window: &MainWindow, _: &gpui_kit::App) -> bool {
    window.resource_book.applying.is_some()
}

/// Answers a session's asks, each once no Apply is in progress. The task ends with the
/// session, or with the window.
pub(crate) fn answer_apply_asks(
    cx: &mut Context<MainWindow>,
    mut asks: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
) {
    cx.spawn(async move |this, cx| {
        while let Some(reply) = asks.recv().await {
            let held = this.update(cx, |this, cx| {
                this.apply_holds("The agent's run starts when it ends", cx)
            });
            let Ok(mut held) = held else { return };
            while held {
                cx.background_executor().timer(RECHECK).await;
                held = match this.read_with(cx, is_applying) {
                    Ok(applying) => applying,
                    Err(_) => return,
                };
            }
            let _ = reply.send(());
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use agent::StopHandle;
    use tokio::sync::mpsc;

    use super::{RECHECK, wait_for_window};

    fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn a_run_waits_until_the_window_replies() {
        block_on(async {
            let (ask, mut asks) = mpsc::unbounded_channel();
            let stop = StopHandle::new();
            let window = async {
                let reply: tokio::sync::oneshot::Sender<()> = asks.recv().await.expect("an ask");
                tokio::time::sleep(RECHECK * 3).await;
                assert!(!reply.is_closed(), "the run is still waiting");
                reply.send(()).expect("the run takes the reply");
            };
            let (result, ()) = futures::join!(wait_for_window(&stop, &ask), window);
            assert!(result.is_ok());
        });
    }

    #[test]
    fn a_stop_ends_the_wait_and_nothing_starts() {
        block_on(async {
            let (ask, mut asks) = mpsc::unbounded_channel();
            let stop = StopHandle::new();
            let window = async {
                let reply: tokio::sync::oneshot::Sender<()> = asks.recv().await.expect("an ask");
                stop.stop();
                tokio::time::sleep(Duration::from_millis(200)).await;
                drop(reply);
            };
            let (result, ()) = futures::join!(wait_for_window(&stop, &ask), window);
            assert!(result.is_err());
        });
    }

    #[test]
    fn a_closed_window_starts_nothing() {
        block_on(async {
            let (ask, asks) = mpsc::unbounded_channel();
            drop(asks);
            assert!(wait_for_window(&StopHandle::new(), &ask).await.is_err());
        });
    }
}
