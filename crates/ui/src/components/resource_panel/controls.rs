//! Field controls for the resource panel: text input, switch, choice buttons and read-only value.
//! Each control is keyboard reachable. Rows are built only when the virtual list shows them.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState},
        switch::Switch,
    },
    div, px,
};

use super::{FieldInput, READ_ONLY_SLOT, ResourcePanel};
use crate::{
    components::resource_form_model::FormField,
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, TYPE_DENSE_SIZE},
};

impl ResourcePanel {
    /// Editable text field for text, number, reference and list kinds, and for unknown kinds.
    pub(super) fn text_control(
        &mut self,
        index: usize,
        field: &FormField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.input_for(index, field, window, cx);
        Input::new(&state)
            .aria_label(format!("{} ({})", field.label(), field.name()))
            .w_full()
            .min_w_0()
            .h(px(CONTROL_HEIGHT))
            .text_size(px(TYPE_DENSE_SIZE))
            .into_any_element()
    }

    /// Switch for a Boolean field. The engine's words are "true" and "false".
    pub(super) fn switch_control(
        &mut self,
        index: usize,
        field: &FormField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = field.value() == "true";
        let weak = cx.entity().downgrade();
        let id = ElementId::Name(format!("resource-field-switch-{index}").into());
        Switch::new(id)
            .checked(on)
            .label(field.label())
            .tab_stop(true)
            .on_click(move |checked: &bool, _: &mut Window, cx: &mut App| {
                let text = if *checked { "true" } else { "false" };
                let _ = weak.update(cx, |this, cx| this.set_field_text(index, text, cx));
            })
            .into_any_element()
    }

    /// One button per allowed value. The selected value has a check icon and is marked in words
    /// for screen readers.
    pub(super) fn choice_control(
        &mut self,
        index: usize,
        field: &FormField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = field.value().to_owned();
        let weak = cx.entity().downgrade();
        let mut buttons = Vec::new();
        for (option, value) in field.spec().allowed.iter().enumerate() {
            let selected = *value == current;
            let focus = self
                .option_focus
                .entry((index, option))
                .or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone();
            let chosen = value.clone();
            let weak = weak.clone();
            let label = if selected {
                format!("{value}, selected")
            } else {
                value.clone()
            };
            let id = ElementId::Name(format!("resource-field-{index}-option-{option}").into());
            let button = Button::new(id)
                .small()
                .label(value.clone())
                .accessibility_label(label)
                .track_focus(&focus)
                .tab_stop(true)
                .on_click(move |_, _, cx: &mut App| {
                    let _ = weak.update(cx, |this, cx| this.set_field_text(index, &chosen, cx));
                });
            buttons.push(if selected {
                button.outline().icon(LucideIcon::CircleCheck)
            } else {
                button.outline()
            });
        }
        let row = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .children(buttons);
        if current.is_empty() || field.spec().allowed.contains(&current) {
            return row.into_any_element();
        }
        let theme = cx.theme().clone();
        with_off_list_note(row.into_any_element(), &current, &theme)
    }

    /// The value of a read-only field as text. It takes focus so a keyboard user can reach it.
    pub(super) fn read_only_control(
        &mut self,
        index: usize,
        field: &FormField,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focus = self
            .option_focus
            .entry((index, READ_ONLY_SLOT))
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let shown = if field.value().is_empty() {
            "(empty)".to_owned()
        } else {
            field.value().to_owned()
        };
        let id = ElementId::Name(format!("resource-field-{index}-value").into());
        let cut = self.is_cut(index);
        let value = div()
            .id(id)
            .test_support()
            .aria_label(if cut {
                format!("{} (read only): {shown}. Cut value. Open the script editor for the whole value.", field.label())
            } else {
                format!("{} (read only): {shown}", field.label())
            })
            .track_focus(&focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .w_full()
            .min_w_0()
            .px(px(SPACE_2))
            .py(px(SPACE_1))
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border)
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.foreground)
            .child(shown);
        if cut {
            gpui_kit::component::v_flex()
                .w_full()
                .child(value)
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.muted_foreground)
                        .child("Cut value. Open the script editor for the whole value."),
                )
                .into_any_element()
        } else {
            value.into_any_element()
        }
    }

    /// The input for a text field. It is made the first time the field's row is built.
    fn input_for(
        &mut self,
        index: usize,
        field: &FormField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = self.inputs.get(&index) {
            return input.state.clone();
        }
        // The engine's default is the placeholder. The input shows a placeholder only while it
        // is empty, so it never becomes part of the value.
        let default = field.default_text().map(str::to_owned);
        let state = cx.new(|cx| {
            let input = InputState::new(window, cx);
            match default {
                Some(text) => input.placeholder(text),
                None => input,
            }
        });
        state.update(cx, |input, cx| {
            input.set_value(field.value().to_owned(), window, cx)
        });
        let sub = cx.subscribe(
            &state,
            move |this: &mut Self,
                  input: Entity<InputState>,
                  event: &InputEvent,
                  cx: &mut Context<Self>| {
                this.on_field_change(index, input, event, cx);
            },
        );
        self.inputs.insert(
            index,
            FieldInput {
                state: state.clone(),
                _sub: sub,
            },
        );
        state
    }
}

/// The choices, with a note that the script's value is not one of them. The value stays shown,
/// and it is written only when the user picks a choice.
fn with_off_list_note(row: AnyElement, current: &str, theme: &Theme) -> AnyElement {
    gpui_kit::component::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .child(row)
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(format!("Script value {current} is not one of the choices.")),
        )
        .into_any_element()
}
