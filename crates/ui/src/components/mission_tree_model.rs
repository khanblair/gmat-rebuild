//! Model of the mission tree: nested commands, visible rows, search, the category filter and the
//! name rule for commands. Nothing here draws. `mission_tree.rs` renders these rows.

use std::collections::BTreeSet;

/// Longest command name the tree accepts, in characters.
pub const MAX_COMMAND_NAME_CHARS: usize = 80;

/// One command in the mission sequence, as the caller gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCommand {
    /// GMAT's command type, such as `Propagate`.
    pub type_name: String,
    /// The command's label in the tree.
    pub name: String,
    /// GMAT's filter group, such as `Physics`. The category filter uses it.
    pub category: String,
    /// The script text of the command. Search looks at it too.
    pub script_text: String,
    /// Whether this command has a distinct name in its script text.
    pub can_rename: bool,
    /// The engine's problem with this command, if it has one.
    pub error: Option<String>,
    /// True for the command the run is on now.
    pub running: bool,
    /// True for a command that holds other commands, such as `If`, `While`, `Target`.
    pub is_branch: bool,
    /// The commands inside a branch. Empty for other commands.
    pub children: Vec<MissionCommand>,
    /// Command types the add menu offers only for a place inside this branch, such as `Vary` in a
    /// `Target`. Empty for other commands.
    pub solver_types: Vec<String>,
}

impl MissionCommand {
    /// A plain command with no script text, error or children.
    pub fn new(
        type_name: impl Into<String>,
        name: impl Into<String>,
        category: impl Into<String>,
    ) -> Self {
        Self {
            type_name: type_name.into(),
            name: name.into(),
            category: category.into(),
            script_text: String::new(),
            can_rename: true,
            error: None,
            running: false,
            is_branch: false,
            children: Vec::new(),
            solver_types: Vec::new(),
        }
    }

    /// Sets the command types the add menu offers inside this branch.
    pub fn with_solver_types(mut self, types: Vec<String>) -> Self {
        self.solver_types = types;
        self
    }

    /// Sets the script text.
    pub fn with_script(mut self, text: impl Into<String>) -> Self {
        self.script_text = text.into();
        self
    }

    /// Marks the command as having an error.
    pub fn with_error(mut self, message: impl Into<String>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// Marks the command as the step the run is on.
    pub fn mark_running(mut self) -> Self {
        self.running = true;
        self
    }

    /// Makes the command a branch that holds `children`.
    pub fn branch(mut self, children: Vec<MissionCommand>) -> Self {
        self.is_branch = true;
        self.children = children;
        self
    }

    /// True when the name, the type or the script contains `lowered_query`.
    /// The caller lowercases the query.
    fn matches(&self, lowered_query: &str) -> bool {
        self.name.to_lowercase().contains(lowered_query)
            || self.type_name.to_lowercase().contains(lowered_query)
            || self.script_text.to_lowercase().contains(lowered_query)
    }

    /// True when no category filter is set, or this command is in the filtered category.
    fn in_category(&self, filter: Option<&str>) -> bool {
        filter.is_none_or(|category| self.category == category)
    }
}

/// One visible line of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionRow {
    /// The child index at each level, from the top of the sequence down to this command.
    pub path: Vec<usize>,
    /// How deep the command is. Top-level commands are at depth 0.
    pub depth: usize,
    /// True for a branch command.
    pub branch: bool,
    /// For a branch: whether its children are listed below it. Always false for other commands.
    pub expanded: bool,
}

/// Where a new command goes: at the end of the sequence, or beside the command at `path`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddPlace {
    Append,
    InsertBefore(Vec<usize>),
    InsertAfter(Vec<usize>),
}

/// What the tree tells its caller. The caller changes the script; the tree changes only when the
/// caller sets new commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissionTreeEvent {
    /// A command was selected by the keyboard or the mouse.
    Select { path: Vec<usize> },
    /// The row was clicked, or Space was pressed on it: the user asks to see the command.
    Activate { path: Vec<usize> },
    /// A new command of `type_name` goes at the end of the sequence.
    Append { type_name: String },
    /// A new command of `type_name` goes before the command at `path`.
    InsertBefore { path: Vec<usize>, type_name: String },
    /// A new command of `type_name` goes after the command at `path`.
    InsertAfter { path: Vec<usize>, type_name: String },
    /// Rename the command at `path`. `new_name` already passed [`check_command_name`].
    Rename { path: Vec<usize>, new_name: String },
    /// The user confirmed deleting the command at `path`.
    Delete { path: Vec<usize> },
    /// The user asked to move the command at `path` one place up (`up`) or down among its siblings.
    Move { path: Vec<usize>, up: bool },
    /// The user asked for the summary of the command at `path`.
    Summary { path: Vec<usize> },
}

/// Why a command name is refused. The message is shown next to the edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandNameError {
    Empty,
    LineBreak,
    TooLong,
}

impl CommandNameError {
    pub fn message(self) -> &'static str {
        match self {
            CommandNameError::Empty => "A name is needed.",
            CommandNameError::LineBreak => "A name must be on one line.",
            CommandNameError::TooLong => "Use 80 characters or fewer.",
        }
    }
}

