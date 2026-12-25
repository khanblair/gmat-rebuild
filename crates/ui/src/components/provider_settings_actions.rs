//! Save, Test and Remove key, and the line that says what happened and what is next.

use gpui_kit::{
    Context, IntoElement, ParentElement, Styled, Window,
    component::{
        Disableable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::ProviderSettings;
use crate::{
    components::{
        provider_settings_model::{
            ProviderEntry, ProviderKind, ProviderSettingsEvent, ProviderStatus, SecretKey,
        },
        provider_settings_rows::render_key_status_hint,
    },
    tokens::SPACE_3,
};

/// True for a saved key with no model, where the app has to pick one from the provider's list.
/// OpenRouter needs none: it routes by itself.
fn needs_model(entry: &ProviderEntry) -> bool {
    entry.has_key && entry.model.is_empty() && entry.provider != ProviderKind::OpenRouter
}

impl ProviderSettings {
    fn key_typed(&self, cx: &Context<Self>) -> bool {
        !self.key_input.read(cx).value().trim().is_empty()
    }

    /// True when the screen holds a key, model or base URL that is not saved.
    fn has_typed_changes(&self, entry: &ProviderEntry, cx: &Context<Self>) -> bool {
        self.key_typed(cx)
            || self.model_input.read(cx).value().trim() != entry.model
            || self.base_url_input.read(cx).value().trim()
                != entry.base_url.as_deref().unwrap_or_default()
    }

    fn has_something_to_save(&self, entry: &ProviderEntry, cx: &Context<Self>) -> bool {
        self.has_typed_changes(entry, cx) || needs_model(entry)
    }

    /// Empties the fields' key and returns what a save sends.
    fn take_fields(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<SecretKey>, String, Option<String>) {
        let raw_key = self.key_input.read(cx).value().to_string();
        let model = self.model_input.read(cx).value().trim().to_owned();
        let base_url = self.base_url_input.read(cx).value().trim().to_owned();

        // Always clear the key field before emitting so the secret never lingers in the view.
        self.clear_key_input(window, cx);

        let api_key = (!raw_key.trim().is_empty()).then(|| SecretKey::new(raw_key));
        let base_url = (!base_url.is_empty()).then_some(base_url);
        (api_key, model, base_url)
    }

    pub fn save_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self
            .state
            .selected_entry()
            .is_some_and(|entry| !entry.is_busy() && self.has_something_to_save(entry, cx));
        if !ready {
            return;
        }
        let provider = self.state.selected;
        let (api_key, model, base_url) = self.take_fields(window, cx);
        cx.emit(ProviderSettingsEvent::Save {
            provider,
            api_key,
            model,
            base_url,
        });
        cx.notify();
    }

    /// Tests the saved settings. With unsaved fields it saves them first, as one action.
    pub fn test_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.state.selected_entry() else {
            return;
        };
        if entry.is_busy() || !(entry.has_key || self.key_typed(cx)) {
            return;
        }
        let provider = entry.provider;
        if self.has_something_to_save(entry, cx) {
            let (api_key, model, base_url) = self.take_fields(window, cx);
            cx.emit(ProviderSettingsEvent::SaveAndTest {
                provider,
                api_key,
                model,
                base_url,
            });
        } else {
            cx.emit(ProviderSettingsEvent::Test { provider });
        }
        cx.notify();
    }

    pub fn remove_key_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self
            .state
            .selected_entry()
            .is_some_and(|entry| !entry.is_busy() && entry.has_key);
        if !ready {
            return;
        }
        self.clear_key_input(window, cx);
        cx.emit(ProviderSettingsEvent::RemoveKey {
            provider: self.state.selected,
        });
        cx.notify();
    }

    /// Records whether the last test of the saved settings passed.
    pub fn set_tested(&mut self, provider: ProviderKind, tested: bool, cx: &mut Context<Self>) {
        if tested {
            self.tested.insert(provider);
        } else {
            self.tested.remove(&provider);
        }
        cx.notify();
    }

    /// An error from an earlier attempt goes away when the user edits a field.
    pub(super) fn clear_error(&mut self, cx: &mut Context<Self>) {
        let Some(mut entry) = self.state.selected_entry().cloned() else {
            return;
        };
        if matches!(entry.status, ProviderStatus::Error { .. }) {
            entry.status = ProviderStatus::Empty;
            self.state.replace_entry(entry);
            cx.notify();
        }
    }

    fn next_step(&self, entry: &ProviderEntry, cx: &Context<Self>) -> &'static str {
        match entry.status {
            ProviderStatus::Saving => "Saving...",
            ProviderStatus::Testing => "Testing...",
            _ if !entry.has_key && !self.key_typed(cx) => "Paste your key, then Save.",
            _ if self.has_typed_changes(entry, cx) => {
                "Not saved yet. Press Save, or Save and test."
            }
            _ if needs_model(entry) => "Press Save to pick a model.",
            _ if self.tested.contains(&entry.provider) => "Connection works.",
            _ => "Press Test to check the connection.",
        }
    }

    pub(super) fn render_key_actions(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> [Button; 2] {
        let busy = entry.is_busy();
        let has_key = entry.has_key;
        let label = entry.provider.label();
        let save_btn = Button::new("provider-save")
            .primary()
            .label("Save")
            .accessibility_label(format!("Save {label} settings"))
            .track_focus(&self.save_focus)
            .tab_stop(true)
            .disabled(busy || !self.has_something_to_save(entry, cx))
            .on_click(cx.listener(|this, _, window, cx| this.save_selected(window, cx)));
        let remove_btn = Button::new("provider-remove")
            .ghost()
            .label("Remove key")
            // Danger color only when it can act: a set color would hide the disabled look.
            .when(has_key && !busy, |button| button.text_color(theme.danger))
            .accessibility_label(format!("Remove {label} key"))
            .track_focus(&self.remove_focus)
            .tab_stop(true)
            .disabled(busy || !has_key)
            .on_click(cx.listener(|this, _, window, cx| this.remove_key_selected(window, cx)));
        [save_btn, remove_btn]
    }

    /// Test, and under the buttons the one line on what happened and what is next.
    pub(super) fn render_test_row(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = if self.has_something_to_save(entry, cx) {
            "Save and test"
        } else {
            "Test"
        };
        let test_btn = Button::new("provider-test")
            .outline()
            .label(label)
            .accessibility_label(format!("{label} {}", entry.provider.label()))
            .track_focus(&self.test_focus)
            .tab_stop(true)
            .disabled(entry.is_busy() || !(entry.has_key || self.key_typed(cx)))
            .on_click(cx.listener(|this, _, window, cx| this.test_selected(window, cx)));
        h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(SPACE_3))
            .child(div().flex_shrink_0().child(test_btn))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(render_key_status_hint(self.next_step(entry, cx), theme)),
            )
    }
}
