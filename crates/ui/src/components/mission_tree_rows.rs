//! Pure row helpers for `MissionTree`: labels and the content of one command row. A command's
//! state is shown by an icon and a word, never by colour alone.

use gpui_kit::{
    AnyElement, IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex},
    div, px, relative,
};

use crate::{
    components::mission_tree_model::{MissionCommand, MissionRow},
    tokens::{ICON_SMALL, SPACE_1, SPACE_3, TYPE_DENSE_SIZE},
};

/// The text shown for a command: its name and type, or only the type when it has no name.
fn display_text(command: &MissionCommand) -> String {
    if command.name.is_empty() {
        command.type_name.clone()
    } else {
        format!("{} ({})", command.name, command.type_name)
    }
}

/// The accessible name of a row, with the state in words.
pub(super) fn row_label(command: &MissionCommand, row: &MissionRow) -> String {
    let mut parts = vec![display_text(command)];
    if row.branch {
        parts.push(if row.expanded {
            "branch, expanded".to_owned()
        } else {
            "branch, collapsed".to_owned()
        });
    }
    if command.running {
        parts.push("running".to_owned());
    }
    if let Some(message) = &command.error {
        parts.push(format!("error: {message}"));
    }
    parts.join(", ")
}

/// Content of a command row: disclosure arrow for a branch, the text, and the running or error
/// icon with its word.
pub(super) fn row_content(command: &MissionCommand, row: &MissionRow, theme: &Theme) -> AnyElement {
    let indent = px(SPACE_3 * row.depth as f32);
    let mut line = h_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .pl(indent)
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground);
    if row.branch {
        let disclosure = if row.expanded {
            LucideIcon::ChevronDown
        } else {
            LucideIcon::ChevronRight
        };
        line = line.child(
            Icon::new(disclosure)
                .with_size(px(ICON_SMALL))
                .text_color(theme.foreground),
        );
    }
    line = line.child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(if command.name.is_empty() {
                command.type_name.clone()
            } else {
                command.name.clone()
            }),
    );
    if !command.name.is_empty() {
        line = line.child(
            div()
                .flex_none()
                .max_w(relative(0.5))
                .min_w_0()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(command.type_name.clone()),
        );
    }
    if command.running {
        line = line.child(status_word(LucideIcon::Activity, "Running", theme));
    }
    if command.error.is_some() {
        line = line.child(status_word(LucideIcon::CircleX, "Error", theme));
    }
    line.into_any_element()
}

/// An icon with its word, shown at the end of a row.
fn status_word(icon: LucideIcon, word: &'static str, theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .gap(px(SPACE_1))
        .child(
            Icon::new(icon)
                .with_size(px(ICON_SMALL))
                .text_color(theme.foreground),
        )
        .child(word)
}

#[cfg(test)]
mod tests {
    use super::row_label;
    use crate::components::mission_tree_model::{MissionCommand, MissionRow};

    fn plain_row() -> MissionRow {
        MissionRow {
            path: vec![0],
            depth: 0,
            branch: false,
            expanded: false,
        }
    }

    #[test]
    fn label_names_the_running_step_and_the_error_in_words() {
        let command = MissionCommand::new("Report", "Rep1", "Output")
            .mark_running()
            .with_error("File is locked");
        assert_eq!(
            row_label(&command, &plain_row()),
            "Rep1 (Report), running, error: File is locked"
        );
    }

    #[test]
    fn label_says_whether_a_branch_is_open() {
        let command = MissionCommand::new("Target", "", "Targeting").branch(Vec::new());
        let open = MissionRow {
            branch: true,
            expanded: true,
            ..plain_row()
        };
        assert_eq!(row_label(&command, &open), "Target, branch, expanded");
        let shut = MissionRow {
            expanded: false,
            ..open
        };
        assert_eq!(row_label(&command, &shut), "Target, branch, collapsed");
    }
}
