//! Builds the agent panel for the main window and wires its close and settings buttons.

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};
use ui::{WindowTier, components::AgentPanel};

use crate::shell::MainWindow;

impl MainWindow {
    /// Forwards the agent panel events to the window and to whoever listens to the window.
    pub(crate) fn subscribe_agent_panel(
        agent_panel: &Entity<AgentPanel>,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe(agent_panel, |this, _, event, cx| {
            this.on_agent_panel_event(event, cx);
            cx.emit(event.clone());
        })
    }

    pub(crate) fn build_agent_panel(
        tier: WindowTier,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<AgentPanel> {
        Self::schedule_thinking_load(cx);
        let agent_panel = cx.new(|cx| AgentPanel::new(window, cx));
        let shell_weak = cx.entity().downgrade();
        let settings_weak = cx.entity().downgrade();
        let help_weak = cx.entity().downgrade();
        agent_panel.update(cx, |panel, cx| {
            panel.set_overlay(tier == WindowTier::Compact, cx);
            panel.set_on_close(
                move |window, cx| {
                    let _ = shell_weak.update(cx, MainWindow::dismiss_or_toggle_agent_with(window));
                },
                cx,
            );
            panel.set_on_open_settings(
                move |window, cx| {
                    let _ = settings_weak
                        .update(cx, |this, cx| this.open_provider_settings(window, cx));
                },
                cx,
            );
            panel.set_on_help(
                move |window, cx| {
                    let _ = help_weak.update(cx, |this, cx| this.open_help_index(window, cx));
                },
                cx,
            );
        });
        agent_panel
    }
}
