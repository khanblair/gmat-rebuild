//! One field of a resource property page: label, exact name, control, unit and engine error.

use gpui_kit::{
    AnyElement, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, tooltip::Tooltip, v_flex},
    div, px, relative,
};

use crate::tokens::{
    CONTROL_HEIGHT, ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE,
    TYPE_LABEL_SIZE,
};

/// Height of a group heading row in the field list.
pub const GROUP_ROW_PX: f32 = 40.0;

/// Width of the label column. The value column starts after it, so the values line up.
pub const LABEL_COLUMN_PX: f32 = 180.0;

/// Width of the unit column, kept empty for a field without a unit so the values line up.
const UNIT_COLUMN_PX: f32 = 56.0;

/// Height of a field row without an engine message: a 28 px control and 4 px above and below.
pub const FIELD_ROW_PX: f32 = 36.0;

/// Height of one line of an engine message.
pub const ERROR_LINE_PX: f32 = 18.0;

/// Characters per line used to estimate how many lines an engine message takes.
pub const ERROR_LINE_CHARS: usize = 56;

/// What a field row shows.
pub struct FieldRowProps {
    pub label: String,
    pub name: String,
    /// The name as a script writes it, such as `Sat.SMA`. It shows on the label.
    pub script_name: String,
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
            FIELD_ROW_PX + SPACE_1 + ERROR_LINE_PX * lines as f32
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
        .pb(px(SPACE_2))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.muted_foreground)
        .child(title.to_uppercase())
}

/// A field row for a wide place: a label column of fixed width, then the control, then the unit.
/// The script name shows when the pointer rests on the label. Any engine message sits under
/// the control, in words beside an icon.
pub fn field_row(props: FieldRowProps, theme: &Theme) -> impl IntoElement + use<> {
    let FieldRowProps {
        label,
        name,
        script_name,
        unit,
        edited,
        read_only,
        error,
        control,
    } = props;
    let line = h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_3))
        .child(label_column().child(render_label(
            &label,
            (&name, script_name),
            edited,
            read_only,
            theme,
        )))
        .child(div().flex_1().min_w_0().child(control))
        .child(
            div()
                .w(px(UNIT_COLUMN_PX))
                .flex_shrink_0()
                .pt(px(SPACE_2))
                .truncate()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .children(unit),
        );
    let message = error.map(|text| message_line(&name, &text, theme));
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .py(px(SPACE_1))
        .child(line)
        .children(message)
}

/// The column a row's label sits in, which the engine's message keeps empty.
fn label_column() -> Div {
    div()
        .w(px(LABEL_COLUMN_PX))
        .max_w(relative(0.45))
        .flex_shrink_0()
        .min_w_0()
}

/// The engine's message, under the control.
fn message_line(name: &str, text: &str, theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_3))
        .child(label_column())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(render_field_error(name, text, theme)),
        )
}

/// The label of a row, with its tags.
fn render_label(
    label: &str,
    (name, script_name): (&str, String),
    edited: bool,
    read_only: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let tags = [
        edited.then(|| render_tag("Edited", theme.warning, theme)),
        read_only.then(|| render_tag("Read only", theme.muted_foreground, theme)),
    ];
    h_flex()
        .id(ElementId::Name(format!("resource-label-{name}").into()))
        .w_full()
        .min_w_0()
        .h(px(CONTROL_HEIGHT))
        .items_center()
        .gap(px(SPACE_1))
        .tooltip(move |window, cx| Tooltip::new(script_name.clone()).build(window, cx))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.foreground)
                .child(label.to_owned()),
        )
        .children(tags.into_iter().flatten())
}

/// A field row for a narrow place, such as the sidebar: the control sits under its label and
/// exact name.
pub(crate) fn field_row_stacked(props: FieldRowProps, theme: &Theme) -> impl IntoElement + use<> {
    let FieldRowProps {
        label,
        name,
        script_name: _,
        unit,
        edited,
        read_only,
        error,
        control,
    } = props;

    let unit_text = unit.map(|text| {
        div()
            .flex_shrink_0()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(text)
    });
    let value = h_flex()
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
        .child(render_heading(&label, &name, edited, read_only, theme))
        .child(value)
        .children(error.map(|text| render_field_error(&name, &text, theme)))
}

/// Label with its tags on one line, and the exact engine name under it when it says more.
fn render_heading(
    label: &str,
    name: &str,
    edited: bool,
    read_only: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut title = h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_1))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_DENSE_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(label.to_owned()),
        );
    if edited {
        title = title.child(render_tag("Edited", theme.warning, theme));
    }
    if read_only {
        title = title.child(render_tag("Read only", theme.muted_foreground, theme));
    }
    // A name that only repeats the label, such as "Burn", is not written twice.
    let exact = (!name.eq_ignore_ascii_case(label)).then(|| {
        div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(name.to_owned())
    });
    v_flex().w_full().min_w_0().child(title).children(exact)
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
