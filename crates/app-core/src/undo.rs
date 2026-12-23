//! Workspace-bounded undo stack with atomic writes and conflict checks.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

use crate::atomic_write::FileModePolicy;
use crate::audit::{Actor, sha256_hex};
use crate::dir_handle::{HandleError, Root, Staged, normal_parts};

const MAX_SYMLINK_DEPTH: usize = 40;
/// Most undo steps kept in memory; the oldest step is dropped first.
pub const MAX_UNDO_STEPS: usize = 100;
/// Most bytes of saved earlier file contents kept for undo (64 MiB).
pub const MAX_UNDO_BYTES: u64 = 64 * 1024 * 1024;

/// State of a file recorded before a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeforeState {
    Absent,
    Present { bytes: Vec<u8>, digest: String },
}

impl BeforeState {
    pub fn digest(&self) -> Option<&str> {
        match self {
            Self::Absent => None,
            Self::Present { digest, .. } => Some(digest),
        }
    }
}

/// Snapshot taken before an edit is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingChange {
    path: PathBuf,
    before: BeforeState,
}

impl PendingChange {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn before(&self) -> &BeforeState {
        &self.before
    }
}

/// Completed change that can be undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStep {
    path: PathBuf,
    before: BeforeState,
    after_digest: Option<String>,
    actor: Actor,
}

impl UndoStep {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn before(&self) -> &BeforeState {
        &self.before
    }

    pub fn after_digest(&self) -> Option<&str> {
        self.after_digest.as_deref()
    }

    /// Who made the change this step undoes.
    pub fn actor(&self) -> Actor {
        self.actor
    }
}

/// Errors returned by undo operations.
#[derive(Debug, Error)]
pub enum UndoError {
    #[error("undo stack is empty")]
    Empty,
    #[error("workspace root is not a directory: {path}")]
    InvalidWorkspace { path: PathBuf },
    #[error("path is outside the workspace: {path}")]
    OutsideWorkspace { path: PathBuf },
    #[error("path goes through a symbolic link, refused: {path}")]
    SymbolicLink { path: PathBuf },
    #[error("too many symbolic links while resolving {path}")]
    SymlinkLoop { path: PathBuf },
    #[error("file changed after the recorded step and was not overwritten: {path}")]
    Conflict {
        path: PathBuf,
        expected: Option<String>,
        actual: Option<String>,
    },
    #[error("undo I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Tracks reversible file changes inside one workspace folder.
#[derive(Debug, Clone)]
pub struct UndoStack {
    workspace_root: PathBuf,
    steps: Vec<UndoStep>,
    saved_bytes: u64,
}

impl UndoStack {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Result<Self, UndoError> {
        let raw = workspace_root.into();
        let canonical = fs::canonicalize(&raw).map_err(|source| UndoError::Io {
            path: raw.clone(),
            source,
        })?;
        if !canonical.is_dir() {
            return Err(UndoError::InvalidWorkspace { path: canonical });
        }
        Ok(Self {
            workspace_root: canonical,
            steps: Vec::new(),
            saved_bytes: 0,
        })
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn last(&self) -> Option<&UndoStep> {
        self.steps.last()
    }

    /// Discards the top step without modifying any file on disk.
    pub fn drop_last(&mut self) -> Option<UndoStep> {
        self.pop_step()
    }

    /// Captures the file state before a change after checking the workspace boundary.
    pub fn record_before(&self, path: &Path) -> Result<PendingChange, UndoError> {
        let resolved = resolve_within_workspace(&self.workspace_root, path)?;
        let before = read_before_state(&self.workspace_root, &resolved)?;
        Ok(PendingChange {
            path: resolved,
            before,
        })
    }

    /// Current bytes of a file inside the workspace, `None` when it is absent.
    pub fn current_bytes(&self, path: &Path) -> Result<Option<Vec<u8>>, UndoError> {
        read_file(&self.workspace_root, path)
    }

    /// Finalizes a previously recorded change after the file has been modified.
    /// The step is recorded as the user's change.
    pub fn commit_change(&mut self, pending: PendingChange) -> Result<UndoStep, UndoError> {
        verify_same_path(&self.workspace_root, &pending.path, pending.before.digest())?;
        let after_digest = read_digest_or_none(&self.workspace_root, &pending.path)?;
        let step = UndoStep {
            path: pending.path,
            before: pending.before,
            after_digest,
            actor: Actor::User,
        };
        self.push_step(step.clone());
        Ok(step)
    }

    /// Records the previous state, writes `contents` atomically as the user, and pushes an undo step.
    pub fn apply_write(&mut self, path: &Path, contents: &[u8]) -> Result<UndoStep, UndoError> {
        let pending = self.record_before(path)?;
        self.apply_pending_write(Actor::User, pending, contents)
    }

