//! Takes the agent's view requests to the window and sends each answer back.
//!
//! A live turn polls its view desk every 50 ms. A named report is read on a background
//! thread first, as the window reads reports. The request is then answered in a deferred
//! window update, so the window is never borrowed twice. Every request gets exactly one
//! answer: an error when the window is missing or closed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use agent::{ViewAnswer, ViewCall, ViewDesk, ViewRequest};
use app_core::actions::ActionSession;
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Context, Entity, Task, WeakEntity};

use crate::agent_wiring::background_then;
use crate::output_load::{ReportText, read_report_text};
use crate::shell::MainWindow;

/// Given when the window cannot take a view request.
pub(crate) const WINDOW_GONE: &str = "The window is closed, so it cannot show this view.";
/// How often a live turn looks for new view requests.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// The view desk of one live turn. The poll ends when the link is dropped.
pub(crate) struct ViewLink {
    pub(crate) desk: ViewDesk,
    _poll: Task<()>,
}

/// A request on its way to the window, with the desk it is answered on.
pub(crate) struct PendingView {
    pub(crate) desk: ViewDesk,
    pub(crate) call: ViewCall,
}

/// A report the window must read before it can answer.
pub(crate) struct ReportRead {
    pub(crate) session: Arc<ActionSession>,
    pub(crate) run_id: String,
    pub(crate) path: String,
}

/// Starts polling the desk of one turn. The poll ends when the turn's session stops
/// running or a newer turn starts.
pub(crate) fn start_view_link(
    cx: &mut Context<MainWindow>,
    generation: u64,
    running: Arc<AtomicBool>,
) -> ViewLink {
    let desk = ViewDesk::new();
    let poll_desk = desk.clone();
    let poll = cx.spawn(async move |this, cx| {
        poll_views(this, cx, generation, poll_desk, running).await;
    });
    ViewLink { desk, _poll: poll }
}

async fn poll_views(
    this: WeakEntity<MainWindow>,
    cx: &mut AsyncApp,
    generation: u64,
    desk: ViewDesk,
    running: Arc<AtomicBool>,
) {
    let bg = cx.background_executor().clone();
    loop {
        let current = this.update(cx, |this, cx| {
            if this.agent_generation != generation {
                return false;
            }
            for call in desk.take_requests() {
                this.queue_view_call(&desk, call, cx);
            }
            true
        });
        // A failed update means the window is gone. The last take above is still answered.
        if !matches!(current, Ok(true)) || !running.load(Ordering::SeqCst) {
            break;
        }
        bg.timer(POLL_INTERVAL).await;
    }
}

impl MainWindow {
    /// Starts the work one view request needs. A named report is read in the background
    /// first. A request that cannot start is answered at once with its error.
    fn queue_view_call(&mut self, desk: &ViewDesk, call: ViewCall, cx: &mut Context<Self>) {
        let pending = PendingView {
            desk: desk.clone(),
            call,
        };
        match self.report_read_for(&pending.call.request, cx) {
            Err(message) => {
                pending.desk.answer(&pending.call.call_id, Err(message));
            }
            Ok(None) => self.finish_view_call(pending, None, cx),
            Ok(Some(read)) => {
                background_then(
                    cx,
                    move || read_report_text(&read.session, &read.run_id, &read.path),
                    move |this, text, cx| this.finish_view_call(pending, Some(text), cx),
                )
                .detach();
            }
        }
    }

    /// Answers one request on the window. The answer comes in a deferred update, so the
    /// window is not borrowed while it is already being updated.
    fn finish_view_call(
        &mut self,
        pending: PendingView,
        read: Option<Result<ReportText, String>>,
        cx: &mut Context<Self>,
    ) {
        let PendingView { desk, call } = pending;
        let Some(handle) = self.window_handle else {
            desk.answer(&call.call_id, Err(WINDOW_GONE.to_owned()));
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            let answer = answer_on_window(handle, &shell, &call.request, read, cx);
            desk.answer(&call.call_id, answer);
        });
    }
}

/// Runs the answer on the window. A window that cannot be reached gives an error.
fn answer_on_window(
    handle: AnyWindowHandle,
    shell: &Entity<MainWindow>,
    request: &ViewRequest,
    read: Option<Result<ReportText, String>>,
    cx: &mut App,
) -> ViewAnswer {
    handle
        .update(cx, |_, window, cx| {
            shell.update(cx, |this, cx| this.answer_view(request, read, window, cx))
        })
        .unwrap_or_else(|_| Err(WINDOW_GONE.to_owned()))
}
