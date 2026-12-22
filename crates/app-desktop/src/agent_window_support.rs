//! Helpers for the agent window tests: scripted providers, the window opener and small
//! readers of the agent panel state. Test-only; nothing here runs in the app.

use std::collections::VecDeque;
use std::fs;
use std::sync::Arc;
use std::sync::Mutex;

use app_core::run_check::{CleanChecker, RunChecker};
use futures::future::BoxFuture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use providers::{
    EventStream, Message, Provider, ProviderError, Reply, StreamEvent, ToolCall, ToolDef,
};
use serde_json::json;
use ui::components::{
    AgentPanelEvent, ApprovalDecision, ApprovalRequest, ConversationItem, ToolCallState,
};

use crate::agent_wiring::AgentProviderOverride;
use crate::run_test_support::{LiveEnv, ScriptedLauncher, open_window};
use crate::shell::MainWindow;

/// Replies in order. After the list ends, every call answers with plain text "done".
pub(crate) struct Script {
    steps: Mutex<VecDeque<Reply>>,
}

impl Script {
    pub(crate) fn provider(steps: Vec<Reply>) -> Arc<dyn Provider> {
        Arc::new(Self {
            steps: Mutex::new(steps.into()),
        })
    }
}

impl Provider for Script {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let next = self
            .steps
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| reply("done", Vec::new()));
        Box::pin(async move {
            let mut events = Vec::new();
            if !next.text.is_empty() {
                events.push(Ok(StreamEvent::TextDelta(next.text.clone())));
            }
            events.push(Ok(StreamEvent::Done(next)));
            Ok(Box::pin(futures::stream::iter(events)) as EventStream<'a>)
        })
    }
}

/// Never answers. Used to keep a session running until it is stopped.
pub(crate) struct Stall;

impl Provider for Stall {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        Box::pin(async {
            futures::future::pending::<()>().await;
            Err(ProviderError::IncompleteStream)
        })
    }
}

/// Blocks the session thread for `pause` without yielding, so a stop cannot end it early.
pub(crate) struct Blocking {
    pub(crate) pause: std::time::Duration,
}

impl Provider for Blocking {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let pause = self.pause;
        Box::pin(async move {
            std::thread::sleep(pause);
            Err(ProviderError::IncompleteStream)
        })
    }
}

/// Fails at once, as a provider does when its service is down.
pub(crate) struct Failing;

impl Provider for Failing {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        Box::pin(async { Err(ProviderError::IncompleteStream) })
    }
}

pub(crate) fn reply(text: &str, tool_calls: Vec<ToolCall>) -> Reply {
    Reply {
        text: text.to_owned(),
        tool_calls,
        stop_reason: None,
        provider_data: None,
        usage: None,
    }
}

pub(crate) fn call(id: &str, name: &str, arguments: serde_json::Value) -> ToolCall {
    ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments,
    }
}

/// Opens the window on the first mission, with the given provider and launcher. The
/// pre-run check is a clean fake, so tests do not wait for the engine host.
pub(crate) fn open_mission_window<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    provider: Option<Arc<dyn Provider>>,
    launcher: Arc<ScriptedLauncher>,
) -> (LiveEnv, Entity<MainWindow>, &'a mut VisualTestContext) {
    open_mission_window_with_checker(cx, label, provider, launcher, Arc::new(CleanChecker))
}

/// Same as [`open_mission_window`], with the given pre-run checker.
pub(crate) fn open_mission_window_with_checker<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
    provider: Option<Arc<dyn Provider>>,
    launcher: Arc<ScriptedLauncher>,
    checker: Arc<dyn RunChecker>,
) -> (LiveEnv, Entity<MainWindow>, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    let env = LiveEnv::new(label);
    if let Some(provider) = provider {
        cx.update(|cx| cx.set_global(AgentProviderOverride(provider)));
    }
    let mut config = env.config(env.mission_a.clone(), launcher);
    config.run_checker = Some(checker);
    let (shell, visual) = open_window(cx, config);
    (env, shell, visual)
}

pub(crate) fn send(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, text: &str) {
    let text = text.to_owned();
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(&AgentPanelEvent::SendMessage { text }, cx);
        });
    });
}

pub(crate) fn decide(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
    id: &str,
    decision: ApprovalDecision,
) {
    let id = id.to_owned();
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(&AgentPanelEvent::ApprovalAction { id, decision }, cx);
        });
    });
}

pub(crate) fn stop(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(&AgentPanelEvent::StopTurn, cx);
        });
    });
}

pub(crate) fn approval_card(window: &MainWindow) -> Option<ApprovalRequest> {
    window.agent.items.iter().find_map(|item| match item {
        ConversationItem::Approval(card) => Some(card.clone()),
        _ => None,
    })
}

pub(crate) fn tool_row(window: &MainWindow, name: &str) -> Option<(ToolCallState, Option<String>)> {
    window.agent.items.iter().find_map(|item| match item {
        ConversationItem::ToolCall(row) if row.action == name => {
            Some((row.state, row.detail.clone()))
        }
        _ => None,
    })
}

pub(crate) fn has_text(window: &MainWindow, text: &str) -> bool {
    window
        .agent
        .items
        .iter()
        .any(|item| matches!(item, ConversationItem::AgentText { text: t, .. } if t == text))
}

/// Text of the last line that ends a turn with a detail, if any.
pub(crate) fn end_detail(window: &MainWindow) -> Option<String> {
    window.agent.items.iter().rev().find_map(|item| match item {
        ConversationItem::EndLine {
            detail: Some(text), ..
        } => Some(text.clone()),
        _ => None,
    })
}

pub(crate) fn user_message_count(window: &MainWindow) -> usize {
    window
        .agent
        .items
        .iter()
        .filter(|item| matches!(item, ConversationItem::UserMessage { .. }))
        .count()
}

pub(crate) fn session_pending(window: &MainWindow) -> usize {
    window.open_mission_session().map_or(0, |session| {
        session.pending_requests().map_or(0, |p| p.len())
    })
}

pub(crate) fn edit_script(env: &LiveEnv) -> String {
    fs::read_to_string(&env.mission_a).expect("read mission")
}

pub(crate) fn edit_args() -> serde_json::Value {
    json!({ "path": "Alpha.script", "old_text": "Create Spacecraft Sat;", "new_text": "Create Spacecraft Sat2;" })
}
