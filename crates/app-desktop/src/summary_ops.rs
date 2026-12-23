//! Reads the command summary of the last finished run for the Mission window. The read goes through
//! `results.command_summary` on the background thread. This file holds the read, the matching of
//! tree rows to summary entries, and the words the window shows for each case.

use app_core::actions::{ActionError, ActionOutput, ActionSession};
use app_core::run_registry::RunRegistryError;
use serde_json::json;
use ui::components::{CommandSummaryState, MessageRun};

use crate::resource_ops::ResourceRecord;

/// Coordinate system offered first, and used when the user has not chosen one.
pub(crate) const DEFAULT_COORDINATE_SYSTEM: &str = "EarthMJ2000Eq";

/// Shown when no run has finished in this window.
pub(crate) const NO_RUN: &str =
    "No run yet. Run the mission, then select a command to see the state after it.";
/// Shown while the run that the summary would come from is still going.
pub(crate) const STILL_RUNNING: &str = "The run is still going. Its summary is ready when it ends.";
/// Shown when the engine host kept for the run has closed.
pub(crate) const HOST_CLOSED: &str = "The engine host for the last run is closed (the app restarted, the idle time passed, or another run started). Run the mission again to get its summary.";
/// Shown for a command inside a block, which has no summary entry of its own.
pub(crate) const NESTED: &str = "This command is inside a block, so it has no summary of its own. Select the block to see its summary.";
/// Shown for a row that the last run did not have.
pub(crate) const NOT_IN_RUN: &str =
    "This command is not in the last run. Run the mission again to get its summary.";
/// Shown above the list when the rows cannot be matched to the run's entries.
pub(crate) const BY_COMMAND_NOTE: &str = "This summary is from the last run. The script may have changed since then (or has unsaved text), so its commands cannot be matched to the rows. The list is shown by command.";
/// Shown when one command's text was cut short.
pub(crate) const TEXT_CUT: &str = "This summary is cut short.";
/// Shown when the engine stopped sending commands at its cap.
pub(crate) const LIST_CUT: &str = "The list is cut short: the engine stopped at its command limit.";
/// Shown when the run has no commands in its summary.
const NO_COMMANDS: &str = "The last run has no commands in its summary.";

/// One command of a run's summary, as the window keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SummaryEntry {
    /// Position in the run's command list. The first command is 0.
    pub(crate) index: usize,
    /// GMAT's command type, such as `Propagate`.
    pub(crate) command_type: String,
    /// GMAT's summary text for the command, in the requested coordinate system.
    pub(crate) summary: String,
    /// True when the host or the action cut the text.
    pub(crate) truncated: bool,
}

/// The whole summary of one run in one coordinate system, read through every page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SummaryAnswer {
    pub(crate) run_id: String,
    /// The mission the run was for, relative to the workspace.
    pub(crate) mission: String,
    /// The file digest of the script that ran.
    pub(crate) script_sha256: String,
    pub(crate) coordinate_system: String,
    /// True when the host stopped sending commands at its cap.
    pub(crate) list_truncated: bool,
    pub(crate) entries: Vec<SummaryEntry>,
}

/// Reads every page of a finished run's summary, from position 0. Runs on the background thread.
pub(crate) fn fetch_summary(
    session: &ActionSession,
    run_id: &str,
    coordinate_system: &str,
) -> Result<SummaryAnswer, String> {
    let (mission, script_sha256) = run_script(session, run_id)?;
    let mut answer = SummaryAnswer {
        run_id: run_id.to_owned(),
        mission,
        script_sha256,
        coordinate_system: coordinate_system.to_owned(),
        list_truncated: false,
        entries: Vec::new(),
    };
    let mut offset = 0_usize;
    loop {
        let args = json!({
            "run_id": run_id,
            "coordinate_system": coordinate_system,
            "offset": offset,
        });
        let page = match session.run_as_user("results.command_summary", args) {
            Ok(ActionOutput::ResultsCommandSummary(page)) => page,
            Ok(_) => {
                return Err("The command summary could not be read: unexpected reply.".to_string());
            }
            Err(err) => return Err(summary_error(&err)),
        };
        answer.list_truncated = page.commands_truncated;
        answer
            .entries
            .extend(page.commands.iter().map(|item| SummaryEntry {
                index: item.index,
                command_type: item.command_type.clone(),
                summary: item.summary.clone(),
                truncated: item.summary_truncated || item.text_cut,
            }));
        match page.next_offset {
            Some(next) if next > offset => offset = next,
            _ => return Ok(answer),
        }
    }
}

/// The mission path and script digest the run record holds.
fn run_script(session: &ActionSession, run_id: &str) -> Result<(String, String), String> {
    match session.run_as_user("run.status", json!({ "run_id": run_id })) {
        Ok(ActionOutput::RunStatus { record, .. }) => {
            Ok((record.mission.clone(), record.script_sha256.clone()))
        }
        Ok(_) => Err("The run could not be read: unexpected reply.".to_string()),
        Err(err) => Err(summary_error(&err)),
    }
}

