//! Saved rules for each action. The caller supplies names and the current rule.

use std::rc::Rc;

use gpui_kit::{
    App, ElementId, IntoElement, ParentElement, Styled, Window,
    component::{Selectable as _, Sizable as _, Theme, button::Button, h_flex, v_flex},
    div, px,
};

use crate::components::safe_text::escape_str;
use crate::tokens::{SPACE_1, SPACE_2, TYPE_DENSE_SIZE};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionRuleRow {
    pub action: String,
    pub rule: Option<&'static str>,
    pub can_loosen: bool,
}

pub type ChangeRule = Rc<dyn Fn(String, Option<&'static str>, &mut Window, &mut App)>;

fn rule_button(
    action: &str,
    label: &'static str,
    value: Option<&'static str>,
    selected: bool,
    callback: ChangeRule,
) -> Button {
    let action_name = action.to_owned();
    Button::new(ElementId::Name(format!("rule-{action}-{label}").into()))
        .xsmall()
        .outline()
        .label(label)
        .selected(selected)
        .accessibility_label(format!("{label} for {action}"))
        .tab_stop(true)
        .on_click(move |_, window, cx| callback(action_name.clone(), value, window, cx))
}

pub fn render_permission_rules(
    rows: &[PermissionRuleRow],
    callback: ChangeRule,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut list = v_flex()
        .w_full()
        .gap(px(SPACE_2))
        .px_2()
        .py_2()
        .border_t_1()
        .border_color(theme.border);
    for row in rows {
        let mut choices = h_flex()
            .gap(px(SPACE_1))
            .child(rule_button(
                &row.action,
                "Clear",
                None,
                row.rule.is_none(),
                Rc::clone(&callback),
            ))
            .child(rule_button(
                &row.action,
                "Refuse",
                Some("refuse"),
                row.rule == Some("refuse"),
                Rc::clone(&callback),
            ));
        if row.can_loosen {
            choices = choices
                .child(rule_button(
                    &row.action,
                    "Ask",
                    Some("ask"),
                    row.rule == Some("ask"),
                    Rc::clone(&callback),
                ))
                .child(rule_button(
                    &row.action,
                    "Allow",
                    Some("allow"),
                    row.rule == Some("allow"),
                    Rc::clone(&callback),
                ));
        }
        list = list.child(
            v_flex()
                .gap(px(SPACE_1))
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .child(escape_str(&row.action)),
                )
                .child(choices),
        );
    }
    list
}