/// Checks a candidate command name. Blanks at the ends are removed. A name with a line break is
/// refused, so the tree stays one line per command.
pub fn check_command_name(candidate: &str) -> Result<String, CommandNameError> {
    if candidate.contains(['\n', '\r']) {
        return Err(CommandNameError::LineBreak);
    }
    let name = candidate.trim();
    if name.is_empty() {
        return Err(CommandNameError::Empty);
    }
    if name.chars().count() > MAX_COMMAND_NAME_CHARS {
        return Err(CommandNameError::TooLong);
    }
    Ok(name.to_owned())
}

/// The search text and filter, with the collapse state, for one flattening pass.
struct View<'a> {
    collapsed: &'a BTreeSet<Vec<usize>>,
    lowered: String,
    filter: Option<&'a str>,
    /// True when a search or a category filter is set. Every branch with a match is then open.
    filtering: bool,
}

impl View<'_> {
    /// True when the command itself passes the search and the category filter.
    fn self_matches(&self, command: &MissionCommand) -> bool {
        command.in_category(self.filter)
            && (self.lowered.is_empty() || command.matches(&self.lowered))
    }

    /// True when the command, or something inside it, should be listed.
    fn shown(&self, command: &MissionCommand) -> bool {
        self.self_matches(command) || command.children.iter().any(|child| self.shown(child))
    }
}

/// Builds the visible rows, in order. A branch in `collapsed` shows only its own line. A search
/// or a category filter hides commands that match neither, keeps the branches that hold a match,
/// and opens every branch that is kept.
pub fn flatten_mission_rows(
    commands: &[MissionCommand],
    collapsed: &BTreeSet<Vec<usize>>,
    query: &str,
    filter: Option<&str>,
) -> Vec<MissionRow> {
    let lowered = query.trim().to_lowercase();
    let filtering = !lowered.is_empty() || filter.is_some();
    let view = View {
        collapsed,
        lowered,
        filter,
        filtering,
    };
    let mut rows = Vec::new();
    let mut path = Vec::new();
    push_rows(commands, &mut path, 0, &view, &mut rows);
    rows
}

fn push_rows(
    commands: &[MissionCommand],
    path: &mut Vec<usize>,
    depth: usize,
    view: &View,
    rows: &mut Vec<MissionRow>,
) {
    for (index, command) in commands.iter().enumerate() {
        if !view.shown(command) {
            continue;
        }
        path.push(index);
        let expanded = command.is_branch && (view.filtering || !view.collapsed.contains(path));
        rows.push(MissionRow {
            path: path.clone(),
            depth,
            branch: command.is_branch,
            expanded,
        });
        if expanded {
            push_rows(&command.children, path, depth + 1, view, rows);
        }
        path.pop();
    }
}

/// The `End` line that closes a block, drawn under the last row of that block. It is not a
/// command of its own: nothing selects, moves or deletes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockEnd {
    /// The depth of the block it closes.
    pub depth: usize,
    /// GMAT's word, such as `EndTarget`.
    pub name: String,
}

/// The blocks whose last visible row is `rows[index]`, the innermost first. A collapsed block
/// closes nothing, and its `End` line is hidden with its commands.
pub fn blocks_ending_at(
    commands: &[MissionCommand],
    rows: &[MissionRow],
    index: usize,
) -> Vec<BlockEnd> {
    let Some(row) = rows.get(index) else {
        return Vec::new();
    };
    let next = rows.get(index + 1).map(|next| next.path.as_slice());
    let own = if row.expanded {
        row.path.len()
    } else {
        row.path.len() - 1
    };
    (1..=own)
        .rev()
        .map(|length| &row.path[..length])
        .take_while(|block| !next.is_some_and(|next| next.starts_with(block)))
        .filter_map(|block| {
            let command = command_at(commands, block)?;
            let kind = command.type_name.as_str();
            Some(BlockEnd {
                depth: block.len() - 1,
                name: format!("End{}", kind.strip_prefix("Begin").unwrap_or(kind)),
            })
        })
        .collect()
}

/// The command types the add menu offers for a place. `common` is offered everywhere. A place
/// inside a branch also gets that branch's solver types. Append is always at the top level.
pub fn types_for_place(
    commands: &[MissionCommand],
    common: &[String],
    place: Option<&AddPlace>,
) -> Vec<String> {
    let mut types = common.to_vec();
    let path = match place {
        Some(AddPlace::InsertBefore(path) | AddPlace::InsertAfter(path)) => path,
        _ => return types,
    };
    let parent = path
        .split_last()
        .filter(|(_, rest)| !rest.is_empty())
        .and_then(|(_, parent_path)| command_at(commands, parent_path));
    if let Some(parent) = parent {
        types.extend(parent.solver_types.iter().cloned());
    }
    types
}

/// The command at `path`, if the path still leads to one.
pub fn command_at<'a>(
    commands: &'a [MissionCommand],
    path: &[usize],
) -> Option<&'a MissionCommand> {
    let (first, rest) = path.split_first()?;
    let command = commands.get(*first)?;
    if rest.is_empty() {
        Some(command)
    } else {
        command_at(&command.children, rest)
    }
}

/// The distinct categories, in the order they first appear in the sequence.
pub fn categories_of(commands: &[MissionCommand]) -> Vec<String> {
    let mut found = Vec::new();
    collect_categories(commands, &mut found);
    found
}

fn collect_categories(commands: &[MissionCommand], found: &mut Vec<String>) {
    for command in commands {
        if !found.contains(&command.category) {
            found.push(command.category.clone());
        }
        collect_categories(&command.children, found);
    }
}
