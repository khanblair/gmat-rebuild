//! The approval hook. The app implements [`Approver`]; the server only asks it.

use std::future::Future;
use std::pin::Pin;

use app_core::actions::{ActionError, ActionOutput, PendingSummary};

/// A boxed future that may be sent between threads.
pub type BoxedFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The approved action. Awaiting it approves the request in the session and
/// runs the action, normally by calling `ActionSession::approve` on a
/// blocking thread.
pub type ApprovedRun = BoxedFuture<'static, Result<ActionOutput, ActionError>>;

/// The answer to one pending request.
pub enum Verdict {
    /// The user approved. The server awaits the run and reports its output.
    /// If the run fails, the server rejects the request in the session.
    Approve(ApprovedRun),
    /// The user refused, with the reason shown to the client. The server
    /// rejects the request in the session itself; the app does not need to.
    Refuse(String),
}

/// Decides pending MCP requests. The app implements it with its
/// `ActionSession`, which the server never holds.
///
/// The server calls `decide` once per pending request, under a time limit.
/// Dropping the returned future withdraws the request (a client cancel, a
/// disconnect or the time limit). The server then rejects the request in the
/// session itself, so the implementation needs no drop guard. Nothing runs
/// unless `decide` returns `Verdict::Approve` and that run is awaited.
pub trait Approver: Send + Sync {
    fn decide(&self, request: PendingSummary) -> BoxedFuture<'_, Verdict>;

    /// Awaited before a `run.start` call reaches the session, so the app can hold it while
    /// something changes the files a run reads. The permission check comes after the wait, on
    /// the files as they then are, so this never takes the place of it. `Err` refuses the call
    /// with that reason. The server drops the future on a client cancel or a disconnect, and
    /// then nothing starts.
    fn before_run_start(&self) -> BoxedFuture<'_, Result<(), String>> {
        Box::pin(std::future::ready(Ok(())))
    }
}
