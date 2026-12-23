//! The agent's tools: every app action, called through an `ActionHandle`.
//!
//! Definitions come from `ActionHandle::list_actions`, so they cannot drift
//! from the action table. The agent never approves, rejects or changes the
//! mode; a call that needs approval waits for an answer on `ApprovalDesk`.

mod format;
mod run_wait;
mod views;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use app_core::actions::{ActionHandle, ActionOutput, CallOutcome};
use futures::future::BoxFuture;
use providers::{ToolCall, ToolDef};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::approval_desk::{Answer, ApprovedAction};
use crate::plan::{PLAN_SENT_TEXT, PROPOSE_PLAN_TOOL, parse_plan, plan_definition};
use crate::question::{
    ASK_USER_TOOL, NO_USER_MESSAGE, answer_content, ask_user_definition, parse_ask,
};
use crate::view::{is_view_tool, view_definitions};
use crate::{
    ApprovalDecision, ApprovalDesk, CallStart, PendingCall, PendingQuestion, QuestionDesk,
    StopHandle, ToolError, Tools, ViewDesk,
};
use format::{error_text, output_text};

/// Longest time a `run.start` call waits for its run to end.
pub const DEFAULT_RUN_WAIT: Duration = Duration::from_secs(60);
/// Longest time a view call waits for the window's answer.
const DEFAULT_VIEW_WAIT: Duration = Duration::from_secs(60);
/// Time between two `run.status` polls while a run is waited on.
pub const DEFAULT_RUN_POLL: Duration = Duration::from_millis(250);

/// The app actions as agent tools.
///
/// Make one per turn. Pass the same `StopHandle` as the session's
/// `SessionLink::stop`, so a stop ends a wait on a run. `started_runs`
/// lists the runs this value started, so the app can stop them.
pub struct ActionTools {
    handle: Arc<ActionHandle>,
    approvals: ApprovalDesk,
    stop: StopHandle,
    run_wait: Duration,
    run_poll: Duration,
    started: Mutex<Vec<String>>,
    /// Where `ask_user` waits for the answer. Without one, no user can answer.
    questions: Option<QuestionDesk>,
    /// Where the view tools wait for the window's answer. Without one, no window answers.
    views: Option<ViewDesk>,
    /// Longest wait for the window's answer.
    view_wait: Duration,
    /// Set once `propose_plan` stored a plan in this value's turn.
    plan_sent: AtomicBool,
}

impl ActionTools {
    pub fn new(handle: ActionHandle, approvals: ApprovalDesk, stop: StopHandle) -> Self {
        Self {
            handle: Arc::new(handle),
            approvals,
            stop,
            run_wait: DEFAULT_RUN_WAIT,
            run_poll: DEFAULT_RUN_POLL,
            started: Mutex::new(Vec::new()),
            questions: None,
            views: None,
            view_wait: DEFAULT_VIEW_WAIT,
            plan_sent: AtomicBool::new(false),
        }
    }

    /// Lets `ask_user` wait for the user's answer on this desk.
    pub fn with_questions(mut self, questions: QuestionDesk) -> Self {
        self.questions = Some(questions);
        self
    }

    /// Lets the view tools wait for the window's answers on this desk.
    pub fn with_views(mut self, views: ViewDesk) -> Self {
        self.views = Some(views);
        self
    }

    /// Changes how long a view call waits for the window's answer.
    pub fn with_view_wait(mut self, wait: Duration) -> Self {
        self.view_wait = wait;
        self
    }

    /// Changes how long a start waits for its run, and how often it polls.
    pub fn with_run_timing(mut self, wait: Duration, poll: Duration) -> Self {
        self.run_wait = wait;
        self.run_poll = poll;
        self
    }

