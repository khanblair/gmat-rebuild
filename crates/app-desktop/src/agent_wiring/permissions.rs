//! Window controls for permission mode, session allowances and saved rules.

use std::sync::{Arc, Mutex};

use app_core::actions::ActionSession;
use gpui_kit::Context;
use ui::components::PermissionMode;

use super::background_then;
use crate::{agent_chat::core_mode, shell::MainWindow};

impl MainWindow {
    /// Redraws the agent panel from the kept permission rows. It never locks the session.
    pub(crate) fn agent_render(&mut self, cx: &mut Context<Self>) {
        let state = self.agent.to_state();
        let rows = self.agent.permissions.rows.clone();
        let calls = self.agent.approval_calls().to_vec();
        self.agent_panel.update(cx, |panel, cx| {
            panel.set_approval_calls(calls);
            panel.set_conversation_state(state, cx);
            panel.set_allowances(rows.allowances, cx);
            panel.set_rules_problem(rows.problem, cx);
        });
    }

    /// Reads the permission lists on the background executor, then redraws with them. Call it
    /// after an approval, a mode change, a rule change, a revoke, or a session open.
    pub(crate) fn agent_refresh_rows(&mut self, cx: &mut Context<Self>) {
        self.agent.permissions.seq += 1;
        let seq = self.agent.permissions.seq;
        let Some(session) = self.open_mission_session() else {
            self.agent.permissions.rows = Default::default();
            self.agent_render(cx);
            return;
        };
        background_then(
            cx,
            move || crate::agent_permissions::read_permission_rows(&session),
            move |this, rows, cx| this.permission_rows_apply(seq, rows, cx),
        )
        .detach();
    }

    /// Like `agent_refresh_rows`, but the read starts once `done` fires. The approval future
    /// sends on `done` after it has run, so the read sees the new allowance. A dropped sender
    /// (the approval never ran) also starts the read.
    pub(crate) fn agent_refresh_rows_after(
        &mut self,
        done: futures::channel::oneshot::Receiver<()>,
        session: Arc<ActionSession>,
        cx: &mut Context<Self>,
    ) {
        self.agent.permissions.seq += 1;
        let seq = self.agent.permissions.seq;
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let _ = done.await;
            let rows = bg
                .spawn(async move { crate::agent_permissions::read_permission_rows(&session) })
                .await;
            let _ = this.update(cx, |this, cx| this.permission_rows_apply(seq, rows, cx));
        })
        .detach();
    }

    /// Keeps a read of the lists if it is still the newest, then redraws.
    fn permission_rows_apply(
        &mut self,
        seq: u64,
        rows: crate::agent_permissions::PermissionRows,
        cx: &mut Context<Self>,
    ) {
        if !crate::agent_permissions::is_newest_read(self.agent.permissions.seq, seq) {
            return;
        }
        self.agent.permissions.rows = rows;
        self.agent_render(cx);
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
                this.agent_refresh_rows(cx);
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
                this.agent_refresh_rows(cx);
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
        } else {
            self.remember_mode_without_mission(mode, cx);
            self.agent_refresh_rows(cx);
        }
        self.agent_render(cx);
    }

    /// Runs after the mode job. The lists are read again once the mode has been applied.
    fn mode_result(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        if let Err(message) = result {
            self.agent.notice(&message);
            self.agent_render(cx);
        }
        self.agent_refresh_rows(cx);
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