    /// Writes `contents` atomically for a recorded `PendingChange`. The new step records `actor`
    /// as the one who made the change.
    ///
    /// Re-checks the resolved path and file digest right before the rename so a
    /// concurrent edit returns `UndoError::Conflict` instead of being overwritten.
    pub fn apply_pending_write(
        &mut self,
        actor: Actor,
        pending: PendingChange,
        contents: &[u8],
    ) -> Result<UndoStep, UndoError> {
        verify_same_path(&self.workspace_root, &pending.path, pending.before.digest())?;
        let staged = stage_file(
            &self.workspace_root,
            &pending.path,
            contents,
            FileModePolicy::PreserveOrDefault,
        )?;
        verify_unchanged_before_rename(
            &self.workspace_root,
            &pending.path,
            pending.before.digest(),
        )?;
        commit_staged(staged, &pending.path)?;
        let step = UndoStep {
            path: pending.path,
            before: pending.before,
            after_digest: Some(sha256_hex(contents)),
            actor,
        };
        self.push_step(step.clone());
        Ok(step)
    }

    /// Undoes the most recent step.
    ///
    /// Refuses paths that now resolve outside the workspace or to a different
    /// file, and refuses to overwrite a file whose contents changed after the step.
    pub fn undo_last(&mut self) -> Result<UndoStep, UndoError> {
        let Some(step) = self.steps.last() else {
            return Err(UndoError::Empty);
        };
        verify_unchanged_before_rename(
            &self.workspace_root,
            &step.path,
            step.after_digest.as_deref(),
        )?;
        restore_before_state(&self.workspace_root, step)?;
        match self.pop_step() {
            Some(popped) => Ok(popped),
            None => Err(UndoError::Empty),
        }
    }

    /// Pushes a step, then drops the oldest steps until both limits hold.
    fn push_step(&mut self, step: UndoStep) {
        self.saved_bytes += saved_len(&step);
        self.steps.push(step);
        while self.steps.len() > MAX_UNDO_STEPS || self.saved_bytes > MAX_UNDO_BYTES {
            let oldest = self.steps.remove(0);
            self.saved_bytes -= saved_len(&oldest);
        }
    }

