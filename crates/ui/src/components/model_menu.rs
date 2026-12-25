//! Model button for the agent chat box. It shows the selected provider's model, or "Choose
//! model". Its menu lists every provider with its saved model, marks the ones with no key, and
//! ends with "Provider settings". A provider with no key is never picked: it opens Provider
//! settings instead. Keys work as they do in `ModeMenu`.

use std::rc::Rc;

use gpui_kit::{
    Anchor, App, Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    Window,
    base::actions::Cancel,
    component::{
        ActiveTheme as _, Selectable as _, Theme, button::Button, popover::Popover, v_flex,
    },
    div, px,
};

use crate::{
    components::{
        ProviderKind,
        agent_panel_rows::CloseCallback,
        menu_parts::{check_mark, chip, menu_box, menu_row},
    },
    tokens::{SPACE_1, SPACE_2, SPACE_3, TYPE_BODY_SIZE, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

const MENU_WIDTH_PX: f32 = 270.0;

/// Trigger text when no model is chosen.
pub(crate) const CHOOSE_MODEL_LABEL: &str = "Choose model";

/// Called with the provider the user picked.
pub(crate) type ProviderCallback = Rc<dyn Fn(ProviderKind, &mut Window, &mut App)>;

/// One provider as the model menu lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOffer {
    pub provider: ProviderKind,
    /// The model saved for the provider. Empty when none is saved.
    pub model: String,
    pub has_key: bool,
}

/// One row of the model menu: a provider, or the "Provider settings" row at the foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelRow {
    Provider(ProviderKind),
    Settings,
}

/// The rows for the given providers, in the order given, then "Provider settings".
pub(crate) fn menu_rows(providers: &[ProviderKind]) -> Vec<ModelRow> {
    let mut rows: Vec<ModelRow> = providers.iter().copied().map(ModelRow::Provider).collect();
    rows.push(ModelRow::Settings);
    rows
}

/// The model's name when a provider and a model are both set. Otherwise "Choose model".
pub(crate) fn trigger_label(selected: Option<ProviderKind>, model: Option<&str>) -> String {
    let model = model.map(str::trim).filter(|m| !m.is_empty());
    match (selected, model) {
        (Some(_), Some(model)) => model.to_owned(),
        _ => CHOOSE_MODEL_LABEL.to_owned(),
    }
}

/// Inputs for [`ModelMenu`]. Every callback is optional: `None` does nothing.
pub(crate) struct ModelMenuProps {
    /// Every provider, in display order.
    pub offers: Vec<ModelOffer>,
    pub selected: Option<ProviderKind>,
    /// The selected provider's model name, shown on the button.
    pub model: Option<String>,
    pub on_select: Option<ProviderCallback>,
    pub on_provider_settings: Option<CloseCallback>,
}

/// Dropdown button that picks the model's provider.
pub struct ModelMenu {
    props: ModelMenuProps,
    open: bool,
    active_index: usize,
    trigger_focus: FocusHandle,
    menu_focus: FocusHandle,
}

