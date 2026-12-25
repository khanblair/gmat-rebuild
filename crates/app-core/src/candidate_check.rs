//! Asks the engine whether a mission still loads after form edits, before the
//! file is replaced. The edits go into a copy in a temporary folder, which is
//! removed again. The mission in the workspace is only read, under the same
//! path rules as any script read. `stage` copies the files the mission names.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use engine_client::{CheckError, LaunchConfig};

use crate::action_fs::{read_mission_text, validate_mission_path};
use crate::action_resource::prepare_resource_write;
use crate::action_resource_types::ResourceSetArgs;
use crate::action_types::ParsedArgs;
use crate::actions::ActionSession;
use crate::gmat_install::{data_dir_of, with_data_dir};
use crate::run_check::CheckDir;

mod stage;

use stage::{Staged, stage_mission};

/// The staged copies that exist now, each with the workspace it came from.
static STAGED: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

/// Removes the staged copies of missions in `workspace`. For a quit that cannot wait for a
/// check to end, which would otherwise leave them in the temporary folder.
pub fn remove_staged_copies(workspace: &Path) {
    let staged = STAGED.lock().unwrap_or_else(PoisonError::into_inner);
    for (_, copy) in staged.iter().filter(|(from, _)| from == workspace) {
        let _ = fs::remove_dir_all(copy);
    }
}

/// A staged copy listed in `STAGED` for as long as this lives.
struct Listed(PathBuf);

impl Listed {
    fn new(workspace: &Path, copy: &Path) -> Self {
        let mut staged = STAGED.lock().unwrap_or_else(PoisonError::into_inner);
        staged.push((workspace.to_owned(), copy.to_owned()));
        Self(copy.to_owned())
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        let mut staged = STAGED.lock().unwrap_or_else(PoisonError::into_inner);
        staged.retain(|(_, copy)| *copy != self.0);
    }
}

/// Longest wait for one load. A load takes under a second, and the user is
/// waiting on the Apply button, so this is shorter than the limit of a run.
const EDIT_CHECK_LIMIT: Duration = Duration::from_secs(10);

/// One field the form wants to set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldEdit {
    pub name: String,
    pub field: String,
    pub value: String,
}

/// What the engine says about a set of edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditVerdict {
    /// The mission loads with the edits.
    Accepted,
    /// The edits must not be written. `field` is the edit the message belongs to.
    Refused { field: String, message: String },
    /// The engine gave no verdict on the edits, and why.
    Unchecked { reason: String },
}

/// The verdict, with the text of the mission it was made for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditCheck {
    pub verdict: EditVerdict,
    /// The mission text that was checked, or `None` when it could not be read.
    pub checked_text: Option<String>,
}

impl ActionSession {
    /// Loads the mission at `path` in the engine with `edits` applied to a copy.
    /// It blocks while the engine host runs, so call it off the interface thread.
    #[must_use]
    pub fn check_field_edits(&self, path: &str, edits: &[FieldEdit]) -> EditCheck {
        let mut checked_text = None;
        let mut left_out = Vec::new();
        let verdict = self
            .edit_verdict(path, edits, &mut checked_text, &mut left_out)
            .unwrap_or_else(|reason| EditVerdict::Unchecked {
                reason: with_left_out(reason, &left_out),
            });
        EditCheck {
            verdict,
            checked_text,
        }
    }

    /// True when the mission still holds `text`.
    #[must_use]
    pub fn mission_text_is(&self, path: &str, text: &str) -> bool {
        validate_mission_path(&self.workspace, path)
            .and_then(|mission| read_mission_text(&mission))
            .is_ok_and(|(now, _)| now == text)
    }

