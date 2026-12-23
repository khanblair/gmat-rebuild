mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::*;
use updater::error::UpdateError;
use updater::install::{find_app, install, swap_bundles};
use updater::restart::restart;

const OLD: &str = "old";
const NEW: &str = "new";

/// A folder that holds an installed app, under a temp dir.
fn apps_folder(dir: &TempDir) -> std::path::PathBuf {
    let apps = dir.path().join("apps");
    fs::create_dir_all(&apps).expect("apps dir");
    apps
}

fn no_staging_left(apps: &std::path::Path) -> bool {
    fs::read_dir(apps)
        .expect("read apps")
        .filter_map(|entry| entry.ok())
        .all(|entry| !entry.file_name().to_string_lossy().starts_with(".updater-"))
}

#[test]
fn find_app_refuses_zero_apps() {
    let dir = TempDir::new("find-zero");
    let zip = make_zip(&dir, "zero.zip", &[], NEW);
    let unpacked = dir.path().join("unpacked");
    fs::create_dir_all(&unpacked).expect("unpacked");
    updater::install::unpack(&zip, &unpacked).expect("unpack");
    assert!(matches!(find_app(&unpacked), Err(UpdateError::AppCount(0))));
}

#[test]
fn find_app_refuses_two_apps() {
    let dir = TempDir::new("find-two");
    let zip = make_zip(&dir, "two.zip", &["A.app", "B.app"], NEW);
    let unpacked = dir.path().join("unpacked");
    fs::create_dir_all(&unpacked).expect("unpacked");
    updater::install::unpack(&zip, &unpacked).expect("unpack");
    assert!(matches!(find_app(&unpacked), Err(UpdateError::AppCount(2))));
}

#[test]
fn install_refuses_zip_with_no_app_and_keeps_old_bundle() {
    let dir = TempDir::new("install-zero");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    let zip = make_zip(&dir, "zero.zip", &[], NEW);
    let archive = verified_archive(&dir, &zip, VERSION_NEW);
    let result = install(&bundle, archive);
    assert!(matches!(result, Err(UpdateError::AppCount(0))));
    assert_eq!(marker_of(&bundle), OLD);
}

#[test]
fn install_refuses_zip_with_two_apps_and_keeps_old_bundle() {
    let dir = TempDir::new("install-two");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    let zip = make_zip(&dir, "two.zip", &["A.app", "B.app"], NEW);
    let archive = verified_archive(&dir, &zip, VERSION_NEW);
    let result = install(&bundle, archive);
    assert!(matches!(result, Err(UpdateError::AppCount(2))));
    assert_eq!(marker_of(&bundle), OLD);
}

#[test]
fn install_swaps_in_the_new_bundle_removes_archive_and_leaves_no_staging() {
    let dir = TempDir::new("install-swap");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    let zip = make_zip(&dir, "good.zip", &["New.app"], NEW);
    let archive = verified_archive(&dir, &zip, VERSION_NEW);
    let archive_path = archive.path().to_path_buf();
    install(&bundle, archive).expect("install");
    assert_eq!(marker_of(&bundle), NEW);
    assert!(
        !archive_path.exists(),
        "archive should be deleted after a swap"
    );
    assert!(no_staging_left(&apps));
}

#[test]
fn tampered_archive_passed_to_install_is_refused() {
    let dir = TempDir::new("install-tamper");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    let zip = make_zip(&dir, "good.zip", &["New.app"], NEW);
    let archive = verified_archive(&dir, &zip, VERSION_NEW);
    let mut bytes = fs::read(archive.path()).expect("read archive");
    bytes[0] ^= 0xff;
    fs::write(archive.path(), &bytes).expect("tamper archive");
    let result = install(&bundle, archive);
    assert!(matches!(result, Err(UpdateError::HashMismatch)));
    assert_eq!(marker_of(&bundle), OLD);
    assert!(no_staging_left(&apps));
}

#[test]
fn wrong_app_version_is_refused_and_old_bundle_intact() {
    let dir = TempDir::new("install-version");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    let zip = make_zip_with_version(&dir, "wrong.zip", &["New.app"], NEW, "0.9.9");
    let archive = verified_archive(&dir, &zip, VERSION_NEW);
    let result = install(&bundle, archive);
    assert!(matches!(result, Err(UpdateError::WrongAppVersion(_))));
    assert_eq!(marker_of(&bundle), OLD);
    assert!(no_staging_left(&apps));
}

#[test]
fn failed_swap_restores_old_bundle() {
    let dir = TempDir::new("swap-fail");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    let missing_new = apps.join("Missing.app");
    let backup = apps.join(".updater-old-test");
    let result = swap_bundles(&bundle, &missing_new, &backup);
    assert!(matches!(result, Err(UpdateError::Swap(_))));
    assert_eq!(marker_of(&bundle), OLD);
    assert!(!backup.exists());
}

#[test]
fn non_app_path_is_refused_by_install_and_restart() {
    let dir = TempDir::new("not-app");
    let apps = apps_folder(&dir);
    let plain = apps.join("Plain");
    fs::create_dir_all(&plain).expect("plain dir");
    let zip = make_zip(&dir, "good.zip", &["New.app"], NEW);
    let archive = verified_archive(&dir, &zip, VERSION_NEW);
    assert!(matches!(
        install(&plain, archive),
        Err(UpdateError::NotAppBundle)
    ));
    assert!(matches!(restart(&plain), Err(UpdateError::NotAppBundle)));
}

#[test]
fn unwritable_folder_is_refused() {
    let dir = TempDir::new("not-writable");
    let apps = apps_folder(&dir);
    let bundle = make_bundle(&apps, "Old.app", OLD);
    fs::set_permissions(&apps, fs::Permissions::from_mode(0o555)).expect("chmod");
    let probe = apps.join("probe-check");
    let writable_anyway = fs::File::create(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    let result = updater::install::check_bundle(&bundle);
    fs::set_permissions(&apps, fs::Permissions::from_mode(0o755)).expect("restore chmod");
    if writable_anyway {
        eprintln!("skipped: process can write to a read-only folder (root?)");
        return;
    }
    assert!(matches!(result, Err(UpdateError::NotWritable)));
}
