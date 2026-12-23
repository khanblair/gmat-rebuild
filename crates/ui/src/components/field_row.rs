//! One field of a resource property page: label, exact name, control, unit and engine error.

use gpui_kit::{
    AnyElement, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};

use crate::tokens::{
    ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
};

/// Height of a group heading row in the field list.
pub const GROUP_ROW_PX: f32 = 28.0;

/// Height of a field row without an engine message.
pub const FIELD_ROW_PX: f32 = 88.0;

/// Height of one line of an engine message.
pub const ERROR_LINE_PX: f32 = 18.0;

/// Characters per line used to estimate how many lines an engine message takes.
pub const ERROR_LINE_CHARS: usize = 56;

/// What a field row shows.
pub struct FieldRowProps {
    pub label: String,
    pub name: String,
    pub unit: Option<String>,
    pub edited: bool,
    pub read_only: bool,
    pub error: Option<String>,
    pub control: AnyElement,
}

/// Height of a field row, including its engine message when there is one.
#[must_use]
pub fn field_row_height(error: Option<&str>) -> f32 {
    match error {
        None => FIELD_ROW_PX,
        Some(text) => {
            let chars = text.chars().count().max(1);
            let lines = chars.div_ceil(ERROR_LINE_CHARS);
            FIELD_ROW_PX + SPACE_2 + ERROR_LINE_PX * lines as f32
        }
    }
}

/// Heading for a group of fields.
pub fn group_header(title: &str, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .w_full()
        .h(px(GROUP_ROW_PX))
        .flex()
        .items_end()
        .pb(px(SPACE_1))
        .text_size(px(TYPE_LABEL_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.muted_foreground)
        .child(title.to_owned())
}

/// A field row: heading with label and exact name, then the control with its unit, then any
/// engine message in words beside an icon.
pub fn field_row(props: FieldRowProps, theme: &Theme) -> impl IntoElement + use<> {
    let FieldRowProps {
        label,
        name,
        unit,
        edited,
        read_only,
        error,
        control,
    } = props;

    let heading = render_heading(&label, &name, edited, read_only, theme);

    let unit_text = unit.map(|text| {
        div()
            .flex_shrink_0()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(text)
    });
    let control_row = h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(div().flex_1().min_w_0().child(control))
        .children(unit_text);

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .py(px(SPACE_2))
        .border_b_1()
        .border_color(theme.border)
        .child(heading)
        .child(control_row)
        .children(error.map(|text| render_field_error(&name, &text, theme)))
}

/// Label, exact engine name, and tags for the edited and read-only states.
fn render_heading(
    label: &str,
    name: &str,
    edited: bool,
    read_only: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut heading = h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_DENSE_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(label.to_owned()),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(name.to_owned()),
        );
    if edited {
        heading = heading.child(render_tag("Edited", theme.warning, theme));
    }
    if read_only {
        heading = heading.child(render_tag("Read only", theme.muted_foreground, theme));
    }
    heading
}

fn render_tag(
    text: &'static str,
    color: gpui_kit::Hsla,
    theme: &Theme,
) -> impl IntoElement + use<> {
    div()
        .flex_shrink_0()
        .px(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(color)
        .bg(theme.background)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(color)
        .child(text)
}

/// The engine's message, in words, with an icon. It is never shown by colour alone.
fn render_field_error(name: &str, text: &str, theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .id(ElementId::Name(
            format!("resource-field-error-{name}").into(),
        ))
        .test_support()
        .role(Role::Alert)
        .aria_label(text.to_owned())
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_1))
        .child(
            div().pt(px(SPACE_1)).flex_shrink_0().child(
                Icon::new(LucideIcon::CircleX)
                    .with_size(px(ICON_SMALL))
                    .text_color(theme.danger),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.danger)
                .child(text.to_owned()),
        )
}
