//! Replaces one provider's saved values and status on the settings view.
//!
//! Lives in its own file to keep `provider_settings.rs` under the file limit. It is a child
//! module of `provider_settings`, so it can reach the private state field.

use gpui_kit::{Context, Window};

use super::ProviderSettings;
use crate::components::provider_settings_model::{
    ProviderEntry, ProviderKind, ProviderSettingsState,
};

impl ProviderSettings {
    /// Updates one provider's entry. The input fields keep what the user has typed.
    pub fn set_entry(&mut self, entry: ProviderEntry, cx: &mut Context<Self>) {
        let old = self.state.entry(entry.provider);
        if !entry.model.is_empty() && old.is_some_and(|old| old.model != entry.model) {
            self.picker.fill = Some(entry.provider);
        }
        self.state.replace_entry(entry);
        cx.notify();
    }

    /// Applies a freshly loaded state when the screen opens.
    ///
    /// If the model or base URL field differs from the saved value shown for the selected
    /// provider, the user has typed there. Then the fields and the selection stay as they
    /// are, and only the saved values change. The key field is never cleared here.
    pub fn apply_loaded(
        &mut self,
        mut loaded: ProviderSettingsState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A model the app chose while the screen was closed is not something the user typed.
        self.fill_model(window, cx);
        let typed = self.state.selected_entry().is_some_and(|entry| {
            &*self.model_input.read(cx).value() != entry.model.as_str()
                || &*self.base_url_input.read(cx).value()
                    != entry.base_url.as_deref().unwrap_or_default()
        });
        if typed {
            loaded.selected = self.state.selected;
        }
        self.state = loaded.normalized();
        if !typed {
            self.sync_selected_fields(window, cx);
        }
        cx.notify();
    }

    /// Records the provider the agent uses, after it was saved.
    pub fn set_in_use(&mut self, provider: ProviderKind, cx: &mut Context<Self>) {
        self.state.in_use = Some(provider);
        cx.notify();
    }
}
