//! Background work and plain helpers for the mission tree and command panel. Every read and write
//! goes through the `sequence.*` actions of app-core, run as the user, with the digest from
//! `sequence.list`. The reads and writes run off the interface thread and return plain values.
//! The helpers here work out where a command goes and what its new text is.

use std::collections::{BTreeMap, BTreeSet};

use crate::resource_ops::ResourceRecord;
use app_core::actions::{ActionOutput, ActionSession};
use serde_json::{Value, json};
use ui::components::MissionCommand;

/// Message for a place the script cannot express: the first command of a block has no line above
/// it inside the block, and `sequence.insert` and `sequence.move` only take a line to go after.
pub(crate) const BLOCK_START_REFUSAL: &str = "A command at the start of a block cannot be moved or inserted above it here. Move or insert it after the line above, or edit the script.";

/// Message for a path that no longer names a command, such as after a reload.
const NOT_IN_SEQUENCE: &str = "The command is no longer in the mission. Reload and try again.";

/// Message for a command whose text the list cut short. Editing it would lose the rest.
pub(crate) const CUT_REFUSAL: &str =
    "This command is too long to edit here. Edit it in the script.";

/// Notice for a command that shares its line with another. `sequence.set` refuses such a command,
/// so the tree and the panel show it read only and say why.
pub(crate) const SHARED_LINE_NOTICE: &str = "This command shares its line with another command, so it is read only here. Edit the script directly.";

/// Message for a block command, whose body the tree and panel do not edit.
pub(crate) const BLOCK_EDIT_REFUSAL: &str =
    "A block command cannot be changed here. Edit it in the script.";

/// Action error messages keyed by the tree path of the command they belong to.
pub(crate) type PathErrors = BTreeMap<Vec<usize>, String>;

/// One command from `sequence.list`, with its body. The fields match the action's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListedCommand {
    pub(crate) kind: String,
    pub(crate) name: Option<String>,
    pub(crate) text: String,
    pub(crate) text_cut: bool,
    pub(crate) line: usize,
    pub(crate) end_line: usize,
    pub(crate) children: Vec<ListedCommand>,
}

/// The whole answer of `sequence.list`: the digest and the top-level commands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) digest: String,
    pub(crate) commands: Vec<ListedCommand>,
}

/// Where a command goes: at the top of the sequence, or after the command that starts on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Top,
    After(usize),
}

impl Place {
    /// The `after_line` value that `sequence.insert` and `sequence.move` take.
    fn after_line(self) -> Option<usize> {
        match self {
            Self::Top => None,
            Self::After(line) => Some(line),
        }
    }
}

/// One write to the mission sequence. Each maps to one `sequence.*` action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SeqWrite {
    Insert { place: Place, text: String },
    Set { line: usize, text: String },
    Move { line: usize, place: Place },
    Remove { line: usize },
}

impl SeqWrite {
    /// The action name and its arguments, with the digest of the listing the write was planned on.
    fn request(&self, path: &str, digest: &str) -> (&'static str, Value) {
        match self {
            Self::Insert { place, text } => (
                "sequence.insert",
                json!({
                    "path": path,
                    "digest": digest,
                    "after_line": place.after_line(),
                    "text": text,
                }),
            ),
            Self::Set { line, text } => (
                "sequence.set",
                json!({ "path": path, "digest": digest, "line": line, "text": text }),
            ),
            Self::Move { line, place } => (
                "sequence.move",
                json!({
                    "path": path,
                    "digest": digest,
                    "line": line,
                    "after_line": place.after_line(),
                }),
            ),
            Self::Remove { line } => (
                "sequence.remove",
                json!({ "path": path, "digest": digest, "line": line }),
            ),
        }
    }
}

