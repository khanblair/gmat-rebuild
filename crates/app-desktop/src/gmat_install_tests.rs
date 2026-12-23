use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    GmatInstall, check_install, locate, read_saved_choice, samples_dir, save_choice, search,
    version_in_name,
};

/// A fresh folder for one test. Any earlier run with the same name is removed first.
fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("gmat-install-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("scratch folder");
    root
}

/// A folder with the data a valid install needs: a file under each of the two data folders.
fn make_install(parent: &Path, name: &str) -> PathBuf {
    let install = parent.join(name);
    let data = install.join("data");
    fs::create_dir_all(data.join("planetary_ephem")).expect("ephem");
    fs::create_dir_all(data.join("gravity")).expect("gravity");
    fs::write(data.join("planetary_ephem").join("de.bsp"), b"ephem").expect("ephem file");
    fs::write(data.join("gravity").join("egm96.grv"), b"gravity").expect("gravity file");
    install
}

/// A folder skeleton with the data folders but no files in them.
fn make_skeleton(parent: &Path, name: &str) -> PathBuf {
    let install = parent.join(name);
    fs::create_dir_all(install.join("data").join("planetary_ephem")).expect("ephem");
    fs::create_dir_all(install.join("data").join("gravity")).expect("gravity");
    install
}

#[test]
fn version_token_is_read_from_a_folder_name() {
    assert_eq!(version_in_name("GMAT R2026a").as_deref(), Some("R2026a"));
    assert_eq!(
        version_in_name("GMAT-R2025b-mac").as_deref(),
        Some("R2025b")
    );
    assert_eq!(version_in_name("GMAT"), None);
    assert_eq!(version_in_name("GMAT R2026"), None);
}

#[test]
fn a_saved_choice_that_is_valid_is_found() {
    let root = scratch("saved");
    let install = make_install(&root, "GMAT R2026a");
    let found = locate(None, Some(install.as_path()), &[]);
    assert_eq!(found, GmatInstall::Found(install));
}

#[test]
fn the_environment_override_is_found_and_skips_the_search() {
    let root = scratch("env");
    let install = make_install(&root, "my-gmat");
    let env = OsString::from(&install);
    let other = make_install(&root.join("apps"), "GMAT R2026a");
    let found = locate(Some(env.as_os_str()), None, &[root.join("apps")]);
    assert_eq!(found, GmatInstall::Found(install));
    assert_ne!(found, GmatInstall::Found(other));
}

#[test]
fn an_empty_environment_value_is_ignored() {
    let root = scratch("env-empty");
    let install = make_install(&root.join("apps"), "GMAT R2026a");
    let env = OsString::new();
    let found = locate(Some(env.as_os_str()), None, &[root.join("apps")]);
    assert_eq!(found, GmatInstall::Found(install));
}

#[test]
fn an_r2026a_folder_in_a_search_folder_is_found() {
    let root = scratch("search");
    let apps = root.join("Applications");
    fs::create_dir_all(&apps).expect("apps");
    let install = make_install(&apps, "GMAT R2026a");
    let found = locate(None, None, std::slice::from_ref(&apps));
    assert_eq!(found, GmatInstall::Found(install));
}

#[test]
fn no_install_anywhere_is_missing() {
    let root = scratch("missing");
    let apps = root.join("Applications");
    fs::create_dir_all(&apps).expect("apps");
    fs::create_dir_all(apps.join("Safari.app")).expect("other app");
    let found = locate(None, None, &[apps, root.join("absent")]);
    assert_eq!(found, GmatInstall::Missing);
    assert!(found.message().is_some());
}

#[test]
fn another_version_is_refused_and_its_name_is_in_the_message() {
    let root = scratch("wrong");
    let apps = root.join("Applications");
    fs::create_dir_all(&apps).expect("apps");
    make_install(&apps, "GMAT R2025b");
    let found = locate(None, None, &[apps]);
    assert_eq!(
        found,
        GmatInstall::WrongVersion {
            name: "GMAT R2025b".to_owned()
        }
    );
    let message = found.message().unwrap_or_default();
    assert!(message.contains("GMAT R2025b"), "message: {message}");
}

#[test]
fn a_valid_install_wins_over_another_version() {
    let root = scratch("wrong-and-right");
    let apps = root.join("Applications");
    fs::create_dir_all(&apps).expect("apps");
    make_install(&apps, "GMAT R2025b");
    let install = make_install(&apps, "GMAT R2026a");
    assert_eq!(search(&[apps]), GmatInstall::Found(install));
}

#[test]
fn a_saved_choice_of_another_version_is_refused() {
    let root = scratch("saved-wrong");
    let install = make_install(&root, "GMAT R2024a");
    let found = check_install(&install);
    assert!(
        matches!(found, GmatInstall::WrongVersion { .. }),
        "{found:?}"
    );
}

#[test]
fn an_empty_skeleton_without_files_is_invalid() {
    let root = scratch("skeleton");
    let skeleton = make_skeleton(&root, "GMAT R2026a");
    assert!(
        matches!(check_install(&skeleton), GmatInstall::Invalid { .. }),
        "an empty skeleton must not count as an install"
    );
}

#[test]
fn a_file_nested_below_the_data_folders_counts() {
    let root = scratch("nested");
    let skeleton = make_skeleton(&root, "GMAT R2026a");
    fs::write(
        skeleton.join("data").join("planetary_ephem").join("de.bsp"),
        b"ephem",
    )
    .expect("ephem file");
    let deep = skeleton.join("data").join("gravity").join("earth");
    fs::create_dir_all(&deep).expect("nested folder");
    fs::write(deep.join("EGM2008.cof"), b"coefficients").expect("nested file");
    assert_eq!(
        check_install(&skeleton),
        GmatInstall::Found(skeleton.clone())
    );
}

#[test]
fn a_folder_without_the_data_is_invalid() {
    let root = scratch("invalid");
    let folder = root.join("GMAT R2026a");
    fs::create_dir_all(folder.join("data")).expect("data only");
    let found = locate(None, Some(folder.as_path()), &[]);
    match found {
        GmatInstall::Invalid { path, reason } => {
            assert_eq!(path, folder);
            assert!(reason.contains("planetary_ephem"), "reason: {reason}");
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn a_saved_choice_that_no_longer_exists_is_invalid_not_searched_past() {
    let root = scratch("stale");
    let apps = root.join("Applications");
    make_install(&apps, "GMAT R2026a");
    let stale = root.join("moved-away");
    let found = locate(None, Some(stale.as_path()), &[apps]);
    assert!(matches!(found, GmatInstall::Invalid { .. }), "{found:?}");
}

#[test]
fn the_saved_choice_round_trips_through_its_file() {
    let root = scratch("choice");
    let file = root.join("settings").join("gmat-install.txt");
    assert_eq!(read_saved_choice(&file), None);
    let install = make_install(&root, "GMAT R2026a");
    save_choice(&file, &install).expect("save");
    assert_eq!(read_saved_choice(&file), Some(install));
}

#[test]
fn samples_are_in_the_install_folder() {
    let install = Path::new("/Applications/GMAT R2026a");
    assert_eq!(
        samples_dir(install),
        Path::new("/Applications/GMAT R2026a/samples")
    );
}
