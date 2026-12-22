//! Reads and lists files that a script wrote. The files are untrusted input.
//!
//! A path must be relative, with only normal parts. Every folder from the base
//! down must be a real folder, not a link. The file is opened with
//! `O_NOFOLLOW | O_NONBLOCK`: a link is refused, and a named pipe cannot block
//! the caller. A folder swapped for a link between the check and the open is
//! not caught, so callers must not rely on this module against a process that
//! is still writing to the folder.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::action_fs::format_relative_path;

/// Most entries one listing returns.
pub const MAX_LIST_ENTRIES: usize = 200;
/// Folder levels a listing goes down below its base folder.
pub const MAX_LIST_DEPTH: usize = 8;
/// Directory entries one listing looks at, folders and files alike.
pub const MAX_LIST_VISITS: usize = 10_000;

/// Errors from reading or listing files under a folder.
#[derive(Debug, Error)]
pub enum SafeFileError {
    #[error("invalid path {path}: {reason}")]
    InvalidPath { path: String, reason: &'static str },
    #[error("file not found: {path}")]
    NotFound { path: String },
    #[error("not a regular file: {path}")]
    NotRegular { path: String },
    #[error("path goes through a symbolic link, refused: {path}")]
    SymbolicLink { path: String },
    #[error("could not read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

/// One regular file found by [`list_regular_files`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedFile {
    /// Path relative to the listed folder, with `/` between parts.
    pub path: String,
    pub size_bytes: u64,
}

/// A listing. `truncated` is true when a limit cut it short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileListing {
    pub files: Vec<ListedFile>,
    pub truncated: bool,
}

/// Checks a caller's relative path. Only normal parts pass, so `..`, `.`,
/// absolute paths and NUL bytes are refused.
///
/// A `.` part is refused anywhere, including at the start. `Path::components`
/// would drop a `.` in the middle without a error, so the raw text is checked first.
pub fn relative_parts(raw: &str) -> Result<PathBuf, SafeFileError> {
    let invalid = |reason: &'static str| invalid_path(raw, reason);
    if raw.is_empty() {
        return Err(invalid("path must not be empty"));
    }
    if raw.contains('\0') {
        return Err(invalid("path must not contain NUL bytes"));
    }
    if raw.split('/').any(|part| part == ".") {
        return Err(invalid("path must not contain `.` parts"));
    }
    let mut relative = PathBuf::new();
    for part in Path::new(raw).components() {
        match part {
            Component::Normal(name) => relative.push(name),
            _ => return Err(invalid("path must be relative, with no `..` or `.` parts")),
        }
    }
    Ok(relative)
}

/// Opens `base/relative` as a regular file and returns it with its size.
/// `base` must already be a real folder. `shown` is the path the caller gave.
pub fn open_regular(
    base: &Path,
    relative: &Path,
    shown: &str,
) -> Result<(File, u64), SafeFileError> {
    let count = relative.components().count();
    if count == 0 {
        return Err(invalid_path(shown, "path must name a file"));
    }
    let mut current = base.to_path_buf();
    for (index, part) in relative.components().enumerate() {
        let Component::Normal(name) = part else {
            return Err(invalid_path(shown, "path must be relative"));
        };
        current.push(name);
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Err(SafeFileError::NotFound {
                    path: shown.to_string(),
                });
            }
            Err(source) => return Err(io_error(shown, source)),
        };
        if meta.file_type().is_symlink() {
            return Err(SafeFileError::SymbolicLink {
                path: shown.to_string(),
            });
        }
        let is_last = index + 1 == count;
        if is_last && !meta.is_file() {
            return Err(SafeFileError::NotRegular {
                path: shown.to_string(),
            });
        }
        if !is_last && !meta.is_dir() {
            return Err(invalid_path(shown, "a parent part is not a folder"));
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&current)
        .map_err(|source| match source.raw_os_error() {
            Some(libc::ELOOP) => SafeFileError::SymbolicLink {
                path: shown.to_string(),
            },
            _ => io_error(shown, source),
        })?;
    let opened = file.metadata().map_err(|source| io_error(shown, source))?;
    if !opened.is_file() {
        return Err(SafeFileError::NotRegular {
            path: shown.to_string(),
        });
    }
    Ok((file, opened.len()))
}

