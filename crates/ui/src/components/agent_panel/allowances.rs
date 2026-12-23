//! The list of actions allowed for this session, each with a way to remove it.

use std::rc::Rc;

use gpui_kit::{AnyElement, Context, IntoElement, component::Theme};

use super::{AgentPanel, AgentPanelEvent};
use crate::components::{RemoveAllowance, render_session_allowance_list};

impl AgentPanel {
    /// The session allow list, or `None` when nothing is allowed for the session.
    pub(super) fn render_allowances(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let weak = cx.entity().downgrade();
        let remove: RemoveAllowance = Rc::new(move |key, _, cx| {
            let _ = weak.update(cx, |_, cx| {
                cx.emit(AgentPanelEvent::RemoveSessionAllowance { key })
            });
        });
        (!self.allowances.is_empty()).then(|| {
            render_session_allowance_list(&self.allowances, remove, theme).into_any_element()
        })
    }
}
