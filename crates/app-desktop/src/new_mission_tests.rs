//! Tests for the new mission starter script and the file it is written to.

use std::fs;
use std::path::PathBuf;
use std::process;

use crate::new_mission::{
    STARTER_SCRIPT, folder_refusal, mission_path_for_choice, save_start_folder_for,
    write_starter_script,
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gmat-new-mission-{}-{name}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch folder");
    dir
}

#[test]
fn starter_script_has_one_of_each_part_and_one_propagate() {
    for line in [
        "Create Spacecraft Sat;",
        "Create ForceModel FM;",
        "Create Propagator Prop;",
        "Create ReportFile Rpt;",
        "BeginMissionSequence;",
        "Propagate Prop(Sat)",
        "Report Rpt",
    ] {
        assert!(STARTER_SCRIPT.contains(line), "missing: {line}");
    }
    assert_eq!(STARTER_SCRIPT.matches("Propagate ").count(), 1);
    assert_eq!(STARTER_SCRIPT.matches("Create Spacecraft").count(), 1);
    assert!(STARTER_SCRIPT.ends_with('\n'));
}

#[test]
fn starter_script_names_no_home_folder_or_personal_path() {
    assert!(!STARTER_SCRIPT.contains("/Users/"));
    assert!(!STARTER_SCRIPT.contains('@'));
}

#[test]
fn write_creates_the_starter_script_at_the_chosen_path() {
    let dir = scratch("create");
    let path = dir.join("New Mission.script");
    write_starter_script(&path).expect("write starter");
    assert_eq!(
        fs::read_to_string(&path).expect("read back"),
        STARTER_SCRIPT
    );
}

#[test]
fn write_replaces_a_file_the_user_chose_to_overwrite() {
    let dir = scratch("overwrite");
    let path = dir.join("Mission.script");
    fs::write(&path, "old text").expect("write old");
    write_starter_script(&path).expect("write starter");
    assert_eq!(
        fs::read_to_string(&path).expect("read back"),
        STARTER_SCRIPT
    );
}

#[test]
fn write_refuses_a_folder_at_the_chosen_path() {
    let dir = scratch("folder");
    let path = dir.join("Mission.script");
    fs::create_dir_all(&path).expect("make folder");
    assert!(write_starter_script(&path).is_err());
}

#[cfg(unix)]
#[test]
fn write_refuses_a_link_at_the_chosen_path() {
    let dir = scratch("link");
    let target = dir.join("target.script");
    fs::write(&target, "keep").expect("write target");
    let path = dir.join("Mission.script");
    std::os::unix::fs::symlink(&target, &path).expect("make link");
    assert!(write_starter_script(&path).is_err());
    assert_eq!(fs::read_to_string(&target).expect("read target"), "keep");
}

#[test]
fn a_chosen_name_gets_the_script_extension_when_it_has_none_of_ours() {
    assert_eq!(
        mission_path_for_choice(PathBuf::from("/m/Plain")),
        PathBuf::from("/m/Plain.script")
    );
    assert_eq!(
        mission_path_for_choice(PathBuf::from("/m/a.txt")),
        PathBuf::from("/m/a.txt.script")
    );
    assert_eq!(
        mission_path_for_choice(PathBuf::from("/m/a.gmf")),
        PathBuf::from("/m/a.gmf")
    );
    assert_eq!(
        mission_path_for_choice(PathBuf::from("/m/B.SCRIPT")),
        PathBuf::from("/m/B.SCRIPT")
    );
}

/// A canonical home folder with a `Documents` folder inside it, and a canonical root above it.
fn home_with_documents(name: &str) -> (PathBuf, PathBuf) {
    let root = fs::canonicalize(scratch(name)).expect("canonical root");
    let home = root.join("home");
    fs::create_dir_all(home.join("Documents")).expect("make documents");
    let home = fs::canonicalize(&home).expect("canonical home");
    (root, home)
}

#[test]
fn the_home_folder_and_the_folders_above_it_are_refused() {
    let (root, home) = home_with_documents("refusal");
    assert!(folder_refusal(&home, Some(home.as_path())).is_err());
    assert!(folder_refusal(&root, Some(home.as_path())).is_err());
    assert!(folder_refusal(PathBuf::from("/").as_path(), Some(home.as_path())).is_err());
    assert!(folder_refusal(&home.join("Documents"), Some(home.as_path())).is_ok());
}

#[test]
fn every_folder_is_refused_when_there_is_no_home_folder() {
    let (_root, home) = home_with_documents("no-home");
    assert!(folder_refusal(&home.join("Documents"), None).is_err());
}

#[test]
fn a_save_panel_starts_in_the_open_folder_then_documents_then_home() {
    let (_root, home) = home_with_documents("start");
    let project = home.join("Projects");
    fs::create_dir_all(&project).expect("make project folder");
    let project = fs::canonicalize(&project).expect("canonical project");
    assert_eq!(
        save_start_folder_for(Some(project.as_path()), Some(home.as_path())),
        project
    );
    // The home folder is refused as a mission folder, so the panel starts in Documents.
    assert_eq!(
        save_start_folder_for(Some(home.as_path()), Some(home.as_path())),
        home.join("Documents")
    );
    assert_eq!(
        save_start_folder_for(None, Some(home.as_path())),
        home.join("Documents")
    );
    assert_eq!(save_start_folder_for(None, None), PathBuf::from("/"));
}

#[test]
fn a_home_folder_without_documents_is_the_fallback_start() {
    let (_root, home) = home_with_documents("bare");
    let bare = home.join("Empty");
    fs::create_dir_all(&bare).expect("make folder");
    let bare = fs::canonicalize(&bare).expect("canonical");
    fs::remove_dir_all(home.join("Documents")).expect("remove documents");
    assert_eq!(save_start_folder_for(None, Some(home.as_path())), home);
    assert_eq!(
        save_start_folder_for(Some(bare.as_path()), Some(home.as_path())),
        bare
    );
}