/// Reads the mission sequence with `sequence.list`.
pub(crate) fn fetch_listing(session: &ActionSession, path: &str) -> Result<Listing, String> {
    let output = session
        .run_as_user("sequence.list", json!({ "path": path }))
        .map_err(|err| err.to_string())?;
    let ActionOutput::SequenceList(list) = output else {
        return Err("The mission commands could not be read: unexpected reply.".to_string());
    };
    let value = serde_json::to_value(&list)
        .map_err(|err| format!("The mission commands could not be read. {err}"))?;
    parse_listing(&value)
        .ok_or_else(|| "The mission commands could not be read: unexpected reply.".to_string())
}

/// Runs one write with the digest it was planned on. The message is the action's own.
pub(crate) fn run_write(
    session: &ActionSession,
    path: &str,
    digest: &str,
    write: &SeqWrite,
) -> Result<(), String> {
    let (action, args) = write.request(path, digest);
    session
        .run_as_user(action, args)
        .map(|_| ())
        .map_err(|err| err.to_string())
}

pub(crate) fn parse_listing(value: &Value) -> Option<Listing> {
    Some(Listing {
        digest: value["digest"].as_str()?.to_owned(),
        commands: value["commands"]
            .as_array()?
            .iter()
            .map(parse_command)
            .collect::<Option<Vec<_>>>()?,
    })
}

fn parse_command(value: &Value) -> Option<ListedCommand> {
    Some(ListedCommand {
        kind: value["kind"].as_str()?.to_owned(),
        name: value["name"].as_str().map(str::to_owned),
        text: value["text"].as_str()?.to_owned(),
        text_cut: value["text_cut"].as_bool().unwrap_or(false),
        line: usize::try_from(value["line"].as_u64()?).ok()?,
        end_line: usize::try_from(value["end_line"].as_u64()?).ok()?,
        children: value["children"]
            .as_array()?
            .iter()
            .map(parse_command)
            .collect::<Option<Vec<_>>>()?,
    })
}

/// True for a command that opens a block, such as `If` or `Target`. Its body spans lines.
pub(crate) fn is_block(command: &ListedCommand) -> bool {
    command.end_line > command.line || !command.children.is_empty()
}

/// The command at a tree path: the child index at each level, from the top of the sequence down.
pub(crate) fn listed_at<'a>(
    commands: &'a [ListedCommand],
    path: &[usize],
) -> Option<&'a ListedCommand> {
    let (first, rest) = path.split_first()?;
    let mut current = commands.get(*first)?;
    for index in rest {
        current = current.children.get(*index)?;
    }
    Some(current)
}

/// The list the command at `path` sits in: the top of the sequence, or its parent's body.
fn parent_list<'a>(commands: &'a [ListedCommand], path: &[usize]) -> Option<&'a [ListedCommand]> {
    match path.split_last()? {
        (_, []) => Some(commands),
        (_, parent) => listed_at(commands, parent).map(|node| node.children.as_slice()),
    }
}

fn index_of(path: &[usize]) -> Result<usize, String> {
    path.last()
        .copied()
        .ok_or_else(|| NOT_IN_SEQUENCE.to_string())
}

/// The place after the whole sequence, for an append.
pub(crate) fn append_place(commands: &[ListedCommand]) -> Place {
    commands
        .last()
        .map_or(Place::Top, |last| Place::After(last.line))
}

/// The place after the command at `path`.
pub(crate) fn after_place(commands: &[ListedCommand], path: &[usize]) -> Result<Place, String> {
    let node = listed_at(commands, path).ok_or_else(|| NOT_IN_SEQUENCE.to_string())?;
    Ok(Place::After(node.line))
}

/// The place just before the command at `path`: after the sibling above it, or the top.
pub(crate) fn before_place(commands: &[ListedCommand], path: &[usize]) -> Result<Place, String> {
    let index = index_of(path)?;
    if index == 0 {
        return if path.len() == 1 {
            Ok(Place::Top)
        } else {
            Err(BLOCK_START_REFUSAL.to_string())
        };
    }
    let siblings = parent_list(commands, path).ok_or_else(|| NOT_IN_SEQUENCE.to_string())?;
    let above = siblings
        .get(index - 1)
        .ok_or_else(|| NOT_IN_SEQUENCE.to_string())?;
    Ok(Place::After(above.line))
}

