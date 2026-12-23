//! Model button data for `AgentPanel`: the providers that have a key, the selected provider,
//! its model name, and the callback the model menu uses for a pick.

use std::rc::Rc;

use gpui_kit::{App, AppContext as _, Context, Entity, Window};

use super::{AgentPanel, tokens::token_total_text};
use crate::components::{
    ProviderKind,
    model_menu::{ModelMenu, ModelMenuProps, ProviderCallback},
};

/// What the model button shows and offers. The app sets it through `set_model_choice`.
#[derive(Default)]
pub(super) struct ModelChoice {
    providers: Vec<ProviderKind>,
    selected: Option<ProviderKind>,
    model: Option<String>,
    on_select: Option<ProviderCallback>,
}

impl ModelChoice {
    /// The providers that have a key. An empty list means the panel shows "Connect a provider".
    pub(super) fn providers(&self) -> &[ProviderKind] {
        &self.providers
    }
}

/// The model menu entity. It has no providers until the app sets them.
pub(super) fn new_model_menu(cx: &mut Context<AgentPanel>) -> Entity<ModelMenu> {
    cx.new(|cx| {
        ModelMenu::new(
            ModelMenuProps {
                providers: Vec::new(),
                selected: None,
                model: None,
                token_line: None,
                on_select: None,
                on_provider_settings: None,
            },
            cx,
        )
    })
}

impl AgentPanel {
    /// Sets the providers that have a key, the selected provider and its model name. The model
    /// menu lists only the given providers.
    pub fn set_model_choice(
        &mut self,
        providers: Vec<ProviderKind>,
        selected: Option<ProviderKind>,
        model: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.model_choice.providers = providers;
        self.model_choice.selected = selected;
        self.model_choice.model = model;
        self.sync_model_menu(cx);
    }

    /// Runs `handler` when the user picks a provider in the model menu.
    pub fn set_on_model_select(
        &mut self,
        handler: impl Fn(ProviderKind, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let callback: ProviderCallback = Rc::new(handler);
        self.model_choice.on_select = Some(callback);
        self.sync_model_menu(cx);
    }

    /// Pushes the panel's model data into the model menu. Its "Provider settings" row uses the
    /// panel's settings callback.
    pub(super) fn sync_model_menu(&self, cx: &mut Context<Self>) {
        let choice = &self.model_choice;
        let props = ModelMenuProps {
            providers: choice.providers.clone(),
            selected: choice.selected,
            model: choice.model.clone(),
            token_line: token_total_text(self.reported_tokens),
            on_select: choice.on_select.clone(),
            on_provider_settings: self.on_open_settings.clone(),
        };
        self.model_menu
            .update(cx, |menu, cx| menu.set_props(props, cx));
    }
}
