//! Permissions section of the Settings dialog: the saved rule for each action.
//!
//! A render function only. It takes the rows, the rules file problem and a callback,
//! holds no state and reads no file.

use gpui_kit::{
    IntoElement, ParentElement, Styled,
    component::{Theme, v_flex},
    div, px,
};

use crate::components::{
    ChangeRule, PermissionRuleRow, render_permission_rules, safe_text::escape_str,
};
use crate::tokens::{SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

/// Renders the Permissions section: a short explanation, the saved rules and, when the
/// rules file could not be used, a warning in red.
///
/// `problem` is text from the rules file, so it is escaped before it is drawn.
pub fn render_settings_permissions(
    rows: &[PermissionRuleRow],
    problem: Option<&str>,
    on_change: ChangeRule,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut section = v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_2));
    if let Some(text) = problem {
        section = section.child(rules_problem_line(text, theme));
    }
    section = section.child(explanation(rows, theme));
    if !rows.is_empty() {
        section = section.child(render_permission_rules(rows, on_change, theme));
    }
    section
}

/// The plain text under the heading. Says what a saved rule is, and what the empty case means.
fn explanation(rows: &[PermissionRuleRow], theme: &Theme) -> impl IntoElement + use<> {
    let text = if has_saved_rule(rows) {
        "A saved rule sets how an action runs each time, so the app does not ask again. \
         Clear removes the saved rule."
    } else {
        "No saved rules yet. A saved rule sets how an action runs each time, so the app does \
         not ask again."
    };
    v_flex().w_full().gap(px(SPACE_1)).child(
        div()
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(text),
    )
}

/// The warning shown when the saved rules file could not be used.
fn rules_problem_line(text: &str, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .w_full()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.danger)
        .child(escape_str(text))
}

/// True when at least one action has a rule saved. A row with no rule is "Clear".
fn has_saved_rule(rows: &[PermissionRuleRow]) -> bool {
    rows.iter().any(|row| row.rule.is_some())
}

#[cfg(test)]
mod tests {
    use super::{escape_str, has_saved_rule};
    use crate::components::PermissionRuleRow;

    fn row(action: &str, rule: Option<&'static str>) -> PermissionRuleRow {
        PermissionRuleRow {
            action: action.to_owned(),
            rule,
            can_loosen: true,
        }
    }

    #[test]
    fn no_rows_means_no_saved_rule() {
        assert!(!has_saved_rule(&[]));
    }

    #[test]
    fn rows_without_a_rule_show_the_empty_state() {
        let rows = [row("Run mission", None), row("Edit script", None)];
        assert!(!has_saved_rule(&rows));
    }

    #[test]
    fn one_saved_rule_hides_the_empty_state() {
        let rows = [row("Run mission", None), row("Edit script", Some("allow"))];
        assert!(has_saved_rule(&rows));
    }

    #[test]
    fn problem_text_loses_hidden_and_direction_characters() {
        let shown = escape_str("bad\u{202E}rules");
        assert!(!shown.contains('\u{202E}'));
        assert!(shown.starts_with("bad"));
    }
}
