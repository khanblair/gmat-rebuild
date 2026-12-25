//! Builds the agent panel for the main window, wires its close, settings and saved rules
//! callbacks, and feeds its model menu from the Settings state.

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};
use ui::{
    WindowTier,
    components::{AgentPanel, ModelOffer, ProviderKind, ProviderSettings},
};

use crate::{panels::settings_overlay::SettingsSection, shell::MainWindow};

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
        // The trees it watches are built after this, so wait until the window exists.
        cx.defer_in(window, |this, _, cx| this.agent_watch_mission(cx));
        let agent_panel = cx.new(|cx| AgentPanel::new(window, cx));
        let shell_weak = cx.entity().downgrade();
        let settings_weak = cx.entity().downgrade();
        let rules_weak = cx.entity().downgrade();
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
            panel.set_on_saved_rules(
                move |window, cx| {
                    let _ = rules_weak.update(cx, |this, cx| this.open_saved_rules(window, cx));
                },
                cx,
            );
        });
        agent_panel
    }

    /// "Saved rules..." in the mode menu: the Permissions page of Settings.
    fn open_saved_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_dialog(SettingsSection::Permissions, window, cx);
    }

    /// Feeds the model menu from the Settings state. A pick is saved as the provider the agent
    /// uses. The returned subscription keeps the feed alive.
    pub(crate) fn subscribe_model_choice(
        agent_panel: &Entity<AgentPanel>,
        provider_settings: &Entity<ProviderSettings>,
        cx: &mut Context<Self>,
    ) -> Subscription {
        let shell = cx.weak_entity();
        agent_panel.update(cx, |panel, cx| {
            panel.set_on_model_select(
                move |provider: ProviderKind, _: &mut Window, cx: &mut App| {
                    let _ = shell.update(cx, |this, cx| this.agent_choose_provider(provider, cx));
                },
                cx,
            );
        });
        push_model_choice(agent_panel, provider_settings, cx);
        let panel = agent_panel.clone();
        cx.observe(provider_settings, move |this, settings, cx| {
            this.panel_state.model_name = push_model_choice(&panel, &settings, cx);
            cx.notify();
        })
    }

    /// Saves the picked provider off the interface thread, then shows it.
    fn agent_choose_provider(&mut self, provider: ProviderKind, cx: &mut Context<Self>) {
        let saved = self.provider_wiring.read(cx).choose(provider, cx);
        cx.spawn(async move |this, cx| {
            let Ok(result) = saved.await else { return };
            let _ = this.update(cx, |this, cx| this.agent_show_choice(provider, result, cx));
        })
        .detach();
    }

    /// A failure is shown as a notice in the conversation, and the menu keeps the old provider.
    fn agent_show_choice(
        &mut self,
        provider: ProviderKind,
        result: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.provider_settings
                    .update(cx, |view, cx| view.set_in_use(provider, cx));
                self.agent_load_thinking_effort(cx);
            }
            Err(message) => {
                self.agent.notice(&message);
                self.agent_render(cx);
            }
        }
    }
}

/// Sends every provider, with its saved model and whether it has a key, the provider in use and
/// its model to the model menu. A provider without a key is not the current one. Returns that
/// model.
fn push_model_choice<V: 'static>(
    agent_panel: &Entity<AgentPanel>,
    provider_settings: &Entity<ProviderSettings>,
    cx: &mut Context<V>,
) -> Option<String> {
    let state = provider_settings.read(cx).state().clone();
    let offers: Vec<ModelOffer> = ProviderKind::ALL
        .iter()
        .map(|provider| {
            let entry = state.entry(*provider);
            ModelOffer {
                provider: *provider,
                model: entry.map(|entry| entry.model.clone()).unwrap_or_default(),
                has_key: entry.is_some_and(|entry| entry.has_key),
            }
        })
        .collect();
    let selected = state
        .in_use
        .and_then(|provider| state.entry(provider))
        .filter(|entry| entry.has_key);
    let selected_kind = selected.map(|entry| entry.provider);
    let model = selected.map(|entry| entry.model.clone());
    let shown = model.clone();
    agent_panel.update(cx, |panel, cx| {
        panel.set_model_choice(offers, selected_kind, model, cx);
    });
    shown
}
