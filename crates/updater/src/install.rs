use std::fs::{self, DirBuilder, File};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::download::{VerifiedArchive, verify_archive};
use crate::error::UpdateError;
use crate::plist;

pub const DITTO_PATH: &str = "/usr/bin/ditto";

/// True when the path is an existing real folder (not a symlink) whose name ends in `.app`.
pub fn is_app_folder(path: &Path) -> bool {
    let is_app = path.extension().and_then(|ext| ext.to_str()) == Some("app");
    let is_dir = fs::symlink_metadata(path)
        .map(|meta| meta.is_dir())
        .unwrap_or(false);
    is_app && is_dir
}

/// Checks the bundle path and that its folder is writable. Returns the folder.
pub fn check_bundle(bundle: &Path) -> Result<PathBuf, UpdateError> {
    if !is_app_folder(bundle) {
        return Err(UpdateError::NotAppBundle);
    }
    let parent = bundle
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or(UpdateError::NotAppBundle)?;
    let probe = parent.join(format!(".updater-probe-{}", crate::unique_suffix()));
    File::create_new(&probe).map_err(|_| UpdateError::NotWritable)?;
    let _ = fs::remove_file(&probe);
    Ok(parent.to_path_buf())
}

/// Installs a verified archive over the running bundle. The archive is checked again on disk
/// before it is unpacked. The app's version must match the manifest. The old bundle is kept
/// until the new one is in place, and put back if the swap fails. The archive is deleted
/// after a successful swap. Staging happens in the bundle's own folder so that both moves
/// stay on one volume.
pub fn install(bundle: &Path, archive: VerifiedArchive) -> Result<(), UpdateError> {
    let parent = check_bundle(bundle)?;
    verify_archive(archive.path(), archive.manifest())?;
    let suffix = crate::unique_suffix();
    let staging = parent.join(format!(".updater-stage-{suffix}"));
    DirBuilder::new().mode(0o700).create(&staging)?;
    let backup = parent.join(format!(".updater-old-{suffix}"));
    let result = unpack_and_swap(bundle, &archive, &staging, &backup);
    let _ = fs::remove_dir_all(&staging);
    result?;
    let _ = fs::remove_file(archive.path());
    Ok(())
}

fn unpack_and_swap(
    bundle: &Path,
    archive: &VerifiedArchive,
    staging: &Path,
    backup: &Path,
) -> Result<(), UpdateError> {
    unpack(archive.path(), staging)?;
    let new_app = find_app(staging)?;
    check_app_version(&new_app, &archive.manifest().version)?;
    swap_bundles(bundle, &new_app, backup)?;
    let _ = fs::remove_dir_all(backup);
    Ok(())
}

/// Refuses an app whose `CFBundleShortVersionString` is not the expected version.
pub fn check_app_version(app: &Path, expected: &str) -> Result<(), UpdateError> {
    let info = app.join("Contents").join("Info.plist");
    let xml = fs::read_to_string(&info)
        .map_err(|err| UpdateError::WrongAppVersion(format!("Info.plist not readable: {err}")))?;
    let found = plist::string_value(&xml, "CFBundleShortVersionString").ok_or_else(|| {
        UpdateError::WrongAppVersion("Info.plist has no CFBundleShortVersionString".into())
    })?;
    if found == expected {
        Ok(())
    } else {
        Err(UpdateError::WrongAppVersion(format!(
            "app says {found}, manifest says {expected}"
        )))
    }
}

/// Unpacks a zip with `ditto`. Arguments go to the process directly, never through a shell.
pub fn unpack(archive: &Path, dest: &Path) -> Result<(), UpdateError> {
    let output = Command::new(DITTO_PATH)
        .arg("-x")
        .arg("-k")
        .arg(archive)
        .arg(dest)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(UpdateError::Unpack(text))
}

/// The one `.app` folder at the top of `dir`. Zero or several is an error.
pub fn find_app(dir: &Path) -> Result<PathBuf, UpdateError> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let is_bundle = path.extension().and_then(|ext| ext.to_str()) == Some("app");
        if is_bundle && entry.file_type()?.is_dir() {
            apps.push(path);
        }
    }
    if apps.len() == 1 {
        Ok(apps.remove(0))
    } else {
        Err(UpdateError::AppCount(apps.len()))
    }
}

/// Moves the old bundle to `backup`, then the new app to `bundle`. If the second move fails,
/// the old bundle is moved back. The backup is removed by the caller after success.
pub fn swap_bundles(bundle: &Path, new_app: &Path, backup: &Path) -> Result<(), UpdateError> {
    fs::rename(bundle, backup)
        .map_err(|err| UpdateError::Swap(format!("old app not moved: {err}")))?;
    if let Err(err) = fs::rename(new_app, bundle) {
        return match fs::rename(backup, bundle) {
            Ok(()) => Err(UpdateError::Swap(format!(
                "new app not moved, old app restored: {err}"
            ))),
            Err(restore_err) => Err(UpdateError::Swap(format!(
                "new app not moved ({err}) and restore failed ({restore_err}); old app is at {}",
                backup.display()
            ))),
        };
    }
    Ok(())
}
