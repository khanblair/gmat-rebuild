//! The resource actions on a mission script: `resource.list`, `resource.get`,
//! `resource.add`, `resource.set`, `resource.rename` and `resource.remove`.
//!
//! Reads use the same path rules as `script.read`. A write is planned here as
//! one whole-file replacement and then applied by the caller through the audited
//! write path of `script.edit`, so it has the same expected digest, undo step and audit line.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_fs::{
    PlannedWrite, ValidatedPath, ensure_size_limit, read_mission_text, validate_mission_path,
};
use crate::action_resource_types::{
    FieldEntry, IncludeEntry, MAX_RESOURCE_FIELDS, MAX_RESOURCE_LIST, MAX_RESOURCE_VALUE_CHARS,
    ResourceEntry, ResourceGetArgs, ResourceGetOutput, ResourceListArgs, ResourceListOutput,
};
use crate::action_schemas::{
    resource_add_schema, resource_get_schema, resource_list_schema, resource_remove_schema,
    resource_rename_schema, resource_set_schema,
};
use crate::action_sequence::{parse_sequence_args, prepare_sequence_write, run_sequence_list};
use crate::action_types::{ActionDef, ActionError, ActionKind, ActionOutput, ParsedArgs};
use crate::audit::{Actor, ArgumentDigest, AuditResult, sha256_hex};
use crate::permissions::{Decision, RiskClass};
use crate::script_facts::MAX_INCLUDE_FILES;
use crate::script_lex::Script;
use crate::script_resource_edit::{add_resource, remove_resource, rename_resource, set_field};
use crate::script_resources::{LoadBudget, Model, Origin, Refusal, Resource};

/// The resource actions, added to the action table.
pub(crate) const RESOURCE_ACTIONS: &[ActionDef] = &[
    ActionDef {
        kind: ActionKind::ResourceList,
        name: "resource.list",
        tool_name: "resource_list",
        description: "List the resources a mission declares, and the #Include files it reads.",
        risk: RiskClass::Read,
        schema_fn: resource_list_schema,
    },
    ActionDef {
        kind: ActionKind::ResourceGet,
        name: "resource.get",
        tool_name: "resource_get",
        description: "Read one resource of a mission and the header fields that set it.",
        risk: RiskClass::Read,
        schema_fn: resource_get_schema,
    },
    ActionDef {
        kind: ActionKind::ResourceAdd,
        name: "resource.add",
        tool_name: "resource_add",
        description: "Add a resource to a mission header, optionally copying the fields of another of its type.",
        risk: RiskClass::Edit,
        schema_fn: resource_add_schema,
    },
    ActionDef {
        kind: ActionKind::ResourceSet,
        name: "resource.set",
        tool_name: "resource_set",
        description: "Set one header field of a mission resource, or add its line.",
        risk: RiskClass::Edit,
        schema_fn: resource_set_schema,
    },
    ActionDef {
        kind: ActionKind::ResourceRename,
        name: "resource.rename",
        tool_name: "resource_rename",
        description: "Rename a mission resource and every reference to it in the mission file.",
        risk: RiskClass::Edit,
        schema_fn: resource_rename_schema,
    },
    ActionDef {
        kind: ActionKind::ResourceRemove,
        name: "resource.remove",
        tool_name: "resource_remove",
        description: "Remove a mission resource and its header lines. Refused while anything refers to it.",
        risk: RiskClass::Edit,
        schema_fn: resource_remove_schema,
    },
];

