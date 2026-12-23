//! The mission sequence actions: `sequence.list` reads the command tree after
//! `BeginMissionSequence`. `sequence.insert`, `sequence.set`, `sequence.move` and
//! `sequence.remove` change whole commands. A write is planned here as one
//! whole-file replacement, and the caller applies it through the audited write path
//! of `script.edit`. Each write checks the digest that `sequence.list` returned.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::action_fs::{PlannedWrite, ensure_size_limit, read_mission_text, validate_mission_path};
use crate::action_schemas::{
    sequence_insert_schema, sequence_list_schema, sequence_move_schema, sequence_remove_schema,
    sequence_set_schema,
};
use crate::action_sequence_types::{
    MAX_SEQUENCE_TEXT_CHARS, SequenceCommand, SequenceListArgs, SequenceListOutput,
};
use crate::action_types::{ActionDef, ActionError, ActionKind, ActionOutput, ParsedArgs};
use crate::audit::sha256_hex;
use crate::permissions::RiskClass;
use crate::script_lex::Script;
use crate::script_resources::{Refusal, refuse};
use crate::script_sequence::{Command, sequence};
use crate::script_sequence_edit::{insert_commands, move_command, remove_command, set_command};

/// The sequence actions, added to the action table.
pub(crate) const SEQUENCE_ACTIONS: &[ActionDef] = &[
    ActionDef {
        kind: ActionKind::SequenceList,
        name: "sequence.list",
        tool_name: "sequence_list",
        description: "List the command tree of a mission sequence: each command's kind, name, text and line range.",
        risk: RiskClass::Read,
        schema_fn: sequence_list_schema,
    },
    ActionDef {
        kind: ActionKind::SequenceInsert,
        name: "sequence.insert",
        tool_name: "sequence_insert",
        description: "Insert whole commands into a mission sequence after the command on a given line, or at the top. Refused when the file changed since it was listed.",
        risk: RiskClass::Edit,
        schema_fn: sequence_insert_schema,
    },
    ActionDef {
        kind: ActionKind::SequenceSet,
        name: "sequence.set",
        tool_name: "sequence_set",
        description: "Replace the text of one mission command with one command of the same kind. For a branch, only its opening line. Refused when the file changed since it was listed.",
        risk: RiskClass::Edit,
        schema_fn: sequence_set_schema,
    },
    ActionDef {
        kind: ActionKind::SequenceMove,
        name: "sequence.move",
        tool_name: "sequence_move",
        description: "Move a whole mission command, with its body, after another command. Leave after_line out or null to move it to the top of the sequence. Refused when the file changed since it was listed.",
        risk: RiskClass::Edit,
        schema_fn: sequence_move_schema,
    },
    ActionDef {
        kind: ActionKind::SequenceRemove,
        name: "sequence.remove",
        tool_name: "sequence_remove",
        description: "Remove a whole mission command and its body. Refused when the file changed since it was listed.",
        risk: RiskClass::Edit,
        schema_fn: sequence_remove_schema,
    },
];

/// Parses the arguments of one sequence action.
pub(crate) fn parse_sequence_args(def: &ActionDef, args: Value) -> Result<ParsedArgs, ActionError> {
    let action = def.name;
    match def.kind {
        ActionKind::SequenceList => decode(action, args).map(ParsedArgs::SequenceList),
        ActionKind::SequenceInsert => decode(action, args).map(ParsedArgs::SequenceInsert),
        ActionKind::SequenceSet => decode(action, args).map(ParsedArgs::SequenceSet),
        ActionKind::SequenceMove => decode(action, args).map(ParsedArgs::SequenceMove),
        ActionKind::SequenceRemove => decode(action, args).map(ParsedArgs::SequenceRemove),
        _ => Err(ActionError::UnknownAction {
            name: action.to_string(),
        }),
    }
}

fn decode<T: DeserializeOwned>(action: &str, args: Value) -> Result<T, ActionError> {
    serde_json::from_value(args).map_err(|err| ActionError::InvalidArguments {
        action: action.to_string(),
        message: err.to_string(),
    })
}