    fn edit_verdict(
        &self,
        path: &str,
        edits: &[FieldEdit],
        checked_text: &mut Option<String>,
        left_out: &mut Vec<String>,
    ) -> Result<EditVerdict, String> {
        let Some((host, engine)) = self.runs.engine() else {
            return Err("The engine is not set up.".to_owned());
        };
        let temp = CheckDir::create().map_err(|err| err.to_string())?;
        let _listed = Listed::new(&self.workspace, temp.path());
        let stage = temp.path().join("mission");
        let out = temp.path().join("out");
        fs::create_dir(&out).map_err(|err| err.to_string())?;
        let staged: Staged = stage_mission(&self.workspace, path, edits, &stage)?;
        *checked_text = Some(staged.text.clone());
        left_out.clone_from(&staged.left_out);
        for edit in edits {
            if let Err(message) = apply_edit(&stage, &staged.relative, edit) {
                return Ok(refused(edit, message));
            }
        }
        let data = data_dir_of(self.runs.install().as_deref());
        let target = stage.join(&staged.relative);
        let load = || {
            let config = LaunchConfig::new(
                host.clone(),
                engine.clone(),
                target.clone(),
                out.clone(),
                true,
            );
            let config = with_data_dir(config, data.as_deref());
            self.runs.checker().check(config, EDIT_CHECK_LIMIT)
        };
        let raw = match load() {
            Ok(_) => return Ok(EditVerdict::Accepted),
            Err(CheckError::LoadError { message, .. }) => message,
            Err(err) => return Err(err.to_string()),
        };
        let message = engine_text(&raw);
        let named = named_edit(&raw, edits);
        if let Some(edit) = named.filter(|edit| !staged.unstaged_fields.contains(&edit.field)) {
            return Ok(refused(edit, message));
        }
        // A new value names a file the copy does not hold, so the engine had no fair try.
        if !staged.unstaged_fields.is_empty() {
            return Err(format!("The copy did not load: {message}"));
        }
        let Some(first) = edits.first() else {
            return Err(message);
        };
        // The message names no edited field, so the fault may be an old one, which only the
        // unedited copy can show.
        if fs::write(&target, &staged.text).is_err() {
            return Ok(refused(first, message));
        }
        let plain = |text: &str| without_paths(text, &[&stage, &out]);
        match load() {
            Err(CheckError::LoadError { message: old, .. })
                if plain(&engine_text(&old)) == plain(&message) =>
            {
                Err(format!("The mission does not load as it is: {message}"))
            }
            // The mission already failed at a field being edited, so the user is repairing it.
            Err(CheckError::LoadError { message: old, .. }) if repairs(&old, edits) => {
                Err(format!("The mission still does not load: {message}"))
            }
            _ => Ok(refused(first, message)),
        }
    }
}

/// `text` without the temporary folders of this check.
fn without_paths(text: &str, folders: &[&Path]) -> String {
    folders.iter().fold(text.to_owned(), |text, folder| {
        text.replace(&*folder.to_string_lossy(), "")
    })
}

fn with_left_out(reason: String, left_out: &[String]) -> String {
    if left_out.is_empty() {
        return reason;
    }
    format!(
        "{reason} Not copied for the check: {}.",
        left_out.join(", ")
    )
}

fn refused(edit: &FieldEdit, message: String) -> EditVerdict {
    EditVerdict::Refused {
        field: edit.field.clone(),
        message,
    }
}

/// The edit that the engine's message names, by field and object. Both are looked for in
/// one line, because a message with several errors names several of each.
fn named_edit<'a>(message: &str, edits: &'a [FieldEdit]) -> Option<&'a FieldEdit> {
    edits.iter().find(|edit| {
        let field = format!("field \"{}\"", edit.field);
        let object = format!("object \"{}\"", edit.name);
        message
            .lines()
            .any(|line| line.contains(&field) && line.contains(&object))
    })
}

/// True when the load message of the unedited mission names an edited field, or quotes the
/// script line that sets one.
fn repairs(old: &str, edits: &[FieldEdit]) -> bool {
    named_edit(old, edits).is_some()
        || quoted_targets(old).any(|target| {
            edits
                .iter()
                .any(|edit| target == format!("{}.{}", edit.name, edit.field))
        })
}

/// The left side of each assignment among the script lines a message quotes, as GMAT
/// writes them: `"  15: GMAT Sat.SMA = 7000;"`.
fn quoted_targets(message: &str) -> impl Iterator<Item = &str> {
    message
        .lines()
        .flat_map(|line| line.split('"').skip(1))
        .filter_map(|quoted| {
            let (number, script) = quoted.split_once(':')?;
            number.trim().parse::<u32>().ok()?;
            let script = script.trim_start();
            let script = script.strip_prefix("GMAT ").unwrap_or(script);
            Some(script.split_once('=')?.0.trim())
        })
}

/// The engine's sentences from a load message, without its banners, the
/// exception names and the quoted script line.
fn engine_text(message: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in message.lines().map(str::trim) {
        if line.is_empty() || line.chars().all(|c| c == '=') {
            skipping = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("**** ERROR **** ") {
            let rest = rest
                .split_once("Exception: ")
                .map_or(rest, |(_, text)| text);
            skipping = rest.contains(" in line:");
            kept.push(rest.split(" in line:").next().unwrap_or(rest).to_owned());
        } else if !skipping {
            skipping = line.contains(" in line:");
            kept.push(line.split(" in line:").next().unwrap_or(line).to_owned());
        }
    }
    kept.retain(|line| !line.is_empty());
    if kept.is_empty() {
        return message.trim().to_owned();
    }
    kept.join(" ")
}

fn apply_edit(stage: &Path, relative: &str, edit: &FieldEdit) -> Result<(), String> {
    let args = ResourceSetArgs {
        path: relative.to_owned(),
        name: edit.name.clone(),
        field: edit.field.clone(),
        value: edit.value.clone(),
    };
    let planned = prepare_resource_write(stage, ParsedArgs::ResourceSet(args))
        .map_err(|err| err.to_string())?;
    fs::write(stage.join(relative), planned.after_text).map_err(|err| err.to_string())
}

#[cfg(test)]
#[path = "candidate_check_tests.rs"]
mod tests;
