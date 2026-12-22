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

pub(crate) fn save(path: &Path, mission: &Path, text: &str) -> Result<(), String> {
    let parent = path.parent().ok_or("Recovery folder is missing.")?;
    check_recovery_folder(parent)?;
    if !parent.exists() {
        DirBuilder::new()
            .mode(0o700)
            .create(parent)
            .map_err(|err| err.to_string())?;
    }
    check_recovery_folder(parent)?;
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
        let data = serde_json::json!({ "mission": mission, "text": text }).to_string();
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

pub(super) fn load(path: &Path, mission: &Path) -> Result<Option<String>, String> {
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
    OpenOptions::new()
        .read(true)
        .custom_flags(NO_FOLLOW)
        .open(path)
        .and_then(|mut file| file.read_to_string(&mut data))
        .map_err(|err| err.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&data).map_err(|err| err.to_string())?;
    if value.get("mission").and_then(|value| value.as_str()) != mission.to_str() {
        return Err("Recovery file belongs to another mission.".to_string());
    }
    Ok(value
        .get("text")
        .and_then(|value| value.as_str())
        .map(str::to_owned))
}

pub(crate) fn clear(path: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("Recovery folder is missing.")?;
    check_recovery_folder(parent)?;
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            Err("Recovery file is a link or non-file.".to_string())
        }
        Ok(_) => fs::remove_file(path).map_err(|err| err.to_string()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}
