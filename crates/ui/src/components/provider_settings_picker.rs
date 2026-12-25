//! The model field: a text field with a searchable list of the provider's models under it. The
//! field keeps what is typed, so a model that is not listed can still be used.

use std::collections::HashMap;

use gpui_kit::{Bounds, Context, Pixels, ScrollStrategy, UniformListScrollHandle, Window};

use super::ProviderSettings;
use crate::components::provider_settings_model::{ProviderKind, ProviderSettingsEvent};

/// One model a provider offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: String,
    pub name: Option<String>,
}

/// What is known about a provider's models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelList {
    Loading,
    Loaded(Vec<ModelChoice>),
    /// Why the list could not be read. Never contains a key.
    Failed(String),
}

/// Asks for a provider's model list, read with its saved key and base URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelListRequest {
    pub provider: ProviderKind,
}

#[derive(Default)]
pub(super) struct PickerState {
    lists: HashMap<ProviderKind, ModelList>,
    pub(super) open: bool,
    /// True once the user typed since the list opened. Only then does the text filter it.
    typed: bool,
    /// The field's text when the list opened, restored by Escape.
    before: String,
    pub(super) active: usize,
    pub(super) field: Bounds<Pixels>,
    pub(super) above: bool,
    pub(super) scroll: UniformListScrollHandle,
    /// A provider whose model was just saved, to be put into the empty field.
    pub(super) fill: Option<ProviderKind>,
}

/// One row of the list: a listed model, or the typed text as a model id.
pub(super) enum Row {
    Model(ModelChoice),
    Typed(String),
}

impl Row {
    pub(super) fn id(&self) -> &str {
        match self {
            Self::Model(model) => &model.id,
            Self::Typed(id) => id,
        }
    }
}

impl ProviderSettings {
    pub fn model_picker_open(&self) -> bool {
        self.picker.open
    }

    pub fn model_list(&self, provider: ProviderKind) -> Option<&ModelList> {
        self.picker.lists.get(&provider)
    }

    pub fn set_model_list(
        &mut self,
        provider: ProviderKind,
        list: ModelList,
        cx: &mut Context<Self>,
    ) {
        self.picker.lists.insert(provider, list);
        if provider == self.state.selected {
            self.highlight_current(cx);
        }
        cx.notify();
    }

    /// Drops a list that was read with another key or base URL.
    pub fn forget_models(&mut self, provider: ProviderKind, cx: &mut Context<Self>) {
        self.picker.lists.remove(&provider);
        if provider == self.state.selected {
            self.picker.open = false;
        }
        cx.notify();
    }

    pub(super) fn close_picker(&mut self) {
        self.picker.open = false;
    }

    pub(super) fn open_picker(&mut self, cx: &mut Context<Self>) {
        if self.picker.open {
            return;
        }
        self.picker.open = true;
        self.picker.typed = false;
        self.picker.before = self.model_input.read(cx).value().to_string();
        self.request_models(false, cx);
        self.highlight_current(cx);
        cx.notify();
    }

    /// The user changed the model field: the text now filters the list.
    pub(super) fn model_typed(&mut self, cx: &mut Context<Self>) {
        if !self.picker.open {
            self.open_picker(cx);
            // The field already holds the edit, so Escape goes back to the saved model.
            let saved = self.state.selected_entry().map(|e| e.model.clone());
            self.picker.before = saved.unwrap_or_default();
        }
        self.picker.typed = true;
        self.highlight_current(cx);
        cx.notify();
    }

    /// Asks for the list when there is a saved key and nothing is cached, or `again`.
    pub(super) fn request_models(&mut self, again: bool, cx: &mut Context<Self>) {
        let provider = self.state.selected;
        let has_key = self.state.selected_entry().is_some_and(|e| e.has_key);
        if !has_key || (!again && self.picker.lists.contains_key(&provider)) {
            return;
        }
        self.picker.lists.insert(provider, ModelList::Loading);
        cx.emit(ModelListRequest { provider });
        cx.notify();
    }

    pub(super) fn picker_rows(&self, cx: &Context<Self>) -> Vec<Row> {
        let text = self.model_input.read(cx).value().trim().to_owned();
        let query = if self.picker.typed { &*text } else { "" };
        let lower = query.to_lowercase();
        let mut rows = Vec::new();
        if let Some(ModelList::Loaded(models)) = self.picker.lists.get(&self.state.selected) {
            rows.extend(
                models
                    .iter()
                    .filter(|model| {
                        let name = model.name.as_deref().unwrap_or_default();
                        model.id.to_lowercase().contains(&lower)
                            || name.to_lowercase().contains(&lower)
                    })
                    .cloned()
                    .map(Row::Model),
            );
        }
        if !query.is_empty() && !rows.iter().any(|row| row.id() == query) {
            rows.push(Row::Typed(query.to_owned()));
        }
        rows
    }

    fn highlight_current(&mut self, cx: &Context<Self>) {
        let value = self.model_input.read(cx).value().trim().to_owned();
        let rows = self.picker_rows(cx);
        // A listed model with exactly this id, not the "Use" row, which is last.
        self.picker.active = rows
            .iter()
            .position(|row| matches!(row, Row::Model(model) if model.id == value))
            .unwrap_or(0);
        self.picker
            .scroll
            .scroll_to_item(self.picker.active, ScrollStrategy::Center);
    }

    pub(super) fn move_active(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.picker_rows(cx).len() as isize;
        if count == 0 {
            return;
        }
        let next = (self.picker.active as isize + delta).rem_euclid(count);
        self.picker.active = next as usize;
        self.picker
            .scroll
            .scroll_to_item(self.picker.active, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Return in the open list: take the highlighted row, or retry a failed list.
    pub(super) fn confirm_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.picker_rows(cx).into_iter().nth(self.picker.active);
        match row {
            Some(row) => self.pick(row.id().to_owned(), window, cx),
            None => {
                if matches!(
                    self.model_list(self.state.selected),
                    Some(ModelList::Failed(_))
                ) {
                    self.request_models(true, cx);
                }
            }
        }
    }

    /// Escape: close the list and put the field back.
    pub(super) fn dismiss_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picker.open = false;
        let before = self.picker.before.clone();
        self.model_input
            .update(cx, |input, cx| input.set_value(before, window, cx));
        cx.notify();
    }

    /// Uses `id` and saves it, unless a typed key or base URL is waiting to be saved: then the
    /// user saves them together.
    pub(super) fn pick(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.picker.open = false;
        self.model_input
            .update(cx, |input, cx| input.set_value(id.clone(), window, cx));
        self.clear_error(cx);
        cx.notify();
        let Some(entry) = self.state.selected_entry() else {
            return;
        };
        let typed_url = self.base_url_input.read(cx).value().trim().to_owned();
        let unsaved = !self.key_input.read(cx).value().is_empty()
            || typed_url != entry.base_url.as_deref().unwrap_or_default();
        if unsaved || entry.is_busy() || entry.model == id {
            return;
        }
        cx.emit(ProviderSettingsEvent::Save {
            provider: entry.provider,
            api_key: None,
            model: id,
            base_url: entry.base_url.clone(),
        });
    }

    /// Puts a model the app chose into the field, when the field is still empty.
    pub(super) fn fill_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.fill.take() != Some(self.state.selected)
            || !self.model_input.read(cx).value().is_empty()
        {
            return;
        }
        let Some(model) = self.state.selected_entry().map(|e| e.model.clone()) else {
            return;
        };
        self.model_input
            .update(cx, |input, cx| input.set_value(model, window, cx));
    }
}
