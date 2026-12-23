//! `results.command_summary`: the spacecraft state after each command of a finished run, one page
//! at a time. The answer comes from the host kept for the run; nothing is run again.

use engine_protocol::CommandSummaryFrame;

use crate::action_results_types::DEFAULT_RESULT_READ;
use crate::action_results_types::MAX_RESULT_READ;
use crate::action_run::RunHandles;
use crate::action_summary_types::{
    CommandSummaryArgs, CommandSummaryItem, CommandSummaryOutput, DEFAULT_COORDINATE_SYSTEM,
    MAX_COMMAND_TEXT_BYTES, MAX_COMMAND_TYPE_BYTES, MAX_COORDINATE_SYSTEM_CHARS,
    MAX_ITEM_JSON_BYTES,
};
use crate::action_types::{ActionError, ActionOutput};
use crate::actions::ActionSession;

const ACTION: &str = "results.command_summary";

// One item must fit in one page even at the largest limit, or the first-command rule could
// return a page larger than `MAX_RESULT_READ`.
const _: () = assert!(MAX_ITEM_JSON_BYTES <= MAX_RESULT_READ);

/// Runs `results.command_summary` with no session lock held.
pub(crate) fn command_summary(
    handles: &RunHandles,
    args: &CommandSummaryArgs,
) -> Result<ActionOutput, ActionError> {
    let limit = args.limit.unwrap_or(DEFAULT_RESULT_READ);
    if !(1..=MAX_RESULT_READ).contains(&limit) {
        return Err(invalid(format!(
            "limit must be from 1 to {MAX_RESULT_READ} bytes"
        )));
    }
    let coordinate_system = args
        .coordinate_system
        .clone()
        .unwrap_or_else(|| DEFAULT_COORDINATE_SYSTEM.to_owned());
    // Refused here, so no name reaches the host unless it is a plain identifier.
    if !valid_coordinate_system(&coordinate_system) {
        return Err(invalid(format!(
            "coordinate_system must be 1 to {MAX_COORDINATE_SYSTEM_CHARS} letters, digits or underscores"
        )));
    }
    let registry = handles.registry();
    let status = registry.status(&args.run_id)?;
    let answer = registry.command_summaries(&args.run_id, &coordinate_system)?;
    let offset = args.offset.unwrap_or(0);
    let (commands, next_offset) = page(&answer.commands, offset, limit);
    Ok(ActionOutput::ResultsCommandSummary(CommandSummaryOutput {
        run_id: args.run_id.clone(),
        outcome: status.record.outcome,
        coordinate_system,
        command_count: answer.command_count,
        commands_truncated: answer.commands_truncated,
        commands,
        offset,
        next_offset,
        truncated: next_offset.is_some(),
    }))
}

fn invalid(message: String) -> ActionError {
    ActionError::InvalidArguments {
        action: ACTION.to_owned(),
        message,
    }
}

/// A GMAT object name, as engine-host/summary.cpp checks it: a letter or underscore, then letters,
/// digits or underscores, at most 64 characters in all.
fn valid_coordinate_system(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(first) if first.is_ascii_alphabetic() || first == b'_')
        && name.len() <= MAX_COORDINATE_SYSTEM_CHARS
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Takes whole commands from `offset` while their JSON fits in `limit` bytes. The first command
/// of a page is always taken. One item's JSON is at most `MAX_ITEM_JSON_BYTES`, so a page holds
/// at most `max(limit, MAX_ITEM_JSON_BYTES)` bytes, which is within `MAX_RESULT_READ`.
/// Returns the page and the position of the next command, if any.
fn page(
    commands: &[CommandSummaryFrame],
    offset: usize,
    limit: usize,
) -> (Vec<CommandSummaryItem>, Option<usize>) {
    let mut items = Vec::new();
    let mut used = 0usize;
    let mut position = offset;
    while let Some(command) = commands.get(position) {
        let item = item_from(command);
        let size = serde_json::to_vec(&item).map_or(0, |bytes| bytes.len());
        if !items.is_empty() && used + size > limit {
            break;
        }
        used += size;
        items.push(item);
        position += 1;
    }
    let next = (position < commands.len()).then_some(position);
    (items, next)
}

fn item_from(command: &CommandSummaryFrame) -> CommandSummaryItem {
    let (summary, summary_cut) = cut_text(&command.summary, MAX_COMMAND_TEXT_BYTES);
    let (command_type, type_cut) = cut_text(&command.command_type, MAX_COMMAND_TYPE_BYTES);
    CommandSummaryItem {
        index: command.index,
        command_type: command_type.to_owned(),
        summary: summary.to_owned(),
        summary_truncated: command.summary_truncated,
        text_cut: summary_cut || type_cut,
    }
}

impl ActionSession {
    /// Closes the host kept for the newest finished run. Used when the app drops a session, so the
    /// host closes even while another handle still holds the session's registry.
    pub fn close_kept_run_host(&self) {
        self.runs.registry().close_kept_host();
    }
}

/// Cuts `text` to at most `max` bytes, on a character boundary.
fn cut_text(text: &str, max: usize) -> (&str, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}