    fn pop_step(&mut self) -> Option<UndoStep> {
        let step = self.steps.pop()?;
        self.saved_bytes -= saved_len(&step);
        Some(step)
    }
}

/// Bytes of earlier contents that a step keeps in memory.
fn saved_len(step: &UndoStep) -> u64 {
    match &step.before {
        BeforeState::Absent => 0,
        BeforeState::Present { bytes, .. } => bytes.len() as u64,
    }
}

fn restore_before_state(workspace_root: &Path, step: &UndoStep) -> Result<(), UndoError> {
    match &step.before {
        BeforeState::Absent => {
            if step.after_digest.is_none() {
                return Ok(());
            }
            remove_file(workspace_root, &step.path)
        }
        BeforeState::Present { bytes, .. } => {
            let staged = stage_file(
                workspace_root,
                &step.path,
                bytes,
                FileModePolicy::PreserveOrDefault,
            )?;
            verify_unchanged_before_rename(
                workspace_root,
                &step.path,
                step.after_digest.as_deref(),
            )?;
            commit_staged(staged, &step.path)
        }
    }
}

/// Splits a resolved workspace path into its folder parts and file name.
fn split_path(workspace_root: &Path, path: &Path) -> Result<(Vec<OsString>, OsString), UndoError> {
    let outside = || UndoError::OutsideWorkspace {
        path: path.to_path_buf(),
    };
    let relative = path.strip_prefix(workspace_root).map_err(|_| outside())?;
    let mut parts = normal_parts(relative);
    let name = parts.pop().ok_or_else(outside)?;
    Ok((parts, name))
}

/// Maps a folder-handle error to an undo error for `path`.
fn handle_error(path: &Path, err: HandleError) -> UndoError {
    let path = path.to_path_buf();
    match err {
        HandleError::SymbolicLink => UndoError::SymbolicLink { path },
        HandleError::Changed => UndoError::Conflict {
            path,
            expected: None,
            actual: None,
        },
        HandleError::NotFound => UndoError::Io {
            path,
            source: io::Error::from(io::ErrorKind::NotFound),
        },
        HandleError::Exists => UndoError::Io {
            path,
            source: io::Error::from(io::ErrorKind::AlreadyExists),
        },
        HandleError::NotRegular => UndoError::Io {
            path,
            source: io::Error::new(io::ErrorKind::InvalidData, "not a regular file"),
        },
        HandleError::Io(source) => UndoError::Io { path, source },
    }
}

/// Reads a file through folder handles. `None` when the file or its folder is missing.
fn read_file(workspace_root: &Path, path: &Path) -> Result<Option<Vec<u8>>, UndoError> {
    let (parts, name) = split_path(workspace_root, path)?;
    let root = Root::open(workspace_root).map_err(|err| handle_error(path, err))?;
    let folder = match root.folder(&parts, false) {
        Ok(folder) => folder,
        Err(HandleError::NotFound) => return Ok(None),
        Err(err) => return Err(handle_error(path, err)),
    };
    folder
        .read(&name, u64::MAX)
        .map_err(|err| handle_error(path, err))
}

/// Writes `contents` to a temporary file beside `path`, making missing folders.
fn stage_file(
    workspace_root: &Path,
    path: &Path,
    contents: &[u8],
    policy: FileModePolicy,
) -> Result<Staged, UndoError> {
    let (parts, name) = split_path(workspace_root, path)?;
    let root = Root::open(workspace_root).map_err(|err| handle_error(path, err))?;
    let folder = root
        .folder(&parts, true)
        .map_err(|err| handle_error(path, err))?;
    folder
        .stage(&name, contents, policy)
        .map_err(|err| handle_error(path, err))
}

fn commit_staged(staged: Staged, path: &Path) -> Result<(), UndoError> {
    staged.commit().map_err(|err| handle_error(path, err))
}

/// Removes a file through folder handles. A missing file is not an error.
fn remove_file(workspace_root: &Path, path: &Path) -> Result<(), UndoError> {
    let (parts, name) = split_path(workspace_root, path)?;
    let root = Root::open(workspace_root).map_err(|err| handle_error(path, err))?;
    let folder = match root.folder(&parts, false) {
        Ok(folder) => folder,
        Err(HandleError::NotFound) => return Ok(()),
        Err(err) => return Err(handle_error(path, err)),
    };
    folder.remove(&name).map_err(|err| handle_error(path, err))
}

fn verify_same_path(
    workspace_root: &Path,
    recorded: &Path,
    expected_digest: Option<&str>,
) -> Result<(), UndoError> {
    let resolved = resolve_within_workspace(workspace_root, recorded)?;
    if resolved != recorded {
        return Err(UndoError::Conflict {
            path: recorded.to_path_buf(),
            expected: expected_digest.map(str::to_owned),
            actual: None,
        });
    }
    Ok(())
}

fn verify_unchanged_before_rename(
    workspace_root: &Path,
    recorded: &Path,
    expected_digest: Option<&str>,
) -> Result<(), UndoError> {
    verify_same_path(workspace_root, recorded, expected_digest)?;
    let actual = read_digest_or_none(workspace_root, recorded)?;
    if actual.as_deref() != expected_digest {
        return Err(UndoError::Conflict {
            path: recorded.to_path_buf(),
            expected: expected_digest.map(str::to_owned),
            actual,
        });
    }
    Ok(())
}

fn read_before_state(workspace_root: &Path, path: &Path) -> Result<BeforeState, UndoError> {
    match read_file(workspace_root, path)? {
        Some(bytes) => {
            let digest = sha256_hex(&bytes);
            Ok(BeforeState::Present { bytes, digest })
        }
        None => Ok(BeforeState::Absent),
    }
}

fn read_digest_or_none(workspace_root: &Path, path: &Path) -> Result<Option<String>, UndoError> {
    Ok(read_file(workspace_root, path)?.map(|bytes| sha256_hex(&bytes)))
}

/// Resolves `input` (including `..` and symlinks, even dangling ones) and
/// ensures the final path lies strictly inside `workspace_root`.
pub(crate) fn resolve_within_workspace(
    workspace_root: &Path,
    input: &Path,
) -> Result<PathBuf, UndoError> {
    let raw = if input.is_absolute() {
        input.to_path_buf()
    } else {
        workspace_root.join(input)
    };
    let resolved = resolve_path(raw, 0)?;
    if resolved == workspace_root || !resolved.starts_with(workspace_root) {
        return Err(UndoError::OutsideWorkspace {
            path: input.to_path_buf(),
        });
    }
    Ok(resolved)
}

fn resolve_path(path: PathBuf, depth: usize) -> Result<PathBuf, UndoError> {
    if depth > MAX_SYMLINK_DEPTH {
        return Err(UndoError::SymlinkLoop { path });
    }
    let mut resolved = PathBuf::new();
    let mut components = path.components();
    while let Some(comp) = components.next() {
        match comp {
            Component::Prefix(p) => resolved.push(p.as_os_str()),
            Component::RootDir => resolved.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                if is_symlink(&resolved)? {
                    let next = expand_symlink(&resolved, components)?;
                    return resolve_path(next, depth + 1);
                }
            }
        }
    }
    Ok(resolved)
}

fn expand_symlink(link: &Path, rest: std::path::Components<'_>) -> Result<PathBuf, UndoError> {
    let target = fs::read_link(link).map_err(|source| UndoError::Io {
        path: link.to_path_buf(),
        source,
    })?;
    let mut next = if target.is_absolute() {
        target
    } else {
        let parent = link.parent().unwrap_or_else(|| Path::new(""));
        parent.join(target)
    };
    for comp in rest {
        next.push(comp.as_os_str());
    }
    Ok(next)
}

fn is_symlink(path: &Path) -> Result<bool, UndoError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.file_type().is_symlink()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(UndoError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}
