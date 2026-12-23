//! Round trip of a nested mission command: an edit through `sequence.set` changes only that line
//! of the script, and the tree reads the new text back from the saved file.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};

use crate::mission_ops::{ListedCommand, edit_write, fetch_listing, listed_at, run_write};

const FIXTURE: &str = "sequence-nested.script";
const MISSION: &str = "mission.script";
/// The `Achieve` in the fixture sits under `If`, `While` and `Target`. Only its tolerance changes.
const NEW_TEXT: &str = "Achieve DC(Sat.ECC = 0, {Tolerance = 0.05});";

static NESTED_COUNTER: AtomicU64 = AtomicU64::new(0);

struct NestedEnv {
    root: PathBuf,
    workspace: PathBuf,
    mission: PathBuf,
    audit_path: PathBuf,
}

impl NestedEnv {
    fn new() -> Self {
        let id = NESTED_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!("gmat-desktop-nested-{}-{id}", process::id()));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create temp workspace");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(FIXTURE);
        let mission = workspace.join(MISSION);
        fs::copy(&fixture, &mission).expect("copy fixture script into workspace");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            workspace,
            mission,
            audit_path,
        }
    }

    fn session(&self) -> ActionSession {
        let audit = Arc::new(
            AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit log"),
        );
        ActionSession::new(&self.workspace, audit).expect("action session")
    }
}

impl Drop for NestedEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The tree path of the first command with `kind`, at any depth, in `sequence.list` order.
fn find_path(commands: &[ListedCommand], kind: &str) -> Option<Vec<usize>> {
    for (index, command) in commands.iter().enumerate() {
        if command.kind == kind {
            return Some(vec![index]);
        }
        if let Some(mut rest) = find_path(&command.children, kind) {
            rest.insert(0, index);
            return Some(rest);
        }
    }
    None
}

fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

#[test]
fn nested_achieve_edit_saves_and_no_other_line_changes() {
    let env = NestedEnv::new();
    let original = fs::read_to_string(&env.mission).expect("read fixture");
    let session = env.session();
    let listing = fetch_listing(&session, MISSION).expect("list mission");
    let path = find_path(&listing.commands, "Achieve").expect("an Achieve in the mission");
    assert!(
        path.len() >= 3,
        "Achieve should sit at least two blocks deep, path {path:?}"
    );
    let command = listed_at(&listing.commands, &path).expect("command at path");
    let write = edit_write(command, NEW_TEXT).expect("nested command is editable");
    run_write(&session, MISSION, &listing.digest, &write).expect("sequence.set saves the edit");

    let saved = fs::read_to_string(&env.mission).expect("read saved script");
    let before: Vec<&str> = original.lines().collect();
    let after: Vec<&str> = saved.lines().collect();
    assert_eq!(after.len(), before.len(), "line count changed");
    let changed: Vec<usize> = (0..before.len())
        .filter(|&index| before[index] != after[index])
        .collect();
    assert_eq!(
        changed,
        vec![command.line - 1],
        "only the edited line may change"
    );
    let edited_line = after[command.line - 1];
    assert_eq!(edited_line.trim_start(), NEW_TEXT);
    assert_eq!(indent(edited_line), indent(before[command.line - 1]));

    let relisted = fetch_listing(&session, MISSION).expect("list saved mission");
    let edited = listed_at(&relisted.commands, &path).expect("same path after save");
    assert_eq!(edited.kind, "Achieve");
    assert!(
        edited.text.contains("Tolerance = 0.05"),
        "tree text: {}",
        edited.text
    );
}
