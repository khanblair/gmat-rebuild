//! Field controls for the resource panel: text input, switch, choice buttons and read-only value.
//! Each control is keyboard reachable. Rows are built only when the virtual list shows them.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement as _, Styled, TestSupportExt as _, WeakEntity,
    Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        switch::Switch,
    },
    div, px,
};

use super::{FieldInput, READ_ONLY_SLOT, ResourcePanel};
use crate::{
    components::resource_form_model::FormField,
    components::safe_text::escape_str,
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, TYPE_DENSE_SIZE},
};

/// A choice field with more than this many allowed values is one pop-up button, not one button
/// per value.
const MAX_CHOICE_BUTTONS: usize = 3;

/// Option slot of the pop-up button's focus handle. Button fields use their option index instead.
const POPUP_SLOT: usize = 0;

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

    /// Three or fewer allowed values are one button each. More than three give one pop-up button
    /// that lists them. A value outside the list keeps its note.
    pub(super) fn choice_control(
        &mut self,
        index: usize,
        field: &FormField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = field.value().to_owned();
        let row = if field.spec().allowed.len() > MAX_CHOICE_BUTTONS {
            self.choice_popup(index, field, cx)
        } else {
            self.choice_buttons(index, field, cx)
        };
        if current.is_empty() || field.spec().allowed.contains(&current) {
            return row;
        }
        let theme = cx.theme().clone();
        with_off_list_note(row, &current, &theme)
    }

    /// One button per allowed value. The selected value has a check icon and is marked in words
    /// for screen readers.
    fn choice_buttons(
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
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .children(buttons)
            .into_any_element()
    }

    /// One pop-up button that shows the current value. Its menu lists every allowed value, and the
    /// current one is checked. The button's focus handle uses option slot 0.
    fn choice_popup(
        &mut self,
        index: usize,
        field: &FormField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = field.value().to_owned();
        let shown = choice_label(&current);
        let focus = self
            .option_focus
            .entry((index, POPUP_SLOT))
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let weak = cx.entity().downgrade();
        let allowed = field.spec().allowed.clone();
        let id = ElementId::Name(format!("resource-field-{index}-choice").into());
        Button::new(id)
            .small()
            .outline()
            .label(shown.clone())
            .accessibility_label(format!("{} ({}): {shown}", field.label(), field.name()))
            .track_focus(&focus)
            .tab_stop(true)
            .dropdown_menu(move |menu, _, _| choice_menu(menu, &weak, index, &allowed, &current))
            .into_any_element()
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

/// The text of a choice pop-up button: the value with control and direction characters shown,
/// since a value from a script can hold them.
fn choice_label(current: &str) -> String {
    if current.is_empty() {
        "Choose".to_owned()
    } else {
        escape_str(current)
    }
}

/// The pop-up menu of a choice field: one item per allowed value, the current one checked. Picking
/// an item writes that value to the field.
fn choice_menu(
    menu: PopupMenu,
    weak: &WeakEntity<ResourcePanel>,
    index: usize,
    allowed: &[String],
    current: &str,
) -> PopupMenu {
    allowed.iter().fold(menu, |menu, value| {
        let weak = weak.clone();
        let chosen = value.clone();
        menu.item(
            PopupMenuItem::new(value.clone())
                .checked(value == current)
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.set_field_text(index, &chosen, cx));
                }),
        )
    })
}

/// The choices, with a note that the script's value is not one of them. The value stays shown,
/// and it is written only when the user picks a choice.
fn with_off_list_note(row: AnyElement, current: &str, theme: &Theme) -> AnyElement {
    let note = format!(
        "Script value {} is not one of the choices.",
        escape_str(current)
    );
    gpui_kit::component::v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .child(row)
        .child(
            // One line, so the row height holds in a narrow page. The value comes early in the
            // text, and screen readers get all of it.
            div()
                .id("resource-off-list-note")
                .test_support()
                .aria_label(note.clone())
                .w_full()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(note),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::choice_label;

    #[test]
    fn a_choice_button_shows_hidden_characters_and_asks_when_empty() {
        assert_eq!(choice_label(""), "Choose");
        assert_eq!(choice_label("UTCGregorian"), "UTCGregorian");
        let shown = choice_label("UTC\u{202e}ddd");
        assert!(
            !shown.contains('\u{202e}'),
            "a direction override got through"
        );
    }
}
