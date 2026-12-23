//! Window controls for permission mode, session allowances and saved rules.

use std::sync::{Arc, Mutex};

use app_core::actions::ActionSession;
use gpui_kit::Context;
use ui::components::PermissionMode;

use super::background_then;
use crate::{agent_chat::core_mode, shell::MainWindow};

impl MainWindow {
    pub(crate) fn agent_render(&mut self, cx: &mut Context<Self>) {
        let state = self.agent.to_state();
        let session = self.open_mission_session();
        let rows = session
            .as_ref()
            .and_then(|session| crate::agent_permissions::allowance_rows(session).ok())
            .unwrap_or_default();
        let problem = session
            .as_ref()
            .and_then(|session| crate::agent_permissions::rules_problem(session).ok())
            .flatten();
        let rules = session
            .as_ref()
            .and_then(|session| crate::agent_permissions::rule_rows(session).ok())
            .unwrap_or_default();
        self.agent_panel.update(cx, |panel, cx| {
            panel.set_conversation_state(state, cx);
            panel.set_allowances(rows, cx);
            panel.set_rules_problem(problem, cx);
            panel.set_rule_rows(rules, cx);
        });
    }

    pub(super) fn agent_remove_allowance(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(session) = self.open_mission_session() else {
            return;
        };
        let key = key.to_owned();
        background_then(
            cx,
            move || crate::agent_permissions::remove_allowance(&session, &key),
            |this, result, cx| {
                if let Err(err) = result {
                    this.agent
                        .notice(&format!("The allowance could not be removed: {err}"));
                }
                this.agent_render(cx);
            },
        )
        .detach();
    }

    pub(super) fn agent_change_rule(
        &mut self,
        action: &str,
        rule: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.open_mission_session() else {
            return;
        };
        let action = action.to_owned();
        let rule = rule.map(str::to_owned);
        background_then(
            cx,
            move || crate::agent_permissions::change_rule(&session, &action, rule.as_deref()),
            |this, result, cx| {
                if let Err(err) = result {
                    this.agent
                        .notice(&format!("The rule could not be saved: {err}"));
                }
                this.agent_render(cx);
            },
        )
        .detach();
    }

    /// Changes the mode and withdraws pending approvals.
    pub(super) fn agent_set_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        self.agent.set_mode(mode);
        if let Ok(mut desired) = self.desired_agent_mode.lock() {
            *desired = mode;
        }
        if let Some(live) = self.agent_live.as_ref() {
            live.desk.cancel_all();
        }
        self.mcp_drop_asks();
        self.agent.withdraw_pending();
        if let Some(session) = self.open_mission_session() {
            let desired = Arc::clone(&self.desired_agent_mode);
            background_then(
                cx,
                move || apply_desired_mode(session, desired),
                Self::mode_result,
            )
            .detach();
        }
        self.agent_render(cx);
    }

    fn mode_result(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        if let Err(message) = result {
            self.agent.notice(&message);
            self.agent_render(cx);
        }
    }
}

pub(crate) fn apply_desired_mode(
    session: Arc<ActionSession>,
    desired: Arc<Mutex<PermissionMode>>,
) -> Result<(), String> {
    let chosen = desired
        .lock()
        .map_err(|_| "The permission mode lock failed".to_string())?;
    let core = core_mode(*chosen);
    if session.mode().map_err(|err| err.to_string())? != core {
        session.set_mode(core).map_err(|err| err.to_string())?;
    }
    Ok(())
}