    /// Ids of the runs started through this value, oldest first. A run is
    /// listed as soon as its start is approved or allowed, even if the wait
    /// for it was cut short.
    pub fn started_runs(&self) -> Vec<String> {
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn record_run(&self, run_id: &str) {
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(run_id.to_string());
    }

    /// Run one action call on a blocking thread, since `ActionHandle::call`
    /// is synchronous.
    async fn invoke(&self, name: &str, args: Value) -> Result<CallOutcome, ToolError> {
        let handle = Arc::clone(&self.handle);
        let name = name.to_string();
        match tokio::task::spawn_blocking(move || handle.call(&name, args)).await {
            Ok(Ok(outcome)) => Ok(outcome),
            Ok(Err(err)) => Err(error_text(err)),
            Err(_) => Err(ToolError::new("the action thread stopped early")),
        }
    }

    async fn start<'a>(&'a self, call: &'a ToolCall) -> CallStart<'a> {
        if call.name == ASK_USER_TOOL {
            return self.start_question(call);
        }
        if call.name == PROPOSE_PLAN_TOOL {
            return self.start_plan(call).await;
        }
        if is_view_tool(&call.name) {
            return self.start_view(call);
        }
        match self.invoke(&call.name, call.arguments.clone()).await {
            Err(err) => CallStart::Run(Box::pin(async move { Err(err) })),
            Ok(CallOutcome::Completed { output }) => CallStart::Run(Box::pin(self.finish(output))),
            Ok(CallOutcome::Pending { request }) => {
                // Register before the session shows the request, so an answer
                // from the app cannot arrive before the agent is waiting.
                let answer = self.approvals.wait_for(&request.id);
                CallStart::Pending(PendingCall {
                    request_id: request.id,
                    decision: Box::pin(self.decide(answer)),
                })
            }
        }
    }

    /// Stores the plan through the action handle, which checks the mode and the text. The
    /// result tells the model to stop. The session ends the turn after this reply.
    async fn start_plan<'a>(&'a self, call: &'a ToolCall) -> CallStart<'a> {
        let stored = match parse_plan(&call.arguments) {
            Ok(text) => {
                let handle = Arc::clone(&self.handle);
                match tokio::task::spawn_blocking(move || handle.propose_plan(&text)).await {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(err)) => Err(error_text(err)),
                    Err(_) => Err(ToolError::new("the action thread stopped early")),
                }
            }
            Err(err) => Err(err),
        };
        match stored {
            Ok(()) => {
                self.plan_sent.store(true, Ordering::SeqCst);
                CallStart::Run(Box::pin(async {
                    Ok::<String, ToolError>(PLAN_SENT_TEXT.to_string())
                }))
            }
            Err(err) => CallStart::Run(Box::pin(async move { Err(err) })),
        }
    }

    /// Checks the question and registers its wait before the session shows it.
    /// The answer is conversation text, so no approval is involved.
    fn start_question<'a>(&'a self, call: &'a ToolCall) -> CallStart<'a> {
        let request = match parse_ask(&call.arguments) {
            Ok(request) => request,
            Err(err) => return CallStart::Run(Box::pin(async move { Err(err) })),
        };
        let Some(desk) = self.questions.as_ref() else {
            let no_user = ToolError::new(NO_USER_MESSAGE);
            return CallStart::Run(Box::pin(async move { Err(no_user) }));
        };
        let reply = desk.wait_for(&call.id, &request);
        CallStart::Question(PendingQuestion {
            request,
            answer: Box::pin(async move { reply.await.ok() }),
        })
    }

    async fn decide<'a>(&'a self, answer: oneshot::Receiver<Answer>) -> ApprovalDecision<'a> {
        match answer.await {
            Ok(Answer::Approved(action)) => {
                ApprovalDecision::Approved(Box::pin(self.finish_approved(action)))
            }
            Ok(Answer::Rejected(why)) => ApprovalDecision::Rejected(ToolError::new(why)),
            Ok(Answer::Cancelled(why)) => ApprovalDecision::Cancelled(ToolError::new(why)),
            Err(_) => {
                ApprovalDecision::Cancelled(ToolError::new("the approval request was dropped"))
            }
        }
    }

    async fn finish_approved(&self, action: ApprovedAction) -> Result<String, ToolError> {
        match action.await {
            Ok(output) => self.finish(output).await,
            Err(err) => Err(error_text(err)),
        }
    }

    /// The text the model gets for a finished action. A started run is
    /// waited on here, and its status summary is returned.
    async fn finish(&self, output: ActionOutput) -> Result<String, ToolError> {
        if let ActionOutput::RunStart { run_id } = &output {
            self.record_run(run_id);
            return self.wait_for_run(run_id).await;
        }
        output_text(&output)
    }
}

impl Tools for ActionTools {
    fn definitions(&self) -> Vec<ToolDef> {
        let mut defs: Vec<ToolDef> = self
            .handle
            .list_actions()
            .into_iter()
            .map(|spec| ToolDef {
                name: spec.tool_name.to_string(),
                description: spec.description.to_string(),
                schema: spec.input_schema,
            })
            .collect();
        defs.push(ask_user_definition());
        defs.push(plan_definition());
        defs.extend(view_definitions());
        defs
    }

    fn plan_proposed(&self) -> bool {
        self.plan_sent.load(Ordering::SeqCst)
    }

    /// Runs a call to the end, waiting for an answer if it needs approval.
    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        Box::pin(async move {
            match self.start(call).await {
                CallStart::Run(action) => action.await,
                CallStart::Pending(pending) => match pending.decision.await {
                    ApprovalDecision::Approved(action) => action.await,
                    ApprovalDecision::Rejected(err) | ApprovalDecision::Cancelled(err) => Err(err),
                },
                CallStart::Question(question) => {
                    let PendingQuestion { request, answer } = question;
                    Ok(answer_content(&request, answer.await))
                }
            }
        })
    }

    fn start_call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, CallStart<'a>> {
        Box::pin(self.start(call))
    }
}