/// Turns a refusal into an invalid-arguments error for `action`.
fn refused(action: &str, refusal: Refusal) -> ActionError {
    ActionError::InvalidArguments {
        action: action.to_string(),
        message: refusal.0,
    }
}

/// Parses mission text. A text that cannot be read is an invalid-arguments error.
fn parse_mission(text: &str, action: &str) -> Result<Script, ActionError> {
    Script::parse(text).map_err(|err| ActionError::InvalidArguments {
        action: action.to_string(),
        message: format!("line {}: {}", err.line, err.reason),
    })
}

/// Runs `sequence.list`.
pub(crate) fn run_sequence_list(
    workspace: &Path,
    args: &SequenceListArgs,
) -> Result<ActionOutput, ActionError> {
    const ACTION: &str = "sequence.list";
    let path = validate_mission_path(workspace, &args.path)?;
    let (text, digest) = read_mission_text(&path)?;
    let script = parse_mission(&text, ACTION)?;
    let cmds = sequence(&script).map_err(|refusal| refused(ACTION, refusal))?;
    let commands = cmds.iter().map(|cmd| entry(&text, &script, cmd)).collect();
    Ok(ActionOutput::SequenceList(SequenceListOutput {
        path: path.relative,
        digest,
        commands,
    }))
}

/// One command of the answer, with its body.
fn entry(text: &str, script: &Script, cmd: &Command) -> SequenceCommand {
    let stmt = &script.statements[cmd.stmt];
    let raw = &text[stmt.start..stmt.end];
    SequenceCommand {
        kind: cmd.kind.clone(),
        name: cmd.name.clone(),
        text: raw.chars().take(MAX_SEQUENCE_TEXT_CHARS).collect(),
        text_cut: raw.chars().count() > MAX_SEQUENCE_TEXT_CHARS,
        line: cmd.line,
        end_line: cmd.end_line,
        children: cmd
            .children
            .iter()
            .map(|child| entry(text, script, child))
            .collect(),
    }
}

/// Plans one sequence write: reads the mission, checks its digest, applies the edit
/// and returns the whole-file write. Nothing is written here.
pub(crate) fn prepare_sequence_write(
    workspace: &Path,
    parsed: ParsedArgs,
) -> Result<PlannedWrite, ActionError> {
    let (action, raw_path, digest) = match &parsed {
        ParsedArgs::SequenceInsert(a) => ("sequence.insert", a.path.as_str(), a.digest.as_str()),
        ParsedArgs::SequenceSet(a) => ("sequence.set", a.path.as_str(), a.digest.as_str()),
        ParsedArgs::SequenceMove(a) => ("sequence.move", a.path.as_str(), a.digest.as_str()),
        ParsedArgs::SequenceRemove(a) => ("sequence.remove", a.path.as_str(), a.digest.as_str()),
        _ => {
            return Err(ActionError::InvalidArguments {
                action: "write".to_string(),
                message: "expected a sequence write".to_string(),
            });
        }
    };
    let path = validate_mission_path(workspace, raw_path)?;
    let (text, current) = read_mission_text(&path)?;
    if digest != current {
        return Err(refused(
            action,
            Refusal("the mission changed since it was listed; list it again".to_string()),
        ));
    }
    let script = parse_mission(&text, action)?;
    let edited = match parsed {
        ParsedArgs::SequenceInsert(a) => insert_commands(&text, &script, a.after_line, &a.text),
        ParsedArgs::SequenceSet(a) => set_command(&text, &script, a.line, &a.text),
        ParsedArgs::SequenceMove(a) => move_command(&text, &script, a.line, a.after_line),
        ParsedArgs::SequenceRemove(a) => remove_command(&text, &script, a.line),
        _ => refuse("expected a sequence write"),
    }
    .map_err(|refusal| refused(action, refusal))?;
    ensure_size_limit(edited.len() as u64, &path.relative)?;
    let after_digest = sha256_hex(edited.as_bytes());
    Ok(PlannedWrite {
        path,
        before_text: text,
        before_digest: Some(current),
        after_text: edited,
        after_digest,
        is_new: false,
    })
}
