//! Permission controls displayed below the conversation.

use std::rc::Rc;

use gpui_kit::{
    Context, IntoElement, ParentElement, Styled,
    component::{Sizable as _, Theme, button::Button, scroll::ScrollableElement as _, v_flex},
    div, px,
};

use crate::components::{
    agent_model::AgentPanelEvent,
    permission_rule_list::{PermissionRuleRow, render_permission_rules},
    session_allowance_model::SessionAllowanceRow,
};

use super::AgentPanel;

impl AgentPanel {
    pub fn set_allowances(&mut self, rows: Vec<SessionAllowanceRow>, cx: &mut Context<Self>) {
        self.allowances = rows;
        cx.notify();
    }

    pub fn set_rules_problem(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        self.rules_problem = problem;
        cx.notify();
    }

    pub fn set_rule_rows(&mut self, rows: Vec<PermissionRuleRow>, cx: &mut Context<Self>) {
        self.rule_rows = rows;
        cx.notify();
    }

    pub(super) fn render_rules(
        &mut self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let trigger = Button::new("permission-rules-toggle")
            .xsmall()
            .outline()
            .label("Saved rules")
            .accessibility_label("Show or hide saved permission rules")
            .tab_stop(true)
            .on_click(cx.listener(|this, _, _, cx| {
                this.rules_open = !this.rules_open;
                cx.notify();
            }));
        let weak = cx.entity().downgrade();
        let callback: crate::components::ChangeRule = Rc::new(move |action, rule, _, cx| {
            let _ = weak.update(cx, |_, cx| {
                cx.emit(AgentPanelEvent::RuleChanged { action, rule })
            });
        });
        let details = self.rules_open.then(|| {
            div()
                .max_h(px(240.))
                .overflow_y_scrollbar()
                .child(render_permission_rules(&self.rule_rows, callback, theme))
        });
        v_flex()
            .w_full()
            .child(trigger)
            .children(details)
            .into_any_element()
    }
}
