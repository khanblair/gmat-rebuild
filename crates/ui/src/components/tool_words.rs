//! The words the panel shows for the agent's tools, and the one-line summary of a group of
//! tool calls.

use std::collections::BTreeSet;

use crate::components::agent_model::{ToolCallItem, ToolCallState};

/// A tool name in words. An unknown name is shown as it is.
pub(crate) fn verb(action: &str) -> &str {
    match action {
        "script_read" => "Read",
        "script_edit" => "Edit",
        "script_search" => "Search",
        "mission_new" => "New mission",
        "mission_open" => "Open",
        "run_start" => "Run",
        "run_stop" => "Stop run",
        "run_pause" => "Pause run",
        "run_resume" => "Resume run",
        "run_status" => "Check run status",
        "run_list" => "List runs",
        "results_list" => "List results",
        "results_read" => "Read results",
        "results_progress" => "Check progress",
        "results_command_summary" => "Read command summary",
        "help_search" => "Search help",
        "edit_undo" => "Undo edit",
        "resource_list" => "List resources in",
        "resource_get" => "Read a resource in",
        "resource_add" => "Add a resource to",
        "resource_set" => "Change a resource in",
        "resource_rename" => "Rename a resource in",
        "resource_remove" => "Remove a resource from",
        "sequence_list" => "List commands in",
        "sequence_insert" => "Insert a command in",
        "sequence_set" => "Change a command in",
        "sequence_move" => "Move a command in",
        "sequence_remove" => "Remove a command from",
        "ask_user" => "Ask you",
        "propose_plan" => "Propose a plan",
        "view_open" => "Open a view",
        "view_arrange" => "Arrange views",
        "view_snapshot" => "Look at a view",
        other => other,
    }
}

/// What a finished row adds after its words, so the state is not told by the icon alone.
pub(crate) fn state_word(state: ToolCallState) -> Option<&'static str> {
    match state {
        ToolCallState::Running | ToolCallState::Done => None,
        ToolCallState::Failed => Some("failed"),
        ToolCallState::Refused => Some("denied"),
        ToolCallState::Stopped => Some("stopped"),
    }
}

/// Which count of the summary a call adds to, as (singular, plural) words around the number.
struct Count {
    verb: &'static str,
    one: &'static str,
    many: &'static str,
}

const COUNTS: [Count; 10] = [
    Count {
        verb: "read",
        one: "file",
        many: "files",
    },
    Count {
        verb: "edited",
        one: "file",
        many: "files",
    },
    Count {
        verb: "created",
        one: "file",
        many: "files",
    },
    Count {
        verb: "ran",
        one: "mission",
        many: "missions",
    },
    Count {
        verb: "searched",
        one: "time",
        many: "times",
    },
    Count {
        verb: "",
        one: "other action",
        many: "other actions",
    },
    Count {
        verb: "",
        one: "failed",
        many: "failed",
    },
    Count {
        verb: "",
        one: "denied",
        many: "denied",
    },
    Count {
        verb: "",
        one: "stopped",
        many: "stopped",
    },
    Count {
        verb: "",
        one: "in progress",
        many: "in progress",
    },
];

fn bucket(call: &ToolCallItem) -> usize {
    match call.state {
        ToolCallState::Failed => 6,
        ToolCallState::Refused => 7,
        ToolCallState::Stopped => 8,
        // A call that waits or runs has done nothing yet, so no verb claims it did.
        ToolCallState::Running => 9,
        ToolCallState::Done => match call.action.as_str() {
            "script_read" => 0,
            "script_edit" => 1,
            "mission_new" => 2,
            "run_start" => 3,
            "script_search" | "help_search" => 4,
            _ => 5,
        },
    }
}

/// "Read 1 file, ran 2 missions". Files are counted once however often they are touched.
pub(crate) fn group_summary<'a>(calls: impl IntoIterator<Item = &'a ToolCallItem>) -> String {
    let mut totals = [0usize; COUNTS.len()];
    let mut files: BTreeSet<(usize, &str)> = BTreeSet::new();
    for call in calls {
        let ix = bucket(call);
        let counts_files = ix < 3 && !call.target.is_empty();
        if !counts_files || files.insert((ix, call.target.as_str())) {
            totals[ix] += 1;
        }
    }
    let parts: Vec<String> = COUNTS
        .iter()
        .zip(totals)
        .filter(|(_, total)| *total > 0)
        .map(|(count, total)| {
            let noun = if total == 1 { count.one } else { count.many };
            if count.verb.is_empty() {
                format!("{total} {noun}")
            } else {
                format!("{} {total} {noun}", count.verb)
            }
        })
        .collect();
    let line = parts.join(", ");
    let mut chars = line.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::agent_model::DiffContent;

    fn call(action: &str, target: &str, state: ToolCallState) -> ToolCallItem {
        ToolCallItem {
            id: "c".to_owned(),
            action: action.to_owned(),
            target: target.to_owned(),
            state,
            arguments: Vec::new(),
            detail: None,
            diff: DiffContent::None,
            expanded: false,
            undo: None,
        }
    }

    #[test]
    fn the_summary_counts_files_once_and_names_what_did_not_run() {
        let calls = [
            call("script_read", "a.script", ToolCallState::Done),
            call("script_read", "a.script", ToolCallState::Done),
            call("run_start", "a.script", ToolCallState::Done),
            call("run_start", "a.script", ToolCallState::Running),
            call("script_edit", "a.script", ToolCallState::Refused),
        ];
        assert_eq!(
            group_summary(&calls),
            "Read 1 file, ran 1 mission, 1 denied, 1 in progress"
        );
    }

    #[test]
    fn an_unknown_tool_keeps_its_name() {
        assert_eq!(verb("new_tool"), "new_tool");
        assert_eq!(verb("script_read"), "Read");
    }
}
