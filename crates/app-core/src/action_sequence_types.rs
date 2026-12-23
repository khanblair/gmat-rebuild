//! Argument and output types for the sequence actions: `sequence.list`,
//! `sequence.insert`, `sequence.set`, `sequence.move` and `sequence.remove`.

use serde::{Deserialize, Serialize};

/// Longest command text `sequence.list` returns, in characters. A longer text is cut.
pub const MAX_SEQUENCE_TEXT_CHARS: usize = 400;

/// Arguments of `sequence.list`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceListArgs {
    pub path: String,
}

/// Arguments of `sequence.insert`. The lines go after the command that starts on
/// `after_line`, or at the top of the sequence when `after_line` is null.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceInsertArgs {
    pub path: String,
    /// The digest that `sequence.list` returned. A changed file is refused.
    pub digest: String,
    #[serde(default)]
    pub after_line: Option<usize>,
    /// One or more whole commands, each ending with `;`.
    pub text: String,
}

/// Arguments of `sequence.set`. Replaces the text of the command on `line`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceSetArgs {
    pub path: String,
    pub digest: String,
    pub line: usize,
    /// One command of the same kind as the old one, ending with `;`.
    pub text: String,
}

/// Arguments of `sequence.move`. Moves the command on `line` after the command on
/// `after_line`, or to the top of the sequence when `after_line` is null.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceMoveArgs {
    pub path: String,
    pub digest: String,
    pub line: usize,
    #[serde(default)]
    pub after_line: Option<usize>,
}

/// Arguments of `sequence.remove`. Removes the command on `line` and its body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceRemoveArgs {
    pub path: String,
    pub digest: String,
    pub line: usize,
}

/// One command in a `sequence.list` answer, with its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceCommand {
    /// The first word, for example `Propagate`, `Assignment`, `If`, `Else` or `Target`.
    pub kind: String,
    /// The object, solver or propagator name, when the command has one.
    pub name: Option<String>,
    /// The command's text. For a branch, its opening line.
    pub text: String,
    /// True when `text` was cut to `MAX_SEQUENCE_TEXT_CHARS` characters.
    pub text_cut: bool,
    /// 1-based line of the command's first statement.
    pub line: usize,
    /// 1-based line of the command's last statement. Same as `line` unless a branch.
    pub end_line: usize,
    /// The commands in the body, in order.
    pub children: Vec<SequenceCommand>,
}

/// Result of `sequence.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceListOutput {
    pub path: String,
    pub digest: String,
    pub commands: Vec<SequenceCommand>,
}
