//! Runs the view tools. Each call waits for the window's answer on `ViewDesk`.

use std::time::Duration;

use providers::ToolCall;
use serde_json::Value;
use tokio::sync::oneshot::{self, error::RecvError};
use tokio::time::error::Elapsed;

use super::ActionTools;
use super::format::{MAX_RESULT_BYTES, cap_text, error_text};
use crate::view::{
    NO_WINDOW_ANSWER_MESSAGE, NO_WINDOW_MESSAGE, VIEW_STOPPED_MESSAGE, VIEW_TIMEOUT_MESSAGE,
    ViewAnswer, ViewDesk, WINDOW_ANSWER_HEADER, parse_view,
};
use crate::{CallStart, StopHandle, ToolError};

impl ActionTools {
    /// Starts a view call. The arguments are checked first, then the desk, as
    /// `ask_user` does. The call is not an action, so it needs no approval.
    pub(super) fn start_view<'a>(&'a self, call: &'a ToolCall) -> CallStart<'a> {
        let request = match parse_view(&call.name, &call.arguments) {
            Ok(request) => request,
            Err(err) => return CallStart::Run(Box::pin(async move { Err(err) })),
        };
        let Some(desk) = self.views.as_ref() else {
            let no_window = ToolError::new(NO_WINDOW_MESSAGE);
            return CallStart::Run(Box::pin(async move { Err(no_window) }));
        };
        let call_id = call.id.clone();
        let reply = desk.wait_for(&call.id, request);
        CallStart::Run(Box::pin(await_window(
            desk.clone(),
            call_id,
            reply,
            self.stop.clone(),
            self.view_wait,
        )))
    }
}

/// Waits for the window's answer, for at most the view wait. A stop ends the wait
/// at once. The session does not race a running tool with a stop, so this wait
/// must watch it itself. However the wait ends, its request is removed from the
/// desk, so the window never opens a view that nobody waits for.
async fn await_window(
    desk: ViewDesk,
    call_id: String,
    reply: oneshot::Receiver<ViewAnswer>,
    stop: StopHandle,
    wait: Duration,
) -> Result<String, ToolError> {
    let timed = tokio::select! {
        biased;
        () = stop.stopped() => None,
        timed = tokio::time::timeout(wait, reply) => Some(timed),
    };
    desk.cancel(&call_id);
    match timed {
        None => Err(ToolError::new(VIEW_STOPPED_MESSAGE)),
        Some(timed) => window_result(timed),
    }
}

/// The text of the window's answer, or the tool error for a wait that did not end in one.
fn window_result(
    timed: Result<Result<ViewAnswer, RecvError>, Elapsed>,
) -> Result<String, ToolError> {
    match timed {
        Err(_) => Err(ToolError::new(VIEW_TIMEOUT_MESSAGE)),
        Ok(Err(_)) => Err(ToolError::new(NO_WINDOW_ANSWER_MESSAGE)),
        Ok(Ok(Ok(value))) => Ok(window_text(&value)),
        Ok(Ok(Err(why))) => Err(error_text(why)),
    }
}

/// The text the model gets: a header that marks the JSON as data, then the JSON, capped.
fn window_text(value: &Value) -> String {
    cap_text(format!("{WINDOW_ANSWER_HEADER}\n{value}"), MAX_RESULT_BYTES)
}
