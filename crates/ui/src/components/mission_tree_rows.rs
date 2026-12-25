//! Pure row helpers for `MissionTree`: labels and the content of one command row. A command's
//! state is shown by a word, never by colour alone.

use std::rc::Rc;

use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Role, SharedString,
    Size, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::ActiveTheme as _, div, px, size,
};

use crate::{
    components::{
        mission_tree::MissionTree,
        mission_tree_model::{BlockEnd, MissionCommand, MissionRow, blocks_ending_at},
        outline_row::{RowParts, outline_row_content},
    },
    icons::Glyph,
    kit::row_height,
};

/// Space left of a top-level command, and the step for each level inside a block.
const PAD: f32 = 10.0;
const STEP: f32 = 16.0;

/// GMAT's quoted label of a command, such as `Propagate 'Coast' Prop(Sat);`, if it has one.
fn quoted_label(script: &str) -> Option<&str> {
    let text = script.trim_start();
    let word_end = text.find(char::is_whitespace)?;
    let rest = text[word_end..].trim_start().strip_prefix('\'')?;
    let label = &rest[..rest.find('\'')?];
    (!label.trim().is_empty()).then_some(label)
}

/// The words a command goes by: GMAT's label, or else its object name. Empty when it has
/// neither.
fn command_name(command: &MissionCommand) -> &str {
    match quoted_label(&command.script_text) {
        Some(label) => label,
        None if command.name == command.type_name => "",
        None => &command.name,
    }
}

/// The text shown for a command: its name and type, or only the type when it has no name.
fn display_text(command: &MissionCommand) -> String {
    let name = command_name(command);
    if name.is_empty() {
        command.type_name.clone()
    } else {
        format!("{name} ({})", command.type_name)
    }
}

/// The words the mission tree shows for a command: GMAT's quoted label, or else its object name,
/// or else its type.
pub fn command_label(type_name: &str, name: Option<&str>, script: &str) -> String {
    quoted_label(script)
        .or(name.filter(|name| !name.is_empty() && *name != type_name))
        .unwrap_or(type_name)
        .to_owned()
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

/// The sidebar icon of a command type.
fn command_glyph(type_name: &str) -> Glyph {
    match type_name {
        "Target" | "Optimize" => Glyph::Target,
        "Vary" => Glyph::Vary,
        "Maneuver" | "BeginFiniteBurn" | "EndFiniteBurn" => Glyph::Flame,
        "Achieve" | "Minimize" | "NonlinearConstraint" => Glyph::Flag,
        "EndTarget" | "EndOptimize" | "EndIf" | "EndWhile" | "EndFor" => Glyph::End,
        "Report" => Glyph::File,
        "If" | "For" | "While" => Glyph::List,
        _ => Glyph::Prop,
    }
}

impl MissionTree {
    /// The `End` lines under row `ix`. A search or a filter lists only its matches.
    pub(super) fn ends_under(&self, ix: usize) -> Vec<BlockEnd> {
        if !self.query.trim().is_empty() || self.filter.is_some() {
            return Vec::new();
        }
        blocks_ending_at(&self.commands, &self.rows, ix)
    }

    /// The whole height of the list and the size of each item, with rows `row` high. A row's
    /// item also holds the `End` lines under it.
    pub(super) fn item_sizes(&self, row: f32) -> (f32, Rc<Vec<Size<Pixels>>>) {
        let heights: Vec<f32> = (0..self.rows.len())
            .map(|ix| (1 + self.ends_under(ix).len()) as f32 * row)
            .collect();
        let full = heights.iter().sum();
        let sizes = heights.into_iter().map(|height| size(px(0.0), px(height)));
        (full, Rc::new(sizes.collect()))
    }
}

/// How a command row is drawn besides its command: the search text to mark, and the hover group
/// that shows the chevron of an open block, or `None` when the chevron always shows.
pub(super) struct RowLook<'a> {
    pub(super) query: &'a str,
    pub(super) hover_group: Option<SharedString>,
}

/// The `End` line of a block, at the block's indent. It takes no pointer and no keyboard.
pub(super) fn end_row(index: usize, end: &BlockEnd, cx: &App) -> impl IntoElement + use<> {
    let mut parts = RowParts::new(PAD + STEP * end.depth as f32, end.name.clone());
    parts.glyph = Some((Glyph::End, None));
    parts.meta = Some(end.name.clone().into());
    div()
        .id(format!("mission-end-{index}-{}", end.depth))
        .test_support()
        .role(Role::TreeItem)
        .aria_label(format!("{}, closes the block", end.name))
        .w_full()
        .h(px(row_height(cx)))
        .flex_none()
        .flex()
        .items_center()
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .child(outline_row_content(parts, cx))
}

/// The hover group that hides a row's chevron until the pointer is on it. A closed block has
/// none, so its chevron stays and it does not read as a command with nothing inside.
fn chevron_group(row: &MissionRow, group: Option<SharedString>) -> Option<SharedString> {
    group.filter(|_| row.expanded)
}

/// Content of a command row: disclosure arrow for a branch, its icon and name, and the type or
/// the running or error word at the right.
pub(super) fn row_content(
    command: &MissionCommand,
    row: &MissionRow,
    look: RowLook<'_>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let name = command_name(command);
    let label = if name.is_empty() {
        command.type_name.clone()
    } else {
        name.to_owned()
    };
    let mut parts = RowParts::new(PAD + STEP * row.depth as f32, label);
    parts.chevron = row.branch.then_some(row.expanded);
    parts.gutter_chevron = true;
    parts.chevron_on_hover = chevron_group(row, look.hover_group);
    parts.query = look.query.to_owned();
    let color = if command.error.is_some() {
        Some(theme.danger)
    } else if command.running {
        Some(theme.primary)
    } else {
        None
    };
    parts.glyph = Some((command_glyph(&command.type_name), color));
    parts.color = color;
    parts.meta = Some(if command.error.is_some() {
        "Error".into()
    } else if command.running {
        "running".into()
    } else {
        command.type_name.clone().into()
    });
    outline_row_content(parts, cx)
}

#[cfg(test)]
mod tests {
    use super::{chevron_group, row_label};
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
    fn a_closed_block_keeps_its_chevron() {
        let closed = MissionRow {
            branch: true,
            ..plain_row()
        };
        let open = MissionRow {
            expanded: true,
            ..closed.clone()
        };
        assert_eq!(chevron_group(&closed, Some("row".into())), None);
        assert_eq!(chevron_group(&open, Some("row".into())), Some("row".into()));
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

    #[test]
    fn a_quoted_gmat_label_names_the_command() {
        let command = MissionCommand::new("Propagate", "Prop", "Physics")
            .with_script("Propagate 'Coast to apoapsis' Prop(Sat) {Sat.Apoapsis};");
        assert_eq!(
            row_label(&command, &plain_row()),
            "Coast to apoapsis (Propagate)"
        );
        let text_value = MissionCommand::new("Assignment", "Assignment", "Equation")
            .with_script("x = 'not a label';");
        assert_eq!(row_label(&text_value, &plain_row()), "Assignment");
    }
}
