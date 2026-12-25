//! The table of saved rules: each action with its risk class and a dropdown for its rule. The
//! caller supplies names and the current rule.

use std::rc::Rc;

use gpui_kit::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Styled,
    Window,
    component::{
        Theme,
        button::Button,
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        v_flex,
    },
    div, px,
};

use crate::components::safe_text::escape_str;
use crate::tokens::{RADIUS_CARD, TYPE_DENSE_SIZE};

/// Width of the risk class column.
const RISK_WIDTH: f32 = 220.0;
/// Width of the rule column and its dropdown.
const RULE_WIDTH: f32 = 140.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionRuleRow {
    pub action: String,
    pub rule: Option<&'static str>,
    pub can_loosen: bool,
    /// The action's risk class, in words.
    pub risk: &'static str,
}

pub type ChangeRule = Rc<dyn Fn(String, Option<&'static str>, &mut Window, &mut App)>;

/// A choice of the dropdown: its words and the rule it saves. No rule is "None".
type Choice = (&'static str, Option<&'static str>);

/// The rules a row may be given. Only an action that can loosen offers Ask and Allow.
fn choices(can_loosen: bool) -> &'static [Choice] {
    const ALL: [Choice; 4] = [
        ("None", None),
        ("Refuse", Some("refuse")),
        ("Ask", Some("ask")),
        ("Allow", Some("allow")),
    ];
    if can_loosen { &ALL } else { &ALL[..2] }
}

fn rule_dropdown(row: &PermissionRuleRow, callback: ChangeRule) -> impl IntoElement + use<> {
    let action = row.action.clone();
    let can_loosen = row.can_loosen;
    let rule = row.rule;
    let current = choices(true)
        .iter()
        .find(|(_, value)| *value == rule)
        .map_or("None", |(label, _)| label);
    Button::new(ElementId::Name(format!("rule-{action}").into()))
        .outline()
        .w(px(RULE_WIDTH))
        .dropdown_caret(true)
        .label(current)
        .accessibility_label(format!("Rule for {action}: {current}"))
        .tab_stop(true)
        .dropdown_menu(move |mut menu, _, _| {
            for &(label, value) in choices(can_loosen) {
                let callback = Rc::clone(&callback);
                let action = action.clone();
                menu =
                    menu.item(PopupMenuItem::new(label).checked(value == rule).on_click(
                        move |_, window, cx| callback(action.clone(), value, window, cx),
                    ));
            }
            menu
        })
}

fn table_row(cells: [gpui_kit::AnyElement; 3]) -> gpui_kit::Div {
    let [action, risk, rule] = cells;
    h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .px(px(12.0))
        .py(px(6.0))
        .gap(px(8.0))
        .child(div().flex_1().min_w_0().child(action))
        .child(div().w(px(RISK_WIDTH)).flex_shrink_0().child(risk))
        .child(div().w(px(RULE_WIDTH)).flex_shrink_0().child(rule))
}

fn heading(text: &'static str) -> gpui_kit::AnyElement {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
        .into_any_element()
}

pub fn render_permission_rules(
    rows: &[PermissionRuleRow],
    callback: ChangeRule,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut table = v_flex()
        .id("permission-rules")
        .w_full()
        .text_size(px(TYPE_DENSE_SIZE))
        .border_1()
        .border_color(theme.border)
        .rounded(px(RADIUS_CARD))
        .overflow_hidden()
        .child(
            table_row([heading("Action"), heading("Risk class"), heading("Rule")])
                .bg(theme.secondary)
                .text_color(theme.muted_foreground),
        );
    for row in rows {
        table = table.child(
            table_row([
                div()
                    .font_family(theme.mono_font_family.clone())
                    .child(escape_str(&row.action))
                    .into_any_element(),
                div()
                    .text_color(theme.muted_foreground)
                    .child(row.risk)
                    .into_any_element(),
                rule_dropdown(row, Rc::clone(&callback)).into_any_element(),
            ])
            .border_t_1()
            .border_color(theme.border),
        );
    }
    table
}

#[cfg(test)]
mod tests {
    use super::choices;

    #[test]
    fn only_an_action_that_can_loosen_offers_ask_and_allow() {
        let labels = |can_loosen| -> Vec<&str> {
            choices(can_loosen)
                .iter()
                .map(|(label, _)| *label)
                .collect()
        };
        assert_eq!(labels(true), ["None", "Refuse", "Ask", "Allow"]);
        assert_eq!(labels(false), ["None", "Refuse"]);
    }
}
