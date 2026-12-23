//! Private script recovery for quits started outside the window's Quit action.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);
// macOS O_NOFOLLOW. A changed final path cannot redirect a read or write.
const NO_FOLLOW: i32 = 0x100;
const FALLBACK_FOLDER: &str = "recovery-fallback";

struct RecoveryCopy {
    text: String,
    revision: u64,
}

pub(crate) fn recovery_path(audit_path: &Path, mission: &Path) -> Option<PathBuf> {
    if !audit_path.is_absolute() || !mission.is_absolute() {
        return None;
    }
    let root = audit_path.parent()?;
    let digest = mission
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    Some(root.join("recovery").join(format!("{digest:016x}.json")))
}

/// Finds recovery copies for files under the mission workspace. Paths are verified against
/// their hashed recovery names and existing regular files before a pane is opened.
pub(crate) fn files_to_offer(audit: &Path, workspace: &Path, mission: &Path) -> Vec<PathBuf> {
    let Some(primary) = audit.parent().map(|root| root.join("recovery")) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for folder in [
        primary.clone(),
        audit.parent().unwrap().join(FALLBACK_FOLDER),
    ] {
        if check_recovery_folder(&folder).is_err() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten().take(512) {
            if let Some(file) = recovery_candidate(&entry.path(), audit, workspace, mission)
                && !files.contains(&file)
            {
                files.push(file);
            }
        }
    }
    files.sort();
    files.truncate(7);
    files
}

fn recovery_candidate(
    path: &Path,
    audit: &Path,
    workspace: &Path,
    mission: &Path,
) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return None;
    }
    let mut data = String::new();
    OpenOptions::new()
        .read(true)
        .custom_flags(NO_FOLLOW)
        .open(path)
        .ok()?
        .take(16 * 1024 * 1024 + 1)
        .read_to_string(&mut data)
        .ok()?;
    let value: serde_json::Value = serde_json::from_str(&data).ok()?;
    let file = fs::canonicalize(value.get("mission")?.as_str()?).ok()?;
    if file == mission || !file.starts_with(workspace) {
        return None;
    }
    let listed = file
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["py", "script", "gmf"]
                .iter()
                .any(|want| ext.eq_ignore_ascii_case(want))
        });
    if !listed || recovery_path(audit, &file)?.file_name() != path.file_name() {
        return None;
    }
    let primary = audit.parent()?.join("recovery").join(path.file_name()?);
    load(&primary, &file).ok().flatten()?;
    Some(file)
}

fn check_recovery_folder(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("Recovery path is not absolute.".to_string());
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            Err("Recovery folder is a link or non-folder.".to_string())
        }
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}

fn fallback_path(path: &Path) -> Option<PathBuf> {
    let file_name = path.file_name()?;
    let root = path.parent()?.parent()?;
    Some(root.join(FALLBACK_FOLDER).join(file_name))
}

fn save_at(path: &Path, mission: &Path, text: &str, revision: u64) -> Result<(), String> {
    let parent = path.parent().ok_or("Recovery folder is missing.")?;
    check_recovery_folder(parent)?;
    if !parent.exists() {
        DirBuilder::new()
            .mode(0o700)
            .create(parent)
            .map_err(|err| err.to_string())?;
    }
    check_recovery_folder(parent)?;
    if fs::symlink_metadata(parent)
        .map_err(|err| err.to_string())?
        .permissions()
        .mode()
        & 0o200
        == 0
    {
        return Err("Recovery folder is not writable by its owner.".to_string());
    }
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
        .map_err(|err| err.to_string())?;
    let temp = parent.join(format!(
        ".tmp-{}-{}",
        std::process::id(),
        NEXT_FILE.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(NO_FOLLOW)
            .open(&temp)
            .map_err(|err| err.to_string())?;
        let data = serde_json::json!({ "mission": mission, "text": text, "revision": revision })
            .to_string();
        file.write_all(data.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|err| err.to_string())?;
        if let Ok(meta) = fs::symlink_metadata(path)
            && (meta.file_type().is_symlink() || !meta.is_file())
        {
            return Err("Recovery file is a link or non-file.".to_string());
        }
        fs::rename(&temp, path).map_err(|err| err.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(crate) fn save(path: &Path, mission: &Path, text: &str) -> Result<(), String> {
    let fallback = fallback_path(path);
    let revision = [Some(path), fallback.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(|path| load_at(path, mission).ok().flatten())
        .map(|copy| copy.revision)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("Recovery revision is exhausted.")?;
    let first_error = match save_at(path, mission, text, revision) {
        Ok(()) => return fallback.map_or(Ok(()), |path| clear_at(&path)),
        Err(error) => error,
    };
    let Some(fallback) = fallback else {
        return Err(first_error);
    };
    save_at(&fallback, mission, text, revision)
        .map_err(|error| format!("{first_error}; fallback recovery write failed: {error}"))
}

fn load_at(path: &Path, mission: &Path) -> Result<Option<RecoveryCopy>, String> {
    let parent = path.parent().ok_or("Recovery folder is missing.")?;
    check_recovery_folder(parent)?;
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.to_string()),
    };
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err("Recovery file is not a regular file.".to_string());
    }
    let mut data = String::new();
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(NO_FOLLOW)
        .open(path)
        .map_err(|err| err.to_string())?;
    file.read_to_string(&mut data)
        .map_err(|err| err.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&data).map_err(|err| err.to_string())?;
    if value.get("mission").and_then(|value| value.as_str()) != mission.to_str() {
        return Err("Recovery file belongs to another mission.".to_string());
    }
    Ok(value
        .get("text")
        .and_then(|value| value.as_str())
        .map(|text| RecoveryCopy {
            text: text.to_owned(),
            revision: value
                .get("revision")
                .and_then(|value| value.as_u64())
                .unwrap_or(0),
        }))
}

pub(super) fn load(path: &Path, mission: &Path) -> Result<Option<String>, String> {
    let first = load_at(path, mission);
    let fallback = fallback_path(path).map_or(Ok(None), |path| load_at(&path, mission));
    match (first, fallback) {
        (Ok(Some(primary)), Ok(Some(fallback))) => {
            let newest = if fallback.revision >= primary.revision {
                fallback
            } else {
                primary
            };
            Ok(Some(newest.text))
        }
        (_, Ok(Some(copy))) => Ok(Some(copy.text)),
        (Ok(Some(copy)), Ok(None) | Err(_)) => Ok(Some(copy.text)),
        (Ok(None), Ok(None)) => Ok(None),
        (Err(error), Ok(None)) | (Ok(None), Err(error)) => Err(error),
        (Err(primary), Err(fallback)) => Err(format!(
            "{primary}; fallback recovery read failed: {fallback}"
        )),
    }
}

fn clear_at(path: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("Recovery folder is missing.")?;
    check_recovery_folder(parent)?;
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            Err("Recovery file is a link or non-file.".to_string())
        }
        Ok(_) => {
            if fs::symlink_metadata(parent)
                .map_err(|err| err.to_string())?
                .permissions()
                .mode()
                & 0o200
                == 0
            {
                return Err("Recovery folder is not writable by its owner.".to_string());
            }
            fs::remove_file(path).map_err(|err| err.to_string())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}

pub(crate) fn clear(path: &Path) -> Result<(), String> {
    let primary = clear_at(path);
    let fallback = fallback_path(path).map_or(Ok(()), |path| clear_at(&path));
    match (primary, fallback) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(primary), Err(fallback)) => Err(format!(
            "{primary}; fallback recovery clear failed: {fallback}"
        )),
    }
}
