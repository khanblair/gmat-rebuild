//! The remembered permission mode: `bypass` or `ask`, kept in one small file of its own.
//!
//! Only the user's own clicks write the file. Any file that cannot be used (missing is fine,
//! but a link, a folder, a large file, bad JSON, an unknown version or an unknown mode) gives
//! `ask`, so a broken file never turns `bypass` on.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::atomic_write::{FileModePolicy, write_atomic};
use crate::permissions::PermissionMode;

/// Largest mode file that is read (1 KiB).
pub const MAX_MODE_FILE_BYTES: u64 = 1024;
const MODE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModeFile {
    version: u32,
    mode: String,
}

/// The text kept in the file for `mode`. Only `bypass` is kept as itself. Every other mode is
/// kept as `ask`, so a restart never turns on a mode the user did not choose to keep.
fn stored_name(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Bypass => "bypass",
        _ => "ask",
    }
}

/// Reads the remembered mode at `path`. Never fails: a missing file or any file that cannot be
/// used gives `ask`.
pub fn load(path: &Path) -> PermissionMode {
    read_mode(path).unwrap_or(PermissionMode::Ask)
}

fn read_mode(path: &Path) -> Option<PermissionMode> {
    // A linked parent folder could point into a mission folder, which must not set the mode.
    if path.parent().is_some_and(Path::is_symlink) {
        return None;
    }
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_MODE_FILE_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_MODE_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_MODE_FILE_BYTES {
        return None;
    }
    let parsed: ModeFile = serde_json::from_slice(&bytes).ok()?;
    if parsed.version != MODE_VERSION {
        return None;
    }
    match parsed.mode.as_str() {
        "bypass" => Some(PermissionMode::Bypass),
        "ask" => Some(PermissionMode::Ask),
        _ => None,
    }
}

/// Writes the remembered form of `mode` to `path`, replacing the file atomically. The file is
/// created private (0600). A failure leaves the old file in place.
pub fn save(path: &Path, mode: PermissionMode) -> io::Result<()> {
    let file = ModeFile {
        version: MODE_VERSION,
        mode: stored_name(mode).to_string(),
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(io::Error::other)?;
    write_atomic(path, &bytes, FileModePolicy::Private)
}