/// The place for moving the command at `path` one step. `None` means it is already at that end.
pub(crate) fn move_place(
    commands: &[ListedCommand],
    path: &[usize],
    up: bool,
) -> Result<Option<Place>, String> {
    let index = index_of(path)?;
    let siblings = parent_list(commands, path).ok_or_else(|| NOT_IN_SEQUENCE.to_string())?;
    if !up {
        return Ok(siblings.get(index + 1).map(|next| Place::After(next.line)));
    }
    match index {
        0 => Ok(None),
        1 if path.len() == 1 => Ok(Some(Place::Top)),
        1 => Err(BLOCK_START_REFUSAL.to_string()),
        _ => {
            let target = siblings
                .get(index - 2)
                .ok_or_else(|| NOT_IN_SEQUENCE.to_string())?;
            Ok(Some(Place::After(target.line)))
        }
    }
}

/// The write that replaces a command's whole text. Refused for a cut text or a block.
pub(crate) fn edit_write(command: &ListedCommand, new_text: &str) -> Result<SeqWrite, String> {
    if command.text_cut {
        return Err(CUT_REFUSAL.to_string());
    }
    if is_block(command) {
        return Err(BLOCK_EDIT_REFUSAL.to_string());
    }
    Ok(SeqWrite::Set {
        line: command.line,
        text: new_text.to_owned(),
    })
}

/// The write that renames a command: its name, as the text shows it, is replaced by `new_name`.
pub(crate) fn rename_write(command: &ListedCommand, new_name: &str) -> Result<SeqWrite, String> {
    let old = command
        .name
        .as_deref()
        .ok_or_else(|| "This command has no name to change.".to_string())?;
    let text = renamed_text(&command.text, old, new_name).ok_or_else(|| {
        "The name is not in the command text. Edit the command in the script.".to_string()
    })?;
    edit_write(command, &text)
}

/// The command text with the first whole-word `old` replaced by `new`. `None` when `old` is not
/// in the text as a whole word.
pub(crate) fn renamed_text(text: &str, old: &str, new: &str) -> Option<String> {
    if old.is_empty() {
        return None;
    }
    let trimmed = text.trim_start();
    let kind_end = trimmed.find(char::is_whitespace)?;
    let kind = &trimmed[..kind_end];
    let rest = trimmed[kind_end..].trim_start();
    let offset = text.len() - rest.len();
    let start = if rest.starts_with('\'') {
        let quoted = rest.strip_prefix('\'')?;
        if !quoted.starts_with(old) || quoted.as_bytes().get(old.len()) != Some(&b'\'') {
            return None;
        }
        offset + 1
    } else if kind == "Propagate"
        && rest.starts_with(old)
        && rest.as_bytes().get(old.len()) == Some(&b'(')
    {
        offset
    } else {
        return None;
    };
    Some(format!(
        "{}{}{}",
        &text[..start],
        new,
        &text[start + old.len()..]
    ))
}

/// The tree rows for the listing. An action error is shown on the row it belongs to.
pub(crate) fn tree_commands(
    commands: &[ListedCommand],
    errors: &PathErrors,
) -> Vec<MissionCommand> {
    let mut path = Vec::new();
    let shared = shared_start_lines(commands);
    commands
        .iter()
        .enumerate()
        .map(|(index, command)| {
            path.push(index);
            let item = tree_command(command, &mut path, errors, &shared);
            path.pop();
            item
        })
        .collect()
}

fn collect_lines(
    commands: &[ListedCommand],
    lines: &mut BTreeSet<usize>,
    shared: &mut BTreeSet<usize>,
) {
    for command in commands {
        if !lines.insert(command.line) {
            shared.insert(command.line);
        }
        collect_lines(&command.children, lines, shared);
    }
}

pub(crate) fn shared_start_lines(commands: &[ListedCommand]) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    let mut shared = BTreeSet::new();
    collect_lines(commands, &mut lines, &mut shared);
    shared
}

