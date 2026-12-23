//! Model button for the agent composer. It shows the selected provider's model, or "Choose
//! model". Its menu lists only the providers it was given (those with a key), then "Provider
//! settings". Keys work as they do in `ModeMenu`.

use std::rc::Rc;

use gpui_kit::{
    Anchor, App, Context, ElementId, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    base::actions::Cancel,
    component::{
        ActiveTheme as _, Icon, Selectable as _, Sizable as _, Theme, button::Button, h_flex,
        popover::Popover, v_flex,
    },
    div, px,
};

use crate::{
    components::{ProviderKind, agent_panel_rows::CloseCallback},
    tokens::{
        ICON_SMALL, RADIUS_CONTROL, RADIUS_OVERLAY, SPACE_1, SPACE_2, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

const MENU_WIDTH_PX: f32 = 280.0;

/// Trigger text when no model is chosen.
pub(crate) const CHOOSE_MODEL_LABEL: &str = "Choose model";

/// Called with the provider the user picked.
pub(crate) type ProviderCallback = Rc<dyn Fn(ProviderKind, &mut Window, &mut App)>;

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
    /// Providers that have a key, in display order.
    pub providers: Vec<ProviderKind>,
    pub selected: Option<ProviderKind>,
    /// The selected provider's model name, shown on the button.
    pub model: Option<String>,
    /// Token-use line at the foot of the menu. `None` hides it.
    pub token_line: Option<String>,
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

    /// Replaces the providers, model and token line. Emits nothing.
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
        menu_rows(&self.props.providers)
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
        match row {
            ModelRow::Provider(provider) => {
                if let Some(on_select) = self.props.on_select.clone() {
                    on_select(provider, window, cx);
                }
            }
            ModelRow::Settings => {
                if let Some(on_settings) = self.props.on_provider_settings.clone() {
                    on_settings(window, cx);
                }
            }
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

    fn render_trigger(&self) -> Button {
        let label = self.trigger_text();
        Button::new("model-menu-trigger")
            .xsmall()
            .outline()
            .label(label.clone())
            .dropdown_caret(true)
            .accessibility_label(format!("Model: {label}"))
            .selected(self.open)
            .track_focus(&self.trigger_focus)
            .tab_stop(true)
    }

    /// The id, text, accessibility label and icon of one row.
    fn row_content(&self, row: ModelRow) -> (String, String, String, LucideIcon) {
        match row {
            ModelRow::Provider(provider) => {
                let selected = self.props.selected == Some(provider);
                let label = provider.label().to_owned();
                let aria = if selected {
                    format!("{label}, selected")
                } else {
                    label.clone()
                };
                let icon = if selected {
                    LucideIcon::CircleCheck
                } else {
                    LucideIcon::Cpu
                };
                (
                    format!("model-menu-option-{}", provider.id_slug()),
                    label,
                    aria,
                    icon,
                )
            }
            ModelRow::Settings => (
                "model-menu-settings".to_owned(),
                "Provider settings".to_owned(),
                "Provider settings".to_owned(),
                LucideIcon::Settings,
            ),
        }
    }

    fn render_row(
        &self,
        ix: usize,
        row: ModelRow,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_active = ix == self.active_index;
        let (id, text, aria, icon) = self.row_content(row);
        let bg = if is_active {
            theme.list_active
        } else {
            theme.popover
        };
        let border_color = if is_active { theme.ring } else { bg };
        let icon_color = match row {
            ModelRow::Provider(provider) if self.props.selected == Some(provider) => theme.primary,
            _ => theme.muted_foreground,
        };

        h_flex()
            .id(ElementId::Name(id.into()))
            .test_support()
            .role(Role::MenuItem)
            .aria_label(aria)
            .w_full()
            .min_w_0()
            .p(px(SPACE_2))
            .items_center()
            .gap(px(SPACE_2))
            .rounded(px(RADIUS_CONTROL))
            .border_2()
            .border_color(border_color)
            .bg(bg)
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.activate(ix, window, cx);
            }))
            .child(
                Icon::new(icon)
                    .with_size(px(ICON_SMALL))
                    .text_color(icon_color),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(text),
            )
    }

    fn render_menu_content(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = v_flex()
            .id("model-menu-popover")
            .test_support()
            .role(Role::Menu)
            .aria_label("Models")
            .w(px(MENU_WIDTH_PX))
            .p(px(SPACE_2))
            .gap(px(SPACE_1))
            .rounded(px(RADIUS_OVERLAY))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .track_focus(&self.menu_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_menu(true, window, cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(Self::on_menu_key_down));

        if self.props.providers.is_empty() {
            list = list.child(
                div()
                    .px(px(SPACE_2))
                    .py(px(SPACE_1))
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child("No provider has a key yet."),
            );
        }
        for (ix, row) in self.rows().into_iter().enumerate() {
            list = list.child(self.render_row(ix, row, theme, cx));
        }
        list.children(
            self.props
                .token_line
                .clone()
                .map(|line| render_token_foot(line, theme)),
        )
    }

    fn render_popover_body(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        self.render_menu_content(&theme, cx).into_any_element()
    }
}

/// The token-use line at the foot of the menu.
fn render_token_foot(line: String, theme: &Theme) -> impl IntoElement {
    div()
        .w_full()
        .min_w_0()
        .px(px(SPACE_2))
        .py(px(SPACE_1))
        .border_t_1()
        .border_color(theme.border)
        .whitespace_normal()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(line)
}

impl Render for ModelMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_open_entity = cx.entity().clone();
        let content_entity = cx.entity().clone();
        let trigger = self.render_trigger();
        // The composer sits at the foot of the panel, so the menu opens upward.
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
