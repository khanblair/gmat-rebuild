//! Keyboard-operable AI provider settings view with masked key entry.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _,
    Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Theme, h_flex,
        input::{InputContentType, InputEvent, InputState},
        scroll::ScrollableElement as _,
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        provider_settings_model::{
            ProviderEntry, ProviderKind, ProviderSettingsEvent, ProviderSettingsState,
            base_url_warning,
        },
        provider_settings_rows::{
            ProviderRowCallbacks, render_base_url_warning, render_error_banner, render_field_group,
            render_muted_hint, render_privacy_notice, render_provider_list_shell,
            render_provider_row, render_text_input,
        },
    },
    tokens::{RADIUS_CARD, SPACE_3, SPACE_4},
};

#[path = "provider_settings_actions.rs"]
mod actions;
#[path = "provider_settings_entry.rs"]
mod entry;
#[path = "provider_settings_picker.rs"]
mod picker;
#[path = "provider_settings_picker_view.rs"]
mod picker_view;

pub use picker::{ModelChoice, ModelList, ModelListRequest};

/// Settings dialog body for choosing an AI provider, model, optional base URL, and key: one
/// card per provider.
///
/// Never stores saved key values: only tracks whether a key exists and clears the masked
/// input immediately on save, provider switch, or close.
pub struct ProviderSettings {
    state: ProviderSettingsState,
    key_input: Entity<InputState>,
    model_input: Entity<InputState>,
    base_url_input: Entity<InputState>,
    dialog_focus: FocusHandle,
    close_focus: FocusHandle,
    provider_focus: Vec<FocusHandle>,
    save_focus: FocusHandle,
    test_focus: FocusHandle,
    remove_focus: FocusHandle,
    picker: picker::PickerState,
    /// Providers whose saved settings passed a test.
    tested: HashSet<ProviderKind>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ProviderSettingsEvent> for ProviderSettings {}
impl EventEmitter<ModelListRequest> for ProviderSettings {}

impl ProviderSettings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = ProviderSettingsState::default();
        let key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Enter API key")
        });
        let model_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Choose or type a model"));
        let base_url_input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Optional: https://example.com/v1"));

        let subs = vec![
            cx.subscribe(&key_input, Self::on_input_change),
            cx.subscribe(&model_input, Self::on_model_input),
            cx.subscribe(&base_url_input, Self::on_input_change),
        ];
        let provider_focus = (0..ProviderKind::ALL.len())
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();

        Self {
            state,
            key_input,
            model_input,
            base_url_input,
            dialog_focus: cx.focus_handle(),
            close_focus: cx.focus_handle().tab_stop(true),
            provider_focus,
            save_focus: cx.focus_handle().tab_stop(true),
            test_focus: cx.focus_handle().tab_stop(true),
            remove_focus: cx.focus_handle().tab_stop(true),
            picker: picker::PickerState::default(),
            tested: HashSet::new(),
            _subs: subs,
        }
    }

    fn on_input_change(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.clear_error(cx);
            cx.notify();
        }
    }

    fn on_model_input(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.clear_error(cx);
                self.model_typed(cx);
            }
            InputEvent::Blur => {
                self.close_picker();
                cx.notify();
            }
            _ => {}
        }
    }

    pub fn state(&self) -> &ProviderSettingsState {
        &self.state
    }
    pub fn selected(&self) -> ProviderKind {
        self.state.selected
    }
    pub fn key_input(&self) -> &Entity<InputState> {
        &self.key_input
    }
    pub fn model_input(&self) -> &Entity<InputState> {
        &self.model_input
    }
    pub fn base_url_input(&self) -> &Entity<InputState> {
        &self.base_url_input
    }
    /// Focus handle of the close button, which the dialog that holds this view draws.
    pub fn close_focus(&self) -> &FocusHandle {
        &self.close_focus
    }
    pub fn save_focus(&self) -> &FocusHandle {
        &self.save_focus
    }
    pub fn test_focus(&self) -> &FocusHandle {
        &self.test_focus
    }
    pub fn remove_focus(&self) -> &FocusHandle {
        &self.remove_focus
    }
    pub fn focus_initial(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.provider_focus[self.state.selected.index()].focus(window, cx);
    }

    /// Replaces the displayed provider state and syncs form fields for the selected provider.
    pub fn set_state(
        &mut self,
        state: ProviderSettingsState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state = state.normalized();
        self.clear_key_input(window, cx);
        self.sync_selected_fields(window, cx);
        cx.notify();
    }

    pub fn select_provider(
        &mut self,
        provider: ProviderKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.selected == provider {
            return;
        }
        self.state.selected = provider;
        self.clear_key_input(window, cx);
        self.sync_selected_fields(window, cx);
        cx.notify();
    }

    /// Clears the masked key input so entered text never lingers after save, switch, or close.
    /// Each of these also leaves the model list, so it closes too.
    pub fn clear_key_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_picker();
        self.key_input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn sync_selected_fields(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.state.selected_entry() else {
            return;
        };
        let model = entry.model.clone();
        let base_url = entry.base_url.clone().unwrap_or_default();
        self.model_input
            .update(cx, |input, cx| input.set_value(model, window, cx));
        self.base_url_input
            .update(cx, |input, cx| input.set_value(base_url, window, cx));
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_key_input(window, cx);
        cx.emit(ProviderSettingsEvent::Close);
        cx.notify();
    }

    fn move_provider_focus(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let len = ProviderKind::ALL.len() as isize;
        let current = self.state.selected.index() as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        let provider = ProviderKind::ALL[next];
        self.select_provider(provider, window, cx);
        self.provider_focus[next].focus(window, cx);
    }

    fn on_dialog_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key.as_str() == "escape" {
            self.close(window, cx);
            cx.stop_propagation();
        }
    }

    fn on_provider_row_key_down(
        &mut self,
        provider: ProviderKind,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "down" => self.move_provider_focus(1, window, cx),
            "up" => self.move_provider_focus(-1, window, cx),
            "enter" | "space" => self.select_provider(provider, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// One card per provider. The selected one also holds its form.
    fn render_cards(&self, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.state
            .entries
            .iter()
            .map(|entry| self.render_card(entry, theme, cx).into_any_element())
            .collect()
    }

    fn render_card(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = entry.provider == self.state.selected;
        let card = v_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .px(px(SPACE_4))
            .py(px(SPACE_3))
            .gap(px(SPACE_3))
            .border_1()
            .border_color(theme.border)
            .rounded(px(RADIUS_CARD))
            .child(self.render_single_provider_row(entry, selected, theme, cx));
        if !selected {
            return card;
        }
        let error = entry
            .formatted_error()
            .map(|text| render_error_banner(&text, theme).into_any_element());
        card.child(self.render_key_row(entry, theme, cx))
            .child(self.render_form_fields(entry, theme, cx))
            .child(self.render_test_row(entry, theme, cx))
            .children(error)
    }

    fn render_single_provider_row(
        &self,
        entry: &ProviderEntry,
        selected: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let provider = entry.provider;
        let focus_handle = &self.provider_focus[provider.index()];
        let select_weak = cx.entity().downgrade();
        let key_weak = cx.entity().downgrade();
        let callbacks = ProviderRowCallbacks {
            on_select: std::rc::Rc::new(move |window, cx| {
                let _ =
                    select_weak.update(cx, |this, cx| this.select_provider(provider, window, cx));
            }),
            on_key: std::rc::Rc::new(move |event, window, cx| {
                let _ = key_weak.update(cx, |this, cx| {
                    this.on_provider_row_key_down(provider, event, window, cx);
                });
            }),
        };
        render_provider_row(entry, selected, focus_handle, theme, callbacks)
    }

    /// The masked key input with Save and Remove key.
    fn render_key_row(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = entry.provider.label();
        let key_field = render_text_input(
            &self.key_input,
            "provider-key-input",
            format!("{name} API key"),
            Some(InputContentType::Password),
        );
        h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(SPACE_3))
            .child(div().flex_1().min_w_0().child(key_field))
            .children(self.render_key_actions(entry, theme, cx))
    }

    /// The model and the base URL, with what is known about the models under them.
    fn render_form_fields(
        &self,
        entry: &ProviderEntry,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = entry.provider.label();
        let model_field = self.render_model_field(entry, theme, cx);
        let url_field = render_text_input(
            &self.base_url_input,
            "provider-base-url-input",
            format!("{name} base URL"),
            None,
        );
        let model_hint = render_muted_hint("Empty: the app picks one.", theme);
        let url_hint = render_muted_hint(entry.provider.base_url_placeholder(), theme);
        let url_warning = base_url_warning(&self.base_url_input.read(cx).value())
            .map(|text| render_base_url_warning(&text, theme).into_any_element());
        let models_line = self.render_models_line(entry, theme, cx);

        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_3))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_start()
                    .gap(px(SPACE_3))
                    .child(div().flex_1().min_w_0().child(render_field_group(
                        "Model (optional)",
                        model_field,
                        model_hint,
                        theme,
                    )))
                    .child(div().flex_1().min_w_0().child(render_field_group(
                        "Base URL (optional)",
                        url_field,
                        url_hint,
                        theme,
                    ))),
            )
            .children(models_line)
            .children(url_warning)
    }
}

impl Render for ProviderSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fill_model(window, cx);
        let theme = cx.theme().clone();
        let cards = self.render_cards(&theme, cx);

        v_flex()
            .id("provider-settings")
            .test_support()
            .role(Role::Group)
            .aria_label("Provider settings")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&self.dialog_focus)
            .on_key_down(cx.listener(Self::on_dialog_key_down))
            .child(
                v_flex()
                    .id("provider-detail-scroll")
                    .size_full()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .gap(px(SPACE_3))
                            .child(render_privacy_notice(&theme))
                            .child(render_provider_list_shell(cards)),
                    ),
            )
    }
}