impl ModelMenu {
    pub(crate) fn new(props: ModelMenuProps, cx: &mut Context<Self>) -> Self {
        Self {
            props,
            open: false,
            active_index: 0,
            trigger_focus: cx.focus_handle().tab_stop(true),
            menu_focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Replaces the providers and the model. Emits nothing.
    pub(crate) fn set_props(&mut self, props: ModelMenuProps, cx: &mut Context<Self>) {
        self.props = props;
        self.active_index = 0;
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn trigger_focus(&self) -> &FocusHandle {
        &self.trigger_focus
    }

    pub fn menu_focus(&self) -> &FocusHandle {
        &self.menu_focus
    }

    /// The text shown on the trigger button.
    pub(crate) fn trigger_text(&self) -> String {
        trigger_label(self.props.selected, self.props.model.as_deref())
    }

    /// The rows of the open menu.
    pub(crate) fn rows(&self) -> Vec<ModelRow> {
        let providers: Vec<ProviderKind> = self.props.offers.iter().map(|o| o.provider).collect();
        menu_rows(&providers)
    }

    fn offer(&self, provider: ProviderKind) -> Option<&ModelOffer> {
        self.props.offers.iter().find(|o| o.provider == provider)
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.active_index = 0;
        self.menu_focus.focus(window, cx);
        cx.notify();
    }

    fn close_menu(&mut self, restore_focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        if restore_focus {
            self.trigger_focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Runs the row at `ix`, then closes the menu and gives focus back to the trigger.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows().get(ix).copied() else {
            return;
        };
        self.close_menu(true, window, cx);
        // Only a provider with a key can be picked.
        if let ModelRow::Provider(provider) = row
            && self.offer(provider).is_some_and(|offer| offer.has_key)
        {
            if let Some(on_select) = self.props.on_select.clone() {
                on_select(provider, window, cx);
            }
        } else if let Some(on_settings) = self.props.on_provider_settings.clone() {
            on_settings(window, cx);
        }
    }

    fn handle_open_change(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open {
            self.open_menu(window, cx);
        } else {
            self.close_menu(false, window, cx);
        }
    }

    fn on_trigger_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "enter" | "space" | "down" | "up" => {
                if self.open {
                    self.close_menu(true, window, cx);
                } else {
                    self.open_menu(window, cx);
                }
                cx.stop_propagation();
            }
            "escape" if self.open => {
                self.close_menu(true, window, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn on_menu_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The list always has the "Provider settings" row, so count is at least 1.
        let count = self.rows().len();
        match event.keystroke.key.as_str() {
            "down" => self.active_index = (self.active_index + 1) % count,
            "up" => self.active_index = (self.active_index + count - 1) % count,
            "home" => self.active_index = 0,
            "end" => self.active_index = count - 1,
            "enter" | "space" => {
                let ix = self.active_index;
                self.activate(ix, window, cx);
            }
            "escape" => self.close_menu(true, window, cx),
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn render_trigger(&self, theme: &Theme) -> Button {
        let label = self.trigger_text();
        chip("model-menu-trigger", None, label.clone(), false, theme)
            .accessibility_label(format!("Model: {label}"))
            .selected(self.open)
            .track_focus(&self.trigger_focus)
            .tab_stop(true)
    }

    /// One provider: its model, its name, and "No key" when it has none.
    fn render_provider(
        &self,
        ix: usize,
        provider: ProviderKind,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.props.selected == Some(provider);
        let offer = self.offer(provider);
        let has_key = offer.is_some_and(|offer| offer.has_key);
        let model = offer.map(|offer| offer.model.trim().to_owned());
        let model = model.filter(|model| !model.is_empty());
        let mut aria = match &model {
            Some(model) => format!("{}, {model}", provider.label()),
            None => provider.label().to_owned(),
        };
        if selected {
            aria.push_str(", selected");
        }
        if !has_key {
            aria.push_str(", no key. Opens Provider settings.");
        }
        let id = ElementId::Name(format!("model-menu-option-{}", provider.id_slug()).into());

        menu_row(id, ix == self.active_index, theme)
            .test_support()
            .role(Role::MenuItem)
            .aria_label(aria)
            .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
            .child(check_mark(selected, theme))
            .child(render_names(provider, model, theme))
            .children((!has_key).then(|| {
                div()
                    .flex_shrink_0()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.warning)
                    .child("No key")
            }))
    }

    fn render_settings_row(
        &self,
        ix: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = menu_row("model-menu-settings", ix == self.active_index, theme)
            .test_support()
            .role(Role::MenuItem)
            .aria_label("Provider settings")
            .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
            .child(check_mark(false, theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TYPE_BODY_SIZE))
                    .text_color(theme.foreground)
                    .child("Provider settings"),
            );
        div()
            .w_full()
            .mt(px(SPACE_1))
            .pt(px(SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .child(row)
    }

    fn render_menu_content(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = menu_box("model-menu-popover", MENU_WIDTH_PX, theme)
            .test_support()
            .role(Role::Menu)
            .aria_label("Models")
            .track_focus(&self.menu_focus)
            .tab_stop(true)
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_menu(true, window, cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(Self::on_menu_key_down));
        if !self.props.offers.iter().any(|offer| offer.has_key) {
            list = list.child(
                div()
                    .px(px(SPACE_3))
                    .py(px(SPACE_2))
                    .text_size(px(TYPE_DENSE_SIZE))
                    .text_color(theme.muted_foreground)
                    .child("No provider has a key yet."),
            );
        }
        for (ix, row) in self.rows().into_iter().enumerate() {
            list = match row {
                ModelRow::Provider(provider) => {
                    list.child(self.render_provider(ix, provider, theme, cx))
                }
                ModelRow::Settings => list.child(self.render_settings_row(ix, theme, cx)),
            };
        }
        list
    }

    fn render_popover_body(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        self.render_menu_content(&theme, cx).into_any_element()
    }
}

/// The model id over the provider's name. With no saved model, the name alone.
fn render_names(
    provider: ProviderKind,
    model: Option<String>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let has_model = model.is_some();
    v_flex()
        .flex_1()
        .min_w_0()
        .children(model.map(|model| {
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(model)
        }))
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(if has_model {
                    theme.muted_foreground
                } else {
                    theme.foreground
                })
                .child(provider.label()),
        )
}

impl Render for ModelMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_open_entity = cx.entity().clone();
        let content_entity = cx.entity().clone();
        let theme = cx.theme().clone();
        let trigger = self.render_trigger(&theme);
        // The chat box sits at the foot of the panel, so the menu opens upward.
        let popover = Popover::new("model-menu-host")
            .anchor(Anchor::BottomLeft)
            .appearance(false)
            .track_focus(&self.menu_focus)
            .open(self.open)
            .on_open_change(move |open, window, cx| {
                on_open_entity.update(cx, |this, cx| this.handle_open_change(*open, window, cx));
            })
            .trigger(trigger)
            .content(move |_, _, cx| content_entity.update(cx, Self::render_popover_body));

        div()
            .min_w_0()
            .on_key_down(cx.listener(Self::on_trigger_key_down))
            .child(popover)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_lists_only_the_given_providers_then_settings() {
        let rows = menu_rows(&[ProviderKind::Claude, ProviderKind::Gemini]);
        assert_eq!(
            rows,
            vec![
                ModelRow::Provider(ProviderKind::Claude),
                ModelRow::Provider(ProviderKind::Gemini),
                ModelRow::Settings,
            ]
        );
    }

    #[test]
    fn menu_with_no_provider_shows_only_settings() {
        assert_eq!(menu_rows(&[]), vec![ModelRow::Settings]);
    }

    #[test]
    fn trigger_shows_the_model_or_choose_model() {
        assert_eq!(
            trigger_label(Some(ProviderKind::Claude), Some("claude-opus-4-6")),
            "claude-opus-4-6"
        );
        assert_eq!(trigger_label(None, None), "Choose model");
        assert_eq!(trigger_label(None, Some("gpt-5")), "Choose model");
        assert_eq!(
            trigger_label(Some(ProviderKind::OpenAi), Some("  ")),
            "Choose model"
        );
    }
}
