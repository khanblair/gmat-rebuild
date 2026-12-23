//! Permission state of the agent panel: the broken rules file warning and this session's
//! allowances. The saved rules list itself lives on the Settings Permissions page.

use gpui_kit::Context;

use super::AgentPanel;
use crate::components::session_allowance_model::SessionAllowanceRow;

impl AgentPanel {
    pub fn set_allowances(&mut self, rows: Vec<SessionAllowanceRow>, cx: &mut Context<Self>) {
        self.allowances = rows;
        cx.notify();
    }

    pub fn set_rules_problem(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        self.rules_problem = problem;
        cx.notify();
    }
}