/// Reads at most `limit` bytes starting at `offset`.
pub fn read_chunk(
    file: &mut File,
    shown: &str,
    offset: u64,
    limit: usize,
) -> Result<Vec<u8>, SafeFileError> {
    file.seek(SeekFrom::Start(offset))
        .map_err(|source| io_error(shown, source))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(u64::try_from(limit).unwrap_or(u64::MAX))
        .read_to_end(&mut bytes)
        .map_err(|source| io_error(shown, source))?;
    Ok(bytes)
}

/// Lists the regular files under `base`, sorted by path. Links and other
/// kinds of entry are skipped, never followed. `base` must be a real folder.
pub fn list_regular_files(base: &Path) -> Result<FileListing, SafeFileError> {
    let mut listing = FileListing {
        files: Vec::new(),
        truncated: false,
    };
    let mut visits = 0;
    walk(base, base, 0, &mut visits, &mut listing)?;
    listing.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(listing)
}

fn walk(
    base: &Path,
    dir: &Path,
    depth: usize,
    visits: &mut usize,
    listing: &mut FileListing,
) -> Result<(), SafeFileError> {
    let shown = format_relative_path(dir.strip_prefix(base).unwrap_or(dir));
    let entries = fs::read_dir(dir).map_err(|source| io_error(&shown, source))?;
    for entry in entries {
        let entry = entry.map_err(|source| io_error(&shown, source))?;
        if *visits >= MAX_LIST_VISITS || listing.files.len() >= MAX_LIST_ENTRIES {
            listing.truncated = true;
            return Ok(());
        }
        *visits += 1;
        // `file_type` does not follow a link, so a link is neither a folder nor a file here.
        let file_type = entry
            .file_type()
            .map_err(|source| io_error(&shown, source))?;
        let path = entry.path();
        if file_type.is_dir() {
            if depth >= MAX_LIST_DEPTH {
                listing.truncated = true;
            } else {
                walk(base, &path, depth + 1, visits, listing)?;
            }
        } else if file_type.is_file() {
            let size_bytes = entry
                .metadata()
                .map_err(|source| io_error(&shown, source))?
                .len();
            listing.files.push(ListedFile {
                path: format_relative_path(path.strip_prefix(base).unwrap_or(&path)),
                size_bytes,
            });
        }
    }
    Ok(())
}

/// Length of `bytes` without a trailing, incomplete UTF-8 sequence.
#[must_use]
pub fn complete_prefix_len(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(4) {
        let index = bytes.len() - back;
        let byte = bytes[index];
        if byte & 0b1100_0000 == 0b1000_0000 {
            continue;
        }
        let needed = match byte {
            0x00..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => 1,
        };
        return if needed > back { index } else { bytes.len() };
    }
    bytes.len()
}

fn invalid_path(path: &str, reason: &'static str) -> SafeFileError {
    SafeFileError::InvalidPath {
        path: path.to_string(),
        reason,
    }
}

fn io_error(path: &str, source: io::Error) -> SafeFileError {
    SafeFileError::Io {
        path: path.to_string(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_keeps_whole_characters_only() {
        let e_acute = "é".as_bytes(); // two bytes
        assert_eq!(complete_prefix_len(e_acute), 2);
        assert_eq!(complete_prefix_len(&e_acute[..1]), 0);
        let euro = "€".as_bytes(); // three bytes
        assert_eq!(complete_prefix_len(&[b'a', euro[0]]), 1);
        assert_eq!(complete_prefix_len(&[b'a', euro[0], euro[1]]), 1);
        assert_eq!(complete_prefix_len(euro), 3);
    }

    #[test]
    fn relative_parts_refuses_escapes() {
        assert!(relative_parts("").is_err());
        assert!(relative_parts("../x").is_err());
        assert!(relative_parts("a/../x").is_err());
        assert!(relative_parts("/abs").is_err());
        assert!(relative_parts("./x").is_err());
        assert!(relative_parts("a/./b").is_err());
        assert!(relative_parts("a/.").is_err());
        assert_eq!(relative_parts("a/b.txt").expect("ok"), Path::new("a/b.txt"));
    }
}
