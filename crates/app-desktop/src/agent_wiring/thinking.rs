//! Thinking effort for the agent. The menu choice is saved with the selected provider and
//! applies from the next turn, because each send builds its provider from the saved settings.

use gpui_kit::Context;
use ui::components::ThinkingEffort;

use crate::{
    agent_chat::{core_thinking, panel_thinking},
    agent_wiring::background_then,
    provider_settings_store::{ProviderStorage, load_thinking_effort, save_thinking_effort},
    shell::MainWindow,
};

/// Shown when the menu is used before provider storage exists.
const NO_STORAGE: &str = "Provider settings storage is not set up. Open Settings to set it up.";

impl MainWindow {
    /// Loads the saved effort once the window exists, so the menu shows it when the window
    /// opens and not only after the first send.
    pub(crate) fn schedule_thinking_load(cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = shell.update(cx, |this, cx| this.agent_load_thinking_effort(cx));
        });
    }

    /// Saves the chosen thinking effort. The file write runs off the interface thread; a
    /// failure is shown as a notice in the conversation.
    pub(crate) fn agent_set_thinking_effort(
        &mut self,
        effort: ThinkingEffort,
        cx: &mut Context<Self>,
    ) {
        let Some(storage) = cx.try_global::<ProviderStorage>().cloned() else {
            self.agent.notice(NO_STORAGE);
            self.agent_render(cx);
            return;
        };
        let saved = core_thinking(effort);
        background_then(
            cx,
            move || save_thinking_effort(&storage, saved),
            |this, result, cx| {
                if let Err(message) = result {
                    this.agent.notice(&message);
                    this.agent_render(cx);
                }
            },
        )
        .detach();
    }

    /// Shows the effort saved for the selected provider in the menu. The file read runs off
    /// the interface thread.
    pub(crate) fn agent_load_thinking_effort(&mut self, cx: &mut Context<Self>) {
        let Some(storage) = cx.try_global::<ProviderStorage>().cloned() else {
            return;
        };
        background_then(
            cx,
            move || load_thinking_effort(&storage),
            |this, (saved, note), cx| {
                let effort = panel_thinking(saved);
                this.agent_panel
                    .update(cx, |panel, cx| panel.set_thinking_effort(effort, note, cx));
            },
        )
        .detach();
    }
}
