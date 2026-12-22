//! Size-based rotation and discovery of rotated audit log files.

use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::audit::AuditError;

/// Rotates `path` while preserving files beyond any gap and trimming files
/// numbered above `max_rotated_files`.
pub(crate) fn rotate_files(path: &Path, max_rotated_files: usize) -> Result<(), AuditError> {
    remove_excess_rotated(path, max_rotated_files)?;

    let first_free = (1..=max_rotated_files).find(|&idx| !rotated_path(path, idx).exists());
    let shift_limit = match first_free {
        Some(free_idx) => free_idx,
        None => {
            let oldest = rotated_path(path, max_rotated_files);
            remove_if_exists(&oldest)?;
            max_rotated_files
        }
    };

    for index in (1..shift_limit).rev() {
        let from = rotated_path(path, index);
        if from.exists() {
            let to = rotated_path(path, index + 1);
            fs::rename(&from, &to).map_err(|source| AuditError::Io { path: from, source })?;
        }
    }

    if path.exists() {
        let first = rotated_path(path, 1);
        fs::rename(path, &first).map_err(|source| AuditError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }
    Ok(())
}

/// Lists existing rotated files for `path`, sorted oldest first (highest index first).
pub(crate) fn existing_rotated_files(path: &Path) -> Result<Vec<(usize, PathBuf)>, AuditError> {
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err(AuditError::InvalidPath {
            path: path.to_path_buf(),
        });
    };
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let dir = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let prefix = format!("{file_name}.");
    let mut found = Vec::new();
    for item in fs::read_dir(dir).map_err(|source| AuditError::Io {
        path: dir.to_path_buf(),
        source,
    })? {
        let item = item.map_err(|source| AuditError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let Some(name) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Some(suffix) = name.strip_prefix(&prefix)
            && let Ok(index) = suffix.parse::<usize>()
            && index >= 1
        {
            found.push((index, item.path()));
        }
    }
    found.sort_by_key(|(index, _)| Reverse(*index));
    Ok(found)
}

/// Lists rotated files (oldest first) followed by the active file if present.
pub(crate) fn log_files_oldest_first(path: &Path) -> Result<Vec<PathBuf>, AuditError> {
    let mut files: Vec<PathBuf> = existing_rotated_files(path)?
        .into_iter()
        .map(|(_, file_path)| file_path)
        .collect();
    if path.exists() {
        files.push(path.to_path_buf());
    }
    Ok(files)
}

fn remove_excess_rotated(path: &Path, max_rotated_files: usize) -> Result<(), AuditError> {
    for (index, file_path) in existing_rotated_files(path)? {
        if index > max_rotated_files {
            fs::remove_file(&file_path).map_err(|source| AuditError::Io {
                path: file_path,
                source,
            })?;
        }
    }
    Ok(())
}

fn rotated_path(path: &Path, index: usize) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{index}"));
    PathBuf::from(name)
}

fn remove_if_exists(path: &Path) -> Result<(), AuditError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(AuditError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}