/// True when the script may differ from the one that ran: the window shows another mission, or
/// the editor does not show the saved text with the digest the run recorded.
pub(crate) fn script_changed(
    answer: &SummaryAnswer,
    mission_path: Option<&str>,
    shows_saved_script: bool,
) -> bool {
    !shows_saved_script || mission_path != Some(answer.mission.as_str())
}

/// The message for a failed read. The run registry's own cases get the plain words the user needs.
pub(crate) fn summary_error(err: &ActionError) -> String {
    let plain = match err {
        ActionError::Run(inner) => match &**inner {
            RunRegistryError::SummaryNotReady { .. } => Some(STILL_RUNNING),
            RunRegistryError::SummaryHostGone { .. } => Some(HOST_CLOSED),
            _ => None,
        },
        _ => None,
    };
    match plain {
        Some(message) => message.to_string(),
        None => format!("The command summary could not be read. {err}"),
    }
}

/// The run the summary is asked for: the newest run in the window's message list.
pub(crate) fn newest_run_id(runs: &[MessageRun]) -> Option<String> {
    runs.iter()
        .max_by(|a, b| a.started_at.cmp(&b.started_at))
        .map(|run| run.id.clone())
}

/// The coordinate systems the user can pick: the default first, then each coordinate system the
/// mission defines, each once.
pub(crate) fn coordinate_systems(records: &[ResourceRecord]) -> Vec<String> {
    let mut systems = vec![DEFAULT_COORDINATE_SYSTEM.to_owned()];
    for record in records
        .iter()
        .filter(|record| record.type_name == "CoordinateSystem")
    {
        if !systems.contains(&record.name) {
            systems.push(record.name.clone());
        }
    }
    systems
}

/// Finds the summary entry of each top-level row, in order, by command type. A row takes the first
/// entry of its type after the entry of the row above, so entries the rows do not show (such as
/// the mission start) are passed over. Returns the entry position of each row, or `None` when a
/// row has no entry left. Then the rows cannot be matched safely, and the caller shows the list by
/// command.
pub(crate) fn match_rows(kinds: &[String], entries: &[SummaryEntry]) -> Option<Vec<usize>> {
    let mut found = Vec::with_capacity(kinds.len());
    let mut next = 0_usize;
    for kind in kinds {
        let offset = entries[next..]
            .iter()
            .position(|entry| &entry.command_type == kind)?;
        let position = next + offset;
        found.push(position);
        next = position + 1;
    }
    Some(found)
}

/// What the view shows for the selected tree path. `kinds` holds the type of each top-level row
/// of the current listing. When `script_changed` is true, rows are never matched to entries: the
/// list is shown by command.
pub(crate) fn state_for(
    answer: &SummaryAnswer,
    kinds: &[String],
    path: &[usize],
    script_changed: bool,
) -> CommandSummaryState {
    let Some((&row, rest)) = path.split_first() else {
        return CommandSummaryState::Empty;
    };
    if !rest.is_empty() {
        return CommandSummaryState::Error(NESTED.to_string());
    }
    let rows = if script_changed {
        None
    } else {
        match_rows(kinds, &answer.entries)
    };
    match rows {
        Some(positions) => match positions.get(row) {
            Some(&position) => {
                CommandSummaryState::Filled(entry_text(&answer.entries[position], answer))
            }
            None => CommandSummaryState::Error(NOT_IN_RUN.to_string()),
        },
        None => CommandSummaryState::Filled(by_command_text(answer)),
    }
}

/// The text of one entry, with the notes that apply to it.
fn entry_text(entry: &SummaryEntry, answer: &SummaryAnswer) -> String {
    let mut text = entry.summary.clone();
    if entry.truncated {
        text.push_str("\n\n");
        text.push_str(TEXT_CUT);
    }
    if answer.list_truncated {
        text.push_str("\n\n");
        text.push_str(LIST_CUT);
    }
    text
}

/// The whole list, one block per command, under the note that the rows could not be matched.
fn by_command_text(answer: &SummaryAnswer) -> String {
    if answer.entries.is_empty() {
        return format!("{BY_COMMAND_NOTE}\n\n{NO_COMMANDS}");
    }
    let mut text = String::from(BY_COMMAND_NOTE);
    for entry in &answer.entries {
        text.push_str(&format!(
            "\n\nCommand {} ({})\n{}",
            entry.index, entry.command_type, entry.summary
        ));
        if entry.truncated {
            text.push('\n');
            text.push_str(TEXT_CUT);
        }
    }
    if answer.list_truncated {
        text.push_str("\n\n");
        text.push_str(LIST_CUT);
    }
    text
}
