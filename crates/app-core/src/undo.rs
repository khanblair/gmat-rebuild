//! Workspace-bounded undo stack with atomic writes and conflict checks.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

use crate::atomic_write::{FileModePolicy, StagedWrite};
use crate::audit::sha256_hex;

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
        let before = read_before_state(&resolved)?;
        Ok(PendingChange {
            path: resolved,
            before,
        })
    }

    /// Finalizes a previously recorded change after the file has been modified.
    pub fn commit_change(&mut self, pending: PendingChange) -> Result<UndoStep, UndoError> {
        verify_same_path(&self.workspace_root, &pending.path, pending.before.digest())?;
        let after_digest = read_digest_or_none(&pending.path)?;
        let step = UndoStep {
            path: pending.path,
            before: pending.before,
            after_digest,
        };
        self.push_step(step.clone());
        Ok(step)
    }

    /// Records the previous state, writes `contents` atomically, and pushes an undo step.
    pub fn apply_write(&mut self, path: &Path, contents: &[u8]) -> Result<UndoStep, UndoError> {
        let pending = self.record_before(path)?;
        self.apply_pending_write(pending, contents)
    }

    /// Writes `contents` atomically for a recorded `PendingChange`.
    ///
    /// Re-checks the resolved path and file digest right before the rename so a
    /// concurrent edit returns `UndoError::Conflict` instead of being overwritten.
    pub fn apply_pending_write(
        &mut self,
        pending: PendingChange,
        contents: &[u8],
    ) -> Result<UndoStep, UndoError> {
        verify_same_path(&self.workspace_root, &pending.path, pending.before.digest())?;
        let staged = StagedWrite::stage(&pending.path, contents, FileModePolicy::PreserveOrDefault)
            .map_err(|source| UndoError::Io {
                path: pending.path.clone(),
                source,
            })?;
        verify_unchanged_before_rename(
            &self.workspace_root,
            &pending.path,
            pending.before.digest(),
        )?;
        staged.commit().map_err(|source| UndoError::Io {
            path: pending.path.clone(),
            source,
        })?;
        let step = UndoStep {
            path: pending.path,
            before: pending.before,
            after_digest: Some(sha256_hex(contents)),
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
            match fs::remove_file(&step.path) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(source) => Err(UndoError::Io {
                    path: step.path.clone(),
                    source,
                }),
            }
        }
        BeforeState::Present { bytes, .. } => {
            let staged = StagedWrite::stage(&step.path, bytes, FileModePolicy::PreserveOrDefault)
                .map_err(|source| UndoError::Io {
                path: step.path.clone(),
                source,
            })?;
            verify_unchanged_before_rename(
                workspace_root,
                &step.path,
                step.after_digest.as_deref(),
            )?;
            staged.commit().map_err(|source| UndoError::Io {
                path: step.path.clone(),
                source,
            })
        }
    }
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
    let actual = read_digest_or_none(recorded)?;
    if actual.as_deref() != expected_digest {
        return Err(UndoError::Conflict {
            path: recorded.to_path_buf(),
            expected: expected_digest.map(str::to_owned),
            actual,
        });
    }
    Ok(())
}

fn read_before_state(path: &Path) -> Result<BeforeState, UndoError> {
    match fs::read(path) {
        Ok(bytes) => {
            let digest = sha256_hex(&bytes);
            Ok(BeforeState::Present { bytes, digest })
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(BeforeState::Absent),
        Err(source) => Err(UndoError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn read_digest_or_none(path: &Path) -> Result<Option<String>, UndoError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(UndoError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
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
