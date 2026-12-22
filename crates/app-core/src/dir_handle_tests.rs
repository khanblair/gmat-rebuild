//! Tests for folder-handle file steps: a folder swapped for a link between the
//! check and the file step. Each swap moves the real folder away first, so a
//! step that skipped the check would still reach the real files through its handle.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::action_search::run_script_search;
use crate::action_types::{ActionOutput, ScriptSearchArgs};
use crate::run_store::{RunStore, RunStoreError};
use crate::undo::{UndoError, UndoStack};

use super::set_before_file_step;

/// A scratch folder that is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("gmat-handle-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch folder");
        Self(fs::canonicalize(&root).expect("canonical scratch folder"))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Moves `folder` aside and puts a link to `target` where it was. Used as a hook.
fn swap_for_link(folder: PathBuf, target: PathBuf) -> impl FnOnce() {
    move || {
        let name = folder.file_name().expect("folder name").to_os_string();
        let mut away = name;
        away.push(".away");
        fs::rename(&folder, folder.with_file_name(away)).expect("move folder aside");
        symlink(&target, &folder).expect("link folder");
    }
}

/// Names in a folder, sorted, for before-and-after comparisons.
fn names(dir: &Path) -> Vec<OsString> {
    let mut names: Vec<OsString> = fs::read_dir(dir)
        .expect("read folder")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    names.sort();
    names
}

/// A hook that does nothing. Used to let an earlier check pass.
fn pass() {}

#[test]
fn undo_refuses_when_a_folder_becomes_a_link_before_the_file_step() {
    let scratch = Scratch::new("undo");
    let ws = scratch.path("ws");
    let outside = scratch.path("outside");
    fs::create_dir_all(ws.join("sub")).expect("workspace folder");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(ws.join("sub/a.script"), "one").expect("workspace file");
    fs::write(outside.join("a.script"), "outside").expect("outside file");

    let mut stack = UndoStack::new(&ws).expect("stack");
    stack
        .apply_write(Path::new("sub/a.script"), b"two")
        .expect("edit");
    set_before_file_step(swap_for_link(ws.join("sub"), outside.clone()));

    let result = stack.undo_last();
    assert!(
        matches!(result, Err(UndoError::SymbolicLink { .. })),
        "undo through a swapped folder must fail: {result:?}"
    );
    assert_eq!(
        fs::read_to_string(outside.join("a.script")).expect("outside file"),
        "outside"
    );
}

#[test]
fn save_refuses_when_the_run_folder_becomes_a_link_before_the_file_step() {
    let scratch = Scratch::new("runs");
    let ws = scratch.path("ws");
    let outside = scratch.path("outside");
    fs::create_dir_all(&ws).expect("workspace");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(ws.join("mission.script"), "Create Spacecraft sat;\n").expect("mission");
    fs::write(outside.join("record.json"), "outside").expect("outside record");

    let store = RunStore::open(&ws).expect("store");
    let prepared = store.create("mission.script").expect("create run");
    let run_folder = ws
        .join(crate::action_types::RESERVED_DIR)
        .join("runs")
        .join(&prepared.record.id);
    set_before_file_step(swap_for_link(run_folder, outside.clone()));

    let result = store.save(&prepared.record);
    assert!(
        matches!(result, Err(RunStoreError::SymbolicLink { .. })),
        "save through a swapped folder must fail: {result:?}"
    );
    assert_eq!(
        fs::read_to_string(outside.join("record.json")).expect("outside record"),
        "outside"
    );
}

#[test]
fn save_refuses_when_the_run_folder_is_swapped_between_stage_and_commit() {
    let scratch = Scratch::new("commit-gap");
    let ws = scratch.path("ws");
    let outside = scratch.path("outside");
    fs::create_dir_all(&ws).expect("workspace");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(ws.join("mission.script"), "Create Spacecraft sat;\n").expect("mission");

    let store = RunStore::open(&ws).expect("store");
    let prepared = store.create("mission.script").expect("create run");
    let run_folder = ws
        .join(crate::action_types::RESERVED_DIR)
        .join("runs")
        .join(&prepared.record.id);
    let moved = run_folder.with_file_name(format!("{}.away", prepared.record.id));
    let before = names(&run_folder);

    // The first check (stage) passes. The swap happens at the second check, just before the rename.
    set_before_file_step(pass);
    set_before_file_step(swap_for_link(run_folder.clone(), outside.clone()));

    let result = store.save(&prepared.record);
    assert!(
        matches!(result, Err(RunStoreError::SymbolicLink { .. })),
        "a swap before the rename must fail the save: {result:?}"
    );
    assert_eq!(
        names(&moved),
        before,
        "no temporary file may be left behind"
    );
    assert_eq!(
        names(&outside),
        Vec::<OsString>::new(),
        "nothing may be written outside the workspace"
    );
}

#[test]
fn create_refuses_when_the_runs_folder_becomes_a_link_before_the_file_step() {
    let scratch = Scratch::new("create");
    let ws = scratch.path("ws");
    let outside = scratch.path("outside");
    fs::create_dir_all(ws.join(crate::action_types::RESERVED_DIR).join("runs"))
        .expect("runs folder");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(ws.join("mission.script"), "Create Spacecraft sat;\n").expect("mission");

    let runs = ws.join(crate::action_types::RESERVED_DIR).join("runs");
    set_before_file_step(swap_for_link(runs, outside.clone()));

    let store = RunStore::open(&ws).expect("store");
    // `PreparedRun` has no Debug, so only the error is printed.
    let error = store.create("mission.script").err();
    assert!(
        matches!(error, Some(RunStoreError::SymbolicLink { .. })),
        "create through a swapped folder must fail: {error:?}"
    );
    assert_eq!(
        names(&outside),
        Vec::<OsString>::new(),
        "create must not make a run folder outside the workspace"
    );
}

#[test]
fn search_does_not_read_a_file_after_its_folder_becomes_a_link() {
    let scratch = Scratch::new("search");
    let ws = scratch.path("ws");
    let outside = scratch.path("outside");
    fs::create_dir_all(ws.join("sub")).expect("workspace folder");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(ws.join("sub/hit.script"), "needle inside").expect("workspace file");
    fs::write(outside.join("victim.script"), "needle outside").expect("outside file");

    // Checks in order: the root listing, the subfolder listing, then the file's size
    // check, which runs after the subfolder is opened and before its file is read.
    set_before_file_step(pass);
    set_before_file_step(pass);
    set_before_file_step(swap_for_link(ws.join("sub"), outside.clone()));
    let args = ScriptSearchArgs {
        query: "needle".to_string(),
    };
    match run_script_search(&ws, &args) {
        Ok(ActionOutput::ScriptSearch { matches, .. }) => {
            assert!(
                matches.is_empty(),
                "the moved folder's file must not be read through the old handle"
            );
        }
        _ => panic!("search should succeed with no matches"),
    }
}