/// The notice for the command at `path` when it is read only because its line is shared, or
/// `None` when the command can be edited (or the path names nothing).
pub(crate) fn read_only_reason(commands: &[ListedCommand], path: &[usize]) -> Option<&'static str> {
    let command = listed_at(commands, path)?;
    shared_start_lines(commands)
        .contains(&command.line)
        .then_some(SHARED_LINE_NOTICE)
}

fn tree_command(
    command: &ListedCommand,
    path: &mut Vec<usize>,
    errors: &PathErrors,
    shared: &BTreeSet<usize>,
) -> MissionCommand {
    let name = command.name.clone().unwrap_or_else(|| command.kind.clone());
    let mut item = MissionCommand::new(command.kind.clone(), name, category_of(&command.kind))
        .with_script(command.text.clone());
    item.can_rename = !shared.contains(&command.line)
        && command
            .name
            .as_ref()
            .is_some_and(|old| renamed_text(&command.text, old, old).is_some())
        && !command.text_cut
        && !is_block(command);
    if let Some(message) = errors.get(path.as_slice()) {
        item = item.with_error(message.clone());
    }
    let children: Vec<MissionCommand> = command
        .children
        .iter()
        .enumerate()
        .map(|(index, child)| {
            path.push(index);
            let node = tree_command(child, path, errors, shared);
            path.pop();
            node
        })
        .collect();
    if is_block(command) {
        item = item.branch(children);
    }
    item
}

/// The group a command type is listed under in the tree's category filter. These are the app's
/// own groups for the designed command types. Any other type is `Other`.
pub(crate) fn category_of(kind: &str) -> &'static str {
    match kind {
        "Propagate" => "Propagation",
        "Maneuver" | "BeginFiniteBurn" | "EndFiniteBurn" => "Maneuver",
        "Target" | "Vary" | "Achieve" | "Optimize" | "Minimize" | "NonlinearConstraint" => {
            "Targeting"
        }
        "If" | "For" | "While" => "Control",
        "Assignment" | "Toggle" => "Assignment",
        "Report" => "Output",
        _ => "Other",
    }
}

/// The command types the tree's add menu offers.
pub(crate) fn addable_command_types(resources: &[ResourceRecord]) -> Vec<String> {
    [
        "Propagate",
        "Maneuver",
        "Report",
        "Toggle",
        "If",
        "For",
        "While",
    ]
    .into_iter()
    .filter(|kind| command_template(kind, resources).is_some())
    .map(str::to_string)
    .collect()
}

fn first_resource<'a>(resources: &'a [ResourceRecord], kind: &str) -> Option<&'a str> {
    resources
        .iter()
        .find(|record| record.type_name == kind)
        .map(|record| record.name.as_str())
}

/// A complete statement or balanced block using resources already in the mission.
pub(crate) fn command_template(type_name: &str, resources: &[ResourceRecord]) -> Option<String> {
    let spacecraft = first_resource(resources, "Spacecraft");
    match type_name {
        "Propagate" => Some(format!(
            "Propagate {}({}) {{{}.ElapsedSecs = 60}};",
            first_resource(resources, "Propagator")?,
            spacecraft?,
            spacecraft?
        )),
        "Maneuver" => Some(format!(
            "Maneuver {}({});",
            first_resource(resources, "ImpulsiveBurn")?,
            spacecraft?
        )),
        "Report" => Some(format!(
            "Report {} {}.ElapsedSecs;",
            first_resource(resources, "ReportFile")?,
            spacecraft?
        )),
        "Toggle" => Some(format!(
            "Toggle {} On;",
            first_resource(resources, "OrbitView")?
        )),
        "If" => Some(format!("If {}.ElapsedSecs > 0;\nEndIf;", spacecraft?)),
        "For" => Some(format!(
            "For {} = 1:1:2;\nEndFor;",
            first_resource(resources, "Variable")?
        )),
        "While" => Some(format!(
            "While {}.ElapsedSecs < 60;\nEndWhile;",
            spacecraft?
        )),
        _ => None,
    }
}