/// Parses the arguments of one resource action.
pub(crate) fn parse_resource_args(def: &ActionDef, args: Value) -> Result<ParsedArgs, ActionError> {
    let action = def.name;
    match def.kind {
        ActionKind::ResourceList => decode(action, args).map(ParsedArgs::ResourceList),
        ActionKind::ResourceGet => decode(action, args).map(ParsedArgs::ResourceGet),
        ActionKind::ResourceAdd => decode(action, args).map(ParsedArgs::ResourceAdd),
        ActionKind::ResourceSet => decode(action, args).map(ParsedArgs::ResourceSet),
        ActionKind::ResourceRename => decode(action, args).map(ParsedArgs::ResourceRename),
        ActionKind::ResourceRemove => decode(action, args).map(ParsedArgs::ResourceRemove),
        _ => parse_sequence_args(def, args),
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

/// Parses a mission and reads its includes. Each include is read from the mission's folder.
fn load(
    workspace: &Path,
    mission: &ValidatedPath,
    text: &str,
    action: &str,
) -> Result<Model, ActionError> {
    let script = Script::parse(text).map_err(|err| ActionError::InvalidArguments {
        action: action.to_string(),
        message: format!("line {}: {}", err.line, err.reason),
    })?;
    if script.includes.len() > MAX_INCLUDE_FILES {
        return Err(ActionError::InvalidArguments {
            action: action.to_string(),
            message: format!("the mission has more than {MAX_INCLUDE_FILES} #Include lines"),
        });
    }
    let mut budget = LoadBudget::default();
    budget
        .add(text.len(), script.token_count())
        .map_err(|refusal| refused(action, refusal))?;
    let mut included: Vec<(String, Option<Script>)> = Vec::new();
    for inc in &script.includes {
        let parsed = match read_include(workspace, mission, &inc.name) {
            Some((bytes, inc_script)) => {
                budget
                    .add(bytes, inc_script.token_count())
                    .map_err(|refusal| refused(action, refusal))?;
                Some(inc_script)
            }
            None => None,
        };
        included.push((inc.name.clone(), parsed));
    }
    Model::build(script, included).map_err(|refusal| refused(action, refusal))
}

/// Reads and parses one include. Returns its byte count and script. Any failure
/// gives `None`, and the include is marked unreadable.
fn read_include(workspace: &Path, mission: &ValidatedPath, name: &str) -> Option<(usize, Script)> {
    let relative = match mission.relative.rfind('/') {
        Some(index) => format!("{}/{name}", &mission.relative[..index]),
        None => name.to_string(),
    };
    let include = validate_mission_path(workspace, &relative).ok()?;
    let (text, _) = read_mission_text(&include).ok()?;
    let script = Script::parse(&text).ok()?;
    Some((text.len(), script))
}

/// Runs a resource read (`resource.list` or `resource.get`).
pub(crate) fn run_resource_read(
    workspace: &Path,
    parsed: ParsedArgs,
) -> Result<ActionOutput, ActionError> {
    match parsed {
        ParsedArgs::ResourceList(a) => run_resource_list(workspace, &a),
        ParsedArgs::ResourceGet(a) => run_resource_get(workspace, &a),
        ParsedArgs::SequenceList(a) => run_sequence_list(workspace, &a),
        _ => Err(ActionError::InvalidArguments {
            action: "read".to_string(),
            message: "not a resource read".to_string(),
        }),
    }
}

fn entry(resource: &Resource) -> ResourceEntry {
    let (source, include) = match &resource.origin {
        Origin::Script => ("mission", None),
        Origin::Include(file) => ("include", Some(file.clone())),
    };
    ResourceEntry {
        name: resource.name.clone(),
        type_name: resource.type_name.clone(),
        source: source.to_string(),
        include,
        line: resource.line,
    }
}

/// Cuts `text` to `max` characters. The flag says whether anything was cut.
fn cut_chars(text: &str, max: usize) -> (String, bool) {
    let cut = text.chars().count() > max;
    (text.chars().take(max).collect(), cut)
}

/// Refuses a value copied from a cut `resource.get` reply for the same field.
fn set_field_guarded(
    text: &str,
    model: &Model,
    name: &str,
    path: &str,
    value: &str,
) -> Result<String, Refusal> {
    let copied_cut_prefix = model
        .fields_of(name)
        .into_iter()
        .rev()
        .find(|field| field.path == path)
        .is_some_and(|field| {
            let current = text[field.eq + 1..field.semi].trim();
            let (prefix, cut) = cut_chars(current, MAX_RESOURCE_VALUE_CHARS);
            cut && value.trim() == prefix.trim()
        });
    if copied_cut_prefix {
        return Err(Refusal(
            "The value matches a cut resource.get reply. Read the full value in the script before replacing it."
                .to_string(),
        ));
    }
    set_field(text, model, name, path, value)
}

/// Runs `resource.list`.
pub(crate) fn run_resource_list(
    workspace: &Path,
    args: &ResourceListArgs,
) -> Result<ActionOutput, ActionError> {
    const ACTION: &str = "resource.list";
    let path = validate_mission_path(workspace, &args.path)?;
    let (text, digest) = read_mission_text(&path)?;
    let model = load(workspace, &path, &text, ACTION)?;
    let truncated = model.resources.len() > MAX_RESOURCE_LIST;
    let resources = model
        .resources
        .iter()
        .take(MAX_RESOURCE_LIST)
        .map(entry)
        .collect();
    let includes = model
        .includes
        .iter()
        .map(|inc| IncludeEntry {
            name: inc.name.clone(),
            readable: inc.readable,
        })
        .collect();
    Ok(ActionOutput::ResourceList(ResourceListOutput {
        path: path.relative,
        digest,
        resources,
        includes,
        truncated,
    }))
}

/// Runs `resource.get`.
pub(crate) fn run_resource_get(
    workspace: &Path,
    args: &ResourceGetArgs,
) -> Result<ActionOutput, ActionError> {
    const ACTION: &str = "resource.get";
    let path = validate_mission_path(workspace, &args.path)?;
    let (text, digest) = read_mission_text(&path)?;
    let model = load(workspace, &path, &text, ACTION)?;
    let Some(resource) = model.resource(&args.name) else {
        return Err(refused(
            ACTION,
            Refusal(format!("there is no resource named {}", args.name)),
        ));
    };
    let mut fields = Vec::new();
    let mut truncated = false;
    let mut fields_truncated = false;
    for field in model.fields_of(&args.name) {
        if fields.len() == MAX_RESOURCE_FIELDS {
            truncated = true;
            fields_truncated = true;
            break;
        }
        let raw = text[field.eq + 1..field.semi].trim();
        let (value, cut) = cut_chars(raw, MAX_RESOURCE_VALUE_CHARS);
        truncated |= cut;
        fields.push(FieldEntry {
            path: field.path.clone(),
            value,
            value_truncated: cut,
            line: field.line,
        });
    }
    let found = entry(resource);
    Ok(ActionOutput::ResourceGet(ResourceGetOutput {
        path: path.relative,
        digest,
        name: found.name,
        type_name: found.type_name,
        source: found.source,
        include: found.include,
        line: found.line,
        fields,
        fields_truncated,
        truncated,
    }))
}

/// Plans one resource write: reads the mission, applies the edit and returns the
/// whole-file write. Nothing is written here.
pub(crate) fn prepare_resource_write(
    workspace: &Path,
    parsed: ParsedArgs,
) -> Result<PlannedWrite, ActionError> {
    if matches!(
        parsed,
        ParsedArgs::SequenceInsert(_)
            | ParsedArgs::SequenceSet(_)
            | ParsedArgs::SequenceMove(_)
            | ParsedArgs::SequenceRemove(_)
    ) {
        return prepare_sequence_write(workspace, parsed);
    }
    let (action, raw_path) = match &parsed {
        ParsedArgs::ResourceAdd(a) => ("resource.add", a.path.as_str()),
        ParsedArgs::ResourceSet(a) => ("resource.set", a.path.as_str()),
        ParsedArgs::ResourceRename(a) => ("resource.rename", a.path.as_str()),
        ParsedArgs::ResourceRemove(a) => ("resource.remove", a.path.as_str()),
        _ => {
            return Err(ActionError::InvalidArguments {
                action: "write".to_string(),
                message: "expected a write action".to_string(),
            });
        }
    };
    let path = validate_mission_path(workspace, raw_path)?;
    let (text, digest) = read_mission_text(&path)?;
    let model = load(workspace, &path, &text, action)?;
    let edited = match parsed {
        ParsedArgs::ResourceAdd(a) => add_resource(
            &text,
            &model,
            &a.type_name,
            &a.name,
            a.clone_from.as_deref(),
        ),
        ParsedArgs::ResourceSet(a) => set_field_guarded(&text, &model, &a.name, &a.field, &a.value),
        ParsedArgs::ResourceRename(a) => rename_resource(&text, &model, &a.name, &a.new_name),
        ParsedArgs::ResourceRemove(a) => remove_resource(&text, &model, &a.name),
        _ => {
            return Err(refused(
                action,
                Refusal("expected a resource write".to_string()),
            ));
        }
    }
    .map_err(|refusal| refused(action, refusal))?;
    ensure_size_limit(edited.len() as u64, &path.relative)?;
    let after_digest = sha256_hex(edited.as_bytes());
    Ok(PlannedWrite {
        path,
        before_text: text,
        before_digest: Some(digest),
        after_text: edited,
        after_digest,
        is_new: false,
    })
}

/// Runs a resource action as the user. Reads run directly. A write is audited
/// under the user's actor, as `script.edit` is.
pub(crate) fn run_user_resource(
    state: &mut SessionState,
    workspace: &Path,
    action: &str,
    arg_digest: &ArgumentDigest,
    parsed: ParsedArgs,
) -> Result<ActionOutput, ActionError> {
    match parsed {
        ParsedArgs::ResourceList(a) => run_resource_list(workspace, &a),
        ParsedArgs::ResourceGet(a) => run_resource_get(workspace, &a),
        ParsedArgs::SequenceList(a) => run_sequence_list(workspace, &a),
        write => {
            let ctx = AuditCtx {
                actor: Actor::User,
                action,
                arg_digest,
            };
            match prepare_resource_write(workspace, write) {
                Ok(planned) => state.apply_audited_write(&ctx, &planned),
                Err(err) => {
                    state.record_audit(&ctx, Decision::Allow, AuditResult::Failed)?;
                    Err(err)
                }
            }
        }
    }
}

#[cfg(test)]
mod cut_value_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn get_marks_a_value_longer_than_the_reply_limit() {
        let path = std::env::temp_dir().join(format!(
            "gmat-resource-cut-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("workspace");
        let path = std::fs::canonicalize(&path).expect("canonical workspace");
        let value = "x".repeat(MAX_RESOURCE_VALUE_CHARS + 1);
        std::fs::write(
            path.join("m.script"),
            format!("Create Spacecraft Sat;\nGMAT Sat.Custom = '{value}';\n"),
        )
        .expect("mission");
        let output = run_resource_get(
            &path,
            &ResourceGetArgs {
                path: "m.script".into(),
                name: "Sat".into(),
            },
        )
        .expect("resource get");
        let ActionOutput::ResourceGet(found) = output else {
            panic!("wrong output")
        };
        assert!(found.truncated);
        assert!(!found.fields_truncated);
        assert_eq!(found.fields.len(), 1);
        assert!(found.fields[0].value_truncated);
        assert_eq!(
            found.fields[0].value.chars().count(),
            MAX_RESOURCE_VALUE_CHARS
        );
        std::fs::remove_dir_all(path).expect("clean workspace");
    }

    #[test]
    fn set_refuses_a_copied_cut_prefix_but_allows_a_different_value() {
        use crate::action_resource_types::ResourceSetArgs;

        let path = std::env::temp_dir().join(format!(
            "gmat-resource-set-cut-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("workspace");
        let path = std::fs::canonicalize(&path).expect("canonical workspace");
        let value = "x".repeat(MAX_RESOURCE_VALUE_CHARS + 1);
        std::fs::write(
            path.join("m.script"),
            format!("Create Spacecraft Sat;\nGMAT Sat.Custom = '{value}';\n"),
        )
        .expect("mission");
        let ActionOutput::ResourceGet(found) = run_resource_get(
            &path,
            &ResourceGetArgs {
                path: "m.script".into(),
                name: "Sat".into(),
            },
        )
        .expect("resource get") else {
            panic!("wrong output")
        };
        let mut args = ResourceSetArgs {
            path: "m.script".into(),
            name: "Sat".into(),
            field: "Custom".into(),
            value: found.fields[0].value.clone(),
        };
        let refused = prepare_resource_write(&path, ParsedArgs::ResourceSet(args))
            .expect_err("cut prefix must be refused");
        assert!(
            matches!(refused, ActionError::InvalidArguments { message, .. } if message.contains("cut resource.get reply"))
        );
        args = ResourceSetArgs {
            path: "m.script".into(),
            name: "Sat".into(),
            field: "Custom".into(),
            value: "1".into(),
        };
        let planned = prepare_resource_write(&path, ParsedArgs::ResourceSet(args))
            .expect("different value is allowed");
        assert!(planned.after_text.contains("GMAT Sat.Custom = 1;"));
        std::fs::remove_dir_all(path).expect("clean workspace");
    }
}
