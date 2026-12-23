//! Path rules and file operations for mission script actions.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::action_types::{
    ActionError, ActionOutput, MAX_FILE_BYTES, MAX_READ_LINES, MINIMAL_MISSION_SCRIPT,
    MissionNewArgs, MissionOpenArgs, RESERVED_DIR, ScriptEditArgs, ScriptReadArgs,
};
use crate::audit::sha256_hex;
use crate::undo::{UndoError, resolve_within_workspace};

/// Validated mission path inside the workspace.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedPath {
    pub(crate) resolved: PathBuf,
    pub(crate) relative: String,
}

/// Planned write produced before touching disk.
#[derive(Debug, Clone)]
pub(crate) struct PlannedWrite {
    pub(crate) path: ValidatedPath,
    pub(crate) before_text: String,
    pub(crate) before_digest: Option<String>,
    pub(crate) after_text: String,
    pub(crate) after_digest: String,
    pub(crate) is_new: bool,
}

impl PlannedWrite {
    pub(crate) fn to_output(&self) -> ActionOutput {
        let line_count = self.after_text.lines().count();
        if self.is_new {
            ActionOutput::MissionNew {
                path: self.path.relative.clone(),
                line_count,
                digest: self.after_digest.clone(),
            }
        } else {
            ActionOutput::ScriptEdit {
                path: self.path.relative.clone(),
                before_digest: self.before_digest.clone().unwrap_or_default(),
                after_digest: self.after_digest.clone(),
                line_count,
            }
        }
    }
}

/// Validates a mission path against workspace, symlink, reserved folder,
/// extension and size rules. Only `.script` and `.gmf` files pass.
pub(crate) fn validate_mission_path(
    workspace_root: &Path,
    raw: &str,
) -> Result<ValidatedPath, ActionError> {
    validate_path(workspace_root, raw, false)
}

/// Same rules as `validate_mission_path`. A `.py` file also passes when `allow_py` is set,
/// which only the user's Script tab does.
pub(crate) fn validate_path(
    workspace_root: &Path,
    raw: &str,
    allow_py: bool,
) -> Result<ValidatedPath, ActionError> {
    if raw.is_empty() {
        return Err(ActionError::InvalidPath {
            path: raw.to_string(),
            reason: "path must not be empty",
        });
    }
    if raw.contains('\0') {
        return Err(ActionError::InvalidPath {
            path: raw.to_string(),
            reason: "path must not contain NUL bytes",
        });
    }

    let raw_path = Path::new(raw);
    if raw_path.is_absolute() {
        return Err(ActionError::OutsideWorkspace {
            path: raw.to_string(),
        });
    }
    if has_reserved_component(raw_path) {
        return Err(ActionError::ReservedPath {
            path: raw.to_string(),
        });
    }

    let resolved = resolve_within_workspace(workspace_root, raw_path).map_err(|err| match err {
        UndoError::OutsideWorkspace { .. } => ActionError::OutsideWorkspace {
            path: raw.to_string(),
        },
        other => ActionError::Undo(other),
    })?;

    let rel_path =
        resolved
            .strip_prefix(workspace_root)
            .map_err(|_| ActionError::OutsideWorkspace {
                path: raw.to_string(),
            })?;
    if has_reserved_component(rel_path) {
        return Err(ActionError::ReservedPath {
            path: raw.to_string(),
        });
    }
    if !is_allowed_extension(raw_path, allow_py) || !is_allowed_extension(&resolved, allow_py) {
        return Err(ActionError::UnsupportedExtension {
            path: raw.to_string(),
        });
    }

    let relative = format_relative_path(rel_path);
    check_existing_file_limits(&resolved, &relative)?;
    Ok(ValidatedPath { resolved, relative })
}

pub(crate) fn prepare_mission_new(
    workspace_root: &Path,
    args: &MissionNewArgs,
) -> Result<PlannedWrite, ActionError> {
    let path = validate_mission_path(workspace_root, &args.path)?;
    if path.resolved.exists() {
        return Err(ActionError::FileExists {
            path: path.relative,
        });
    }
    let after_text = args
        .content
        .clone()
        .unwrap_or_else(|| MINIMAL_MISSION_SCRIPT.to_string());
    ensure_size_limit(after_text.len() as u64, &path.relative)?;
    let after_digest = sha256_hex(after_text.as_bytes());
    Ok(PlannedWrite {
        path,
        before_text: String::new(),
        before_digest: None,
        after_text,
        after_digest,
        is_new: true,
    })
}

pub(crate) fn prepare_script_edit(
    workspace_root: &Path,
    args: &ScriptEditArgs,
    allow_py: bool,
) -> Result<PlannedWrite, ActionError> {
    if args.old_text.is_empty() {
        return Err(ActionError::InvalidArguments {
            action: "script.edit".to_string(),
            message: "old_text must not be empty".to_string(),
        });
    }
    let path = validate_path(workspace_root, &args.path, allow_py)?;
    let (before_text, before_digest) = read_mission_text(&path)?;
    let after_text =
        replace_exact_once(&before_text, &args.old_text, &args.new_text, &path.relative)?;
    ensure_size_limit(after_text.len() as u64, &path.relative)?;
    let after_digest = sha256_hex(after_text.as_bytes());
    Ok(PlannedWrite {
        path,
        before_text,
        before_digest: Some(before_digest),
        after_text,
        after_digest,
        is_new: false,
    })
}

