//! Opening and closing the provider settings overlay on the main window.
//!
//! Kept apart from `shell.rs`, which is at the file limit.

use gpui_kit::{Context, Entity, Subscription, Window};
use ui::components::{ProviderSettings, ProviderSettingsEvent};

use crate::shell::MainWindow;

impl MainWindow {
    /// Routes the overlay's close event to `close_provider_settings`.
    pub(crate) fn subscribe_provider_close(
        provider_settings: &Entity<ProviderSettings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(provider_settings, window, |this, _, event, window, cx| {
            if matches!(event, ProviderSettingsEvent::Close) {
                this.close_provider_settings(window, cx);
            }
        })
    }

    pub fn open_provider_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.provider_settings_open = true;
        self.provider_settings.update(cx, |settings, cx| {
            settings.focus_initial(window, cx);
        });
        self.provider_wiring
            .update(cx, |wiring, cx| wiring.reload(window, cx));
        cx.notify();
    }

    pub fn close_provider_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.provider_settings_open {
            return;
        }
        self.provider_settings_open = false;
        self.provider_settings.update(cx, |settings, cx| {
            settings.clear_key_input(window, cx);
        });
        let settings_focus = self.agent_panel.read(cx).settings_focus().clone();
        settings_focus.focus(window, cx);
        cx.notify();
    }
}
