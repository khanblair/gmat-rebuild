//! Chat list of the edits allowed for this session, each entry with a remove button.

use std::rc::Rc;

use gpui_kit::{
    App, ElementId, IntoElement, ParentElement, Styled, Window,
    component::{Sizable as _, Theme, button::Button, h_flex, v_flex},
    div, px,
};

use crate::{
    components::session_allowance_model::SessionAllowanceRow,
    tokens::{SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

/// Called with the holder key of the row whose remove button was used.
pub type RemoveAllowance = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

/// Renders the list with a heading. Call it only when `rows` is not empty.
pub fn render_session_allowance_list(
    rows: &[SessionAllowanceRow],
    on_remove: RemoveAllowance,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut list = v_flex()
        .w_full()
        .gap(px(SPACE_1))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .border_t_1()
        .border_color(theme.border)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Allowed for this session"),
        );
    for row in rows {
        let key = row.key;
        let remove = Rc::clone(&on_remove);
        let button = Button::new(ElementId::Name(
            format!("session-allow-remove-{key}").into(),
        ))
        .xsmall()
        .outline()
        .label("Remove")
        .accessibility_label(row.remove_label)
        .tab_stop(true)
        .tooltip(row.remove_label)
        .on_click(move |_, window, cx| {
            remove(key, window, cx);
        });
        list = list.child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(SPACE_2))
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .child(div().text_size(px(TYPE_DENSE_SIZE)).child(row.title))
                        .child(
                            div()
                                .text_size(px(TYPE_LABEL_SIZE))
                                .text_color(theme.muted_foreground)
                                .child(row.detail),
                        ),
                )
                .child(button),
        );
    }
    list
}
