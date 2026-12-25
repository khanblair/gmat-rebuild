//! Field controls for the resource panel: text input, choice list and read-only value.
//! Each control is keyboard reachable. Rows are built only when the virtual list shows them.

use gpui_kit::{
    AnyElement, AppContext as _, Context, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement as _, Styled, TestSupportExt as _, WeakEntity,
    Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, Size, Theme,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{FieldInput, READ_ONLY_SLOT, ResourcePanel};
use crate::{
    components::resource_form_model::{FieldKind, FieldSpec, FormField},
    components::safe_text::escape_str,
    icons::Glyph,
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, TYPE_DENSE_SIZE},
};

/// Option slot of the choice button's focus handle.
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
        let theme = cx.theme();
        let input = Input::new(&state)
            .disabled(self.busy)
            .aria_label(format!("{} ({})", field.label(), field.name()))
            .w_full()
            .min_w_0()
            .h(px(CONTROL_HEIGHT))
            .bg(theme.background)
            .font_family(theme.mono_font_family.clone())
            .text_size(px(TYPE_DENSE_SIZE));
        match field.error() {
            Some(_) => input.border_color(theme.danger).into_any_element(),
            None => input.into_any_element(),
        }
    }

    /// One button that shows the current value and opens the list of allowed values, with the
    /// current one checked. A value outside the list keeps its note.
    pub(super) fn choice_control(
        &mut self,
        index: usize,
        field: &FormField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = field.value().to_owned();
        let row = self.choice_popup(index, field, cx);
        if current.is_empty() || listed(field.spec(), &current) {
            return row;
        }
        let theme = cx.theme().clone();
        with_off_list_note(row, &current, &theme)
    }

    fn choice_popup(
        &mut self,
        index: usize,
        field: &FormField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = field.value().to_owned();
        // A field the script does not set runs with the engine's default, so it shows that,
        // in the muted colour of a placeholder.
        let unset = current.is_empty();
        let shown = choice_label(match field.default_text() {
            Some(default) if unset => default,
            _ => &current,
        });
        let focus = self
            .option_focus
            .entry((index, POPUP_SLOT))
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let weak = cx.entity().downgrade();
        let mut allowed = field.spec().allowed.clone();
        // The current value stays in the list, also when the engine does not list it.
        if !unset && !listed(field.spec(), &current) {
            allowed.push(current.clone());
        }
        let id = ElementId::Name(format!("resource-field-{index}-choice").into());
        let face = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap(px(SPACE_2))
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(px(TYPE_DENSE_SIZE))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(unset, |text| text.text_color(cx.theme().muted_foreground))
                    .child(shown.clone()),
            )
            .child(Glyph::ChevronDown.icon(12.0));
        Button::new(id)
            .with_size(Size::Large)
            .outline()
            .w_full()
            .h(px(CONTROL_HEIGHT))
            .px(px(8.0))
            .bg(cx.theme().background)
            .accessibility_label(format!("{} ({}): {shown}", field.label(), field.name()))
            .track_focus(&focus)
            .tab_stop(true)
            .disabled(self.busy)
            .child(div().w_full().min_w_0().child(face))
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
            .h(px(CONTROL_HEIGHT))
            .flex()
            .items_center()
            .px(px(SPACE_2))
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border)
            .font_family(theme.mono_font_family.clone())
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.muted_foreground)
            .child(div().min_w_0().truncate().child(shown));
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

/// True when the value is one of the choices. A Boolean's words ignore case, as GMAT does.
fn listed(spec: &FieldSpec, current: &str) -> bool {
    spec.allowed.iter().any(|value| {
        value == current || (spec.kind == FieldKind::Boolean && value.eq_ignore_ascii_case(current))
    })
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
                .checked(value.eq_ignore_ascii_case(current))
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