pub(crate) fn run_mission_open(
    workspace_root: &Path,
    args: &MissionOpenArgs,
) -> Result<ActionOutput, ActionError> {
    let path = validate_mission_path(workspace_root, &args.path)?;
    let (text, digest) = read_mission_text(&path)?;
    Ok(ActionOutput::MissionOpen {
        path: path.relative,
        line_count: text.lines().count(),
        digest,
    })
}

pub(crate) fn run_script_read(
    workspace_root: &Path,
    args: &ScriptReadArgs,
    allow_py: bool,
) -> Result<ActionOutput, ActionError> {
    let first_line = args.first_line.unwrap_or(1);
    if first_line == 0 {
        return Err(ActionError::InvalidArguments {
            action: "script.read".to_string(),
            message: "first_line must be at least 1".to_string(),
        });
    }
    let requested = args
        .line_count
        .unwrap_or(MAX_READ_LINES)
        .min(MAX_READ_LINES);
    let path = validate_path(workspace_root, &args.path, allow_py)?;
    let (full_text, digest) = read_mission_text(&path)?;

    let lines: Vec<&str> = full_text.split_inclusive('\n').collect();
    let total_lines = lines.len();
    let start_idx = first_line.saturating_sub(1).min(total_lines);
    let end_idx = start_idx.saturating_add(requested).min(total_lines);
    let slice = &lines[start_idx..end_idx];
    let text = slice.concat();
    let truncated = end_idx < total_lines;

    Ok(ActionOutput::ScriptRead {
        path: path.relative,
        text,
        first_line,
        line_count: slice.len(),
        total_lines,
        truncated,
        digest,
    })
}

pub(crate) fn read_mission_text(path: &ValidatedPath) -> Result<(String, String), ActionError> {
    let bytes = match fs::read(&path.resolved) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(ActionError::FileNotFound {
                path: path.relative.clone(),
            });
        }
        Err(source) => {
            return Err(ActionError::Io {
                path: path.resolved.clone(),
                source,
            });
        }
    };
    ensure_size_limit(bytes.len() as u64, &path.relative)?;
    let digest = sha256_hex(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| ActionError::InvalidUtf8 {
        path: path.relative.clone(),
    })?;
    Ok((text, digest))
}

fn replace_exact_once(
    before: &str,
    old_text: &str,
    new_text: &str,
    relative: &str,
) -> Result<String, ActionError> {
    let Some(start) = before.find(old_text) else {
        return Err(ActionError::EditTextNotFound {
            path: relative.to_string(),
        });
    };
    let step = old_text.chars().next().map_or(1, char::len_utf8);
    let tail_start = start + step;
    if tail_start <= before.len() && before[tail_start..].contains(old_text) {
        let count = before.match_indices(old_text).count().max(2);
        return Err(ActionError::EditTextNotUnique {
            path: relative.to_string(),
            count,
        });
    }
    let end = start + old_text.len();
    let mut after = String::with_capacity(before.len() - old_text.len() + new_text.len());
    after.push_str(&before[..start]);
    after.push_str(new_text);
    after.push_str(&before[end..]);
    Ok(after)
}

fn check_existing_file_limits(path: &Path, relative: &str) -> Result<(), ActionError> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => {
            return Err(ActionError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    if !meta.is_file() {
        return Err(ActionError::NotAFile {
            path: relative.to_string(),
        });
    }
    ensure_size_limit(meta.len(), relative)
}

pub(crate) fn ensure_size_limit(size_bytes: u64, relative: &str) -> Result<(), ActionError> {
    if size_bytes > MAX_FILE_BYTES {
        return Err(ActionError::FileTooLarge {
            path: relative.to_string(),
            size_bytes,
            max_bytes: MAX_FILE_BYTES,
        });
    }
    Ok(())
}

fn has_reserved_component(path: &Path) -> bool {
    path.components().any(|comp| match comp {
        Component::Normal(name) => name.to_string_lossy().eq_ignore_ascii_case(RESERVED_DIR),
        _ => false,
    })
}

pub(crate) fn is_mission_extension(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        let ext = ext.to_string_lossy();
        ext.eq_ignore_ascii_case("script") || ext.eq_ignore_ascii_case("gmf")
    })
}

/// Mission extensions, plus `.py` when `allow_py` is set.
fn is_allowed_extension(path: &Path, allow_py: bool) -> bool {
    is_mission_extension(path)
        || (allow_py
            && path
                .extension()
                .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("py")))
}

pub(crate) fn format_relative_path(rel: &Path) -> String {
    rel.components()
        .filter_map(|comp| match comp {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}
