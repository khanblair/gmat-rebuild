//! How a turn that did not finish is shown: a centred note such as "Stopped by you", or an error
//! card with "Retry" and "Open Providers".

use gpui_kit::{
    ElementId, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{Theme, h_flex, v_flex},
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::TurnEnd,
        agent_panel_rows::{CloseCallback, render_escaped_notice},
        safe_text::EscapedText,
    },
    icons::Glyph,
    kit::btn,
    tokens::{RADIUS_CARD, SPACE_3, SPACE_4, TYPE_BODY_SIZE, TYPE_LABEL_SIZE},
};

/// The buttons of the newest error card.
#[derive(Clone)]
pub(crate) struct ErrorActions {
    pub retry: CloseCallback,
    pub open_providers: Option<CloseCallback>,
}

/// One end of a turn. `actions` is set only on the error that ended the newest turn.
pub(crate) fn render_end_line_row(
    ix: usize,
    kind: TurnEnd,
    detail: Option<&EscapedText>,
    actions: Option<ErrorActions>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let label = match detail {
        Some(detail) => format!("{}: {}", kind.label(), detail.text),
        None => kind.label().to_owned(),
    };
    let had_escaped = detail.is_some_and(|detail| detail.had_escaped);
    let line = v_flex()
        .id(ElementId::Name(format!("agent-end-line-{ix}").into()))
        .test_support()
        .role(Role::Status)
        .aria_label(label)
        .w_full()
        .min_w_0();
    let line = match kind {
        TurnEnd::Error => line.child(error_card(kind, detail, actions, theme)),
        TurnEnd::Done | TurnEnd::Stopped | TurnEnd::Notice => {
            line.child(centred_note(kind, detail, theme))
        }
    };

    v_flex()
        .w_full()
        .min_w_0()
        .child(line)
        .children(had_escaped.then(|| render_escaped_notice(theme)))
}

/// A short note between two rules. A cause, when there is one, wraps under it.
fn centred_note(
    kind: TurnEnd,
    detail: Option<&EscapedText>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let words = match kind {
        TurnEnd::Stopped => "Stopped by you",
        TurnEnd::Done | TurnEnd::Error | TurnEnd::Notice => kind.label(),
    };
    let rule = || div().flex_1().h(px(1.0)).bg(theme.border);
    v_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_3))
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap(px(SPACE_3))
                .child(rule())
                .child(div().flex_shrink_0().child(words))
                .child(rule()),
        )
        .children(detail.map(|detail| {
            div()
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .text_center()
                .child(detail.text.clone())
        }))
}

/// The cause in a card with the danger border, and the two ways on.
fn error_card(
    kind: TurnEnd,
    detail: Option<&EscapedText>,
    actions: Option<ErrorActions>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    // The card already says it is an error, so the session's "error: " is not repeated.
    let text = detail.map_or_else(
        || kind.label().to_owned(),
        |detail| {
            let text = detail.text.strip_prefix("error: ");
            text.unwrap_or(&detail.text).to_owned()
        },
    );
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_3))
        .px(px(SPACE_4))
        .py(px(SPACE_4 - 2.0))
        .rounded(px(RADIUS_CARD))
        .border_1()
        .border_color(theme.danger)
        .bg(theme.danger.opacity(0.14))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_start()
                .gap(px(SPACE_3))
                .child(Glyph::Err.icon(15.0).text_color(theme.danger))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(TYPE_BODY_SIZE))
                        .child(text),
                ),
        )
        .children(actions.map(error_buttons))
}

fn error_buttons(actions: ErrorActions) -> impl IntoElement {
    let retry = actions.retry;
    let retry = btn("agent-retry", "Retry")
        .outline()
        .tab_stop(true)
        .on_click(move |_, window, cx| retry(window, cx));
    let providers = actions.open_providers.map(|open| {
        btn("agent-open-providers", "Open Providers")
            .outline()
            .tab_stop(true)
            .on_click(move |_, window, cx| open(window, cx))
    });
    h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(SPACE_3))
        .child(retry)
        .children(providers)
}
