//! The ways a chat ends or starts over: stop, a mission switch, app quit, "New chat" and
//! "Retry".

use gpui_kit::Context;

use super::background_then;
use crate::{agent_jobs::stop_session_work, agent_spawn::stop_wait, shell::MainWindow};

/// Shown when "New chat" comes while a card still waits for an answer.
const ANSWER_FIRST: &str = "Answer the request first, then start a new chat.";

impl MainWindow {
    /// Sends the text of the turn that failed again.
    pub(super) fn agent_retry(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.agent.take_retry_text() {
            self.agent_send(text, cx);
        }
    }

    /// Clears the conversation. It waits while a turn runs or a card is open, so no request is
    /// ever left without its card. The new chat starts with the defaults of new chats and
    /// without the agent's "Allow edits for this session".
    pub(super) fn agent_new_chat(&mut self, cx: &mut Context<Self>) {
        if self.agent.is_busy() || self.agent_live.is_some() {
            return;
        }
        if self.mcp.card.is_some() || self.agent.pending_id().is_some() {
            self.agent.notice(ANSWER_FIRST);
            self.agent_render(cx);
            return;
        }
        self.agent.clear();
        self.apply_new_chat_defaults(cx);
        self.agent_remove_allowance("agent", cx);
        self.agent_render(cx);
        self.agent_show_tokens(cx);
    }

    /// Ends the live session: stops it, rejects its pending requests and stops the runs it
    /// started. Work runs off the interface thread.
    pub(crate) fn agent_stop(&mut self, cx: &mut Context<Self>) {
        self.agent_generation += 1;
        self.agent_start_task = None;
        self.agent_card_task = None;
        self.mcp.deferred.clear();
        // An MCP card on screen belongs to the socket, not to this session.
        self.agent.stop(self.mcp.card.is_some());
        if let Some(live) = self.agent_live.take() {
            live.stop.stop();
            live.desk.cancel_all();
            live.questions.cancel_all();
            live.views.desk.cancel_all();
            let session = live.session;
            let tools = live.tools;
            let running = live.running;
            let wait = stop_wait(cx);
            // Detached: the stop work must finish even if the window moves on. Problems are
            // shown in the panel, so a run that may still be going is never silent.
            background_then(
                cx,
                move || stop_session_work(&session, &tools, &running, wait),
                |this, problems: Vec<String>, cx| this.report_stop_problems(&problems, cx),
            )
            .detach();
        }
        self.mcp_advance(cx);
        self.agent_render(cx);
    }

    /// Shows the problems a stop found, so a run that may still be going is never silent.
    fn report_stop_problems(&mut self, problems: &[String], cx: &mut Context<Self>) {
        if problems.is_empty() {
            return;
        }
        for problem in problems {
            self.agent.notice(problem);
        }
        self.agent_render(cx);
    }

    /// Called when a different mission is opened: stops the session and clears the chat.
    pub(crate) fn agent_switch_mission(&mut self, cx: &mut Context<Self>) {
        self.mcp_stop(cx);
        self.agent_stop(cx);
        self.agent.clear();
        self.agent_render(cx);
        self.agent_show_tokens(cx);
    }

    /// Called on app quit, so nothing keeps running unseen.
    pub(crate) fn agent_on_quit(&mut self, cx: &mut Context<Self>) {
        self.mcp_stop(cx);
        self.agent_stop(cx);
    }
}
