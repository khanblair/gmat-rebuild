//! The laid-out form of a command summary: the epoch, the large figures and the two state tables.

use gpui_kit::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{ActiveTheme as _, h_flex, tooltip::Tooltip, v_flex},
    div, px,
};

use crate::{
    components::summary_values::{StateValue, SummaryValues, places_of, rounded},
    tokens::RADIUS_CARD,
};

/// The epoch, figures and tables of `values`.
pub(super) fn render_values(values: &SummaryValues, system: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let epoch = values.epoch.clone().map(|epoch| {
        div()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(epoch)
    });
    let figures: Vec<AnyElement> = [&values.rmag, &values.vmag]
        .into_iter()
        .flatten()
        .map(|value| figure(value, cx))
        .collect();
    let system = values
        .coordinate_system
        .as_deref()
        .unwrap_or(system)
        .to_owned();
    let cartesian = table(
        "summary-cartesian",
        format!("Cartesian, {system}"),
        &values.cartesian,
        cx,
    );
    let keplerian = (!values.keplerian.is_empty()).then(|| {
        table(
            "summary-keplerian",
            "Keplerian".to_owned(),
            &values.keplerian,
            cx,
        )
    });
    v_flex()
        .w_full()
        .min_w_0()
        .children(epoch)
        .child(
            h_flex()
                .flex_wrap()
                .items_start()
                .gap(px(36.0))
                .mt(px(18.0))
                .mb(px(20.0))
                .children(figures),
        )
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_start()
                .gap(px(16.0))
                .child(cartesian)
                .children(keplerian),
        )
        .into_any_element()
}

/// One large number: its name, the whole part, the decimals in a lighter color and the unit.
fn figure(value: &StateValue, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let shown = rounded(&value.raw, places_of(value.name));
    let (whole, decimals) = match shown.split_once('.') {
        Some((whole, decimals)) => (whole.to_owned(), format!(".{decimals}")),
        None => (shown.clone(), String::new()),
    };
    v_flex()
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.muted_foreground)
                .child(value.name),
        )
        .child(
            h_flex()
                .items_end()
                .text_size(px(30.0))
                .line_height(px(38.0))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(whole))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(decimals),
                )
                .child(
                    div()
                        .ml(px(4.0))
                        .mb(px(3.0))
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .text_color(theme.muted_foreground)
                        .child(value.unit),
                ),
        )
        .into_any_element()
}

/// One table card: name, value and unit. The full digits are in each value's tooltip.
fn table(id: &'static str, title: String, values: &[StateValue], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let row = |name: AnyElement, value: AnyElement, unit: &str| {
        h_flex()
            .w_full()
            .items_center()
            .px(px(10.0))
            .py(px(6.0))
            .gap(px(12.0))
            .child(div().flex_1().min_w_0().child(name))
            .child(value)
            .child(
                div()
                    .w(px(36.0))
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(unit.to_owned()),
            )
    };
    let head = row(
        div().child(title.clone()).into_any_element(),
        div().child("Value").into_any_element(),
        "Unit",
    )
    .bg(theme.muted)
    .text_size(px(11.0))
    .font_weight(FontWeight::MEDIUM)
    .text_color(theme.muted_foreground);
    let body = values.iter().enumerate().map(|(at, value)| {
        let exact = format!("{} = {} {}", value.name, value.raw, value.unit);
        let number = div()
            .id((id, at))
            .test_support()
            .aria_label(exact.clone())
            .tooltip(move |window, cx| Tooltip::new(exact.clone()).build(window, cx))
            .child(rounded(&value.raw, places_of(value.name)))
            .into_any_element();
        row(
            div().child(value.name).into_any_element(),
            number,
            value.unit,
        )
        .border_t_1()
        .border_color(theme.border)
        .font_family(theme.mono_font_family.clone())
    });
    v_flex()
        .flex_1()
        .min_w(px(230.0))
        .max_w(px(360.0))
        .overflow_hidden()
        .rounded(px(RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .text_size(px(12.0))
        .line_height(px(16.0))
        .child(head)
        .children(body)
        .into_any_element()
}
