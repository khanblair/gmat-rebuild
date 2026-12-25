//! Pure rendering helpers for `ProviderSettings` rows, status badges, and banners.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Role, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        Icon, Sizable as _, Theme, h_flex,
        input::{Input, InputContentType, InputState},
        spinner::Spinner,
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        provider_settings_model::{ProviderEntry, ProviderStatus},
        safe_text::wrap_text_columns,
    },
    tokens::{
        CONTROL_HEIGHT, ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_BODY_SIZE,
        TYPE_DENSE_LINE, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Wrap limit for error text so unbroken strings fit inside the detail pane at 960 px width.
pub const PROVIDER_ERROR_WRAP_COLS: usize = 52;

pub(crate) fn render_status_badge(
    id: ElementId,
    status: &ProviderStatus,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let color = status.color(theme);
    let icon = if status.uses_spinner() {
        Spinner::new().xsmall().color(color).into_any_element()
    } else {
        Icon::new(status.icon())
            .with_size(px(ICON_SMALL))
            .text_color(color)
            .into_any_element()
    };

    h_flex()
        .id(id)
        .test_support()
        .role(Role::Status)
        .aria_label(status.label())
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_1))
        .child(icon)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(status.label()),
        )
}

pub(crate) type SelectCallback = Rc<dyn Fn(&mut Window, &mut App)>;
pub(crate) type RowKeyCallback = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

pub(crate) struct ProviderRowCallbacks {
    pub on_select: SelectCallback,
    pub on_key: RowKeyCallback,
}

/// A card's first line: the provider, its status, whether a key is saved and the model in use.
/// A click or Enter selects the card.
pub(crate) fn render_provider_row(
    entry: &ProviderEntry,
    selected: bool,
    focus_handle: &FocusHandle,
    theme: &Theme,
    callbacks: ProviderRowCallbacks,
) -> impl IntoElement + use<> {
    let ProviderRowCallbacks { on_select, on_key } = callbacks;
    let slug = entry.provider.id_slug();
    let key_note = if entry.has_key { "Key saved" } else { "No key" };
    let aria = format!(
        "{}, {}, {}",
        entry.provider.label(),
        entry.status.label(),
        key_note
    );

    h_flex()
        .id(ElementId::Name(format!("provider-row-{slug}").into()))
        .test_support()
        .role(Role::Tab)
        .aria_label(aria)
        .aria_selected(selected)
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_3))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.transparent)
        .cursor_pointer()
        .hover(|style| style.bg(theme.list_hover))
        .track_focus(focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_color(theme.ring))
        .on_click(move |_, window, cx| on_select(window, cx))
        .on_key_down(move |event, window, cx| on_key(event, window, cx))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_BODY_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(entry.provider.label()),
        )
        .child(render_status_badge(
            ElementId::Name(format!("provider-row-status-{slug}").into()),
            &entry.status,
            theme,
        ))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(key_note),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(entry.model.clone()),
        )
}

pub(crate) fn render_field_group(
    label: &'static str,
    input: AnyElement,
    hint: AnyElement,
    theme: &Theme,
) -> impl IntoElement + use<> {
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_2))
        .child(render_form_label(label, theme))
        .child(input)
        .child(hint)
}

pub(crate) fn render_error_banner(
    formatted_error: &str,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let lines = wrap_text_columns(formatted_error, PROVIDER_ERROR_WRAP_COLS);
    v_flex()
        .id("provider-error")
        .test_support()
        .role(Role::Alert)
        .aria_label(formatted_error.to_owned())
        .w_full()
        .min_w_0()
        .p(px(SPACE_2))
        .gap(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.danger)
        .bg(theme.background)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap(px(SPACE_1))
                .child(
                    Icon::new(LucideIcon::CircleX)
                        .with_size(px(ICON_SMALL))
                        .text_color(theme.danger),
                )
                .child(
                    div()
                        .text_size(px(TYPE_LABEL_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.danger)
                        .child("Provider error"),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .min_w_0()
                .children(lines.into_iter().map(|chunk| {
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .line_height(px(TYPE_DENSE_LINE))
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.danger)
                        .child(chunk)
                })),
        )
}

pub(crate) fn render_base_url_warning(warning: &str, theme: &Theme) -> impl IntoElement + use<> {
    let lines = wrap_text_columns(warning, PROVIDER_ERROR_WRAP_COLS);
    h_flex()
        .id("provider-base-url-warning")
        .test_support()
        .role(Role::Alert)
        .aria_label(warning.to_owned())
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_1))
        .p(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.warning)
        .bg(theme.background)
        .child(
            div().pt(px(2.0)).flex_shrink_0().child(
                Icon::new(LucideIcon::TriangleAlert)
                    .with_size(px(ICON_SMALL))
                    .text_color(theme.warning),
            ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .children(lines.into_iter().map(|chunk| {
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(TYPE_LABEL_SIZE))
                        .text_color(theme.warning)
                        .child(chunk)
                })),
        )
}

pub(crate) fn render_privacy_notice(theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .id("provider-privacy-notice")
        .test_support()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_2))
        .p(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .child(
            div().pt(px(2.0)).flex_shrink_0().child(
                Icon::new(LucideIcon::Info)
                    .with_size(px(ICON_SMALL))
                    .text_color(theme.info),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(
                    "Keys stay in the macOS Keychain. Sent to the chosen AI provider: the conversation, and the script and result text the agent reads. The provider's terms apply.",
                ),
        )
}

pub(crate) fn render_form_label(label: &'static str, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .text_size(px(TYPE_LABEL_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .child(label)
}

pub(crate) fn render_key_status_hint(has_key: bool, theme: &Theme) -> AnyElement {
    let text = if has_key {
        "Key saved. It is never shown again; enter a new key to replace it."
    } else {
        "No key saved."
    };
    div()
        .id("provider-key-status")
        .test_support()
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

pub(crate) fn render_muted_hint(text: &'static str, theme: &Theme) -> AnyElement {
    div()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

pub(crate) fn render_text_input(
    state: &Entity<InputState>,
    id: &'static str,
    aria: String,
    content_type: Option<InputContentType>,
) -> AnyElement {
    let mut input = Input::new(state)
        .accessibility_id(id)
        .aria_label(aria)
        .w_full()
        .min_w_0()
        .h(px(CONTROL_HEIGHT))
        .text_size(px(TYPE_DENSE_SIZE));
    if let Some(kind) = content_type {
        input = input.content_type(kind);
    }
    input.into_any_element()
}

pub(crate) fn render_provider_list_shell(cards: Vec<AnyElement>) -> impl IntoElement + use<> {
    v_flex()
        .id("provider-list")
        .test_support()
        .role(Role::TabList)
        .aria_label("AI providers")
        .w_full()
        .min_w_0()
        .gap(px(SPACE_3))
        .children(cards)
}
