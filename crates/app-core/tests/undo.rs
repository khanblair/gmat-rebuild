use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::audit::Actor;
use app_core::undo::{BeforeState, UndoError, UndoStack};

static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "gmat-rebuild-undo-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn has_temp_files(dir: &Path) -> bool {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .any(|name| name.starts_with(".gmat-tmp-"))
}

#[test]
fn undo_restores_modified_file_and_removes_created_file() {
    let ws = TempDir::new("basic");
    let mission = ws.0.join("mission.script");
    let created = ws.0.join("nested/new.script");
    fs::write(&mission, b"initial\n").expect("write initial mission");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");

    let edit_step = stack
        .apply_write(Path::new("mission.script"), b"modified\n")
        .expect("apply edit");
    assert!(matches!(edit_step.before(), BeforeState::Present { .. }));
    assert_eq!(fs::read(&mission).unwrap(), b"modified\n");

    let create_step = stack
        .apply_write(Path::new("nested/new.script"), b"created\n")
        .expect("apply create");
    assert_eq!(create_step.before(), &BeforeState::Absent);
    assert!(created.exists());

    stack.undo_last().expect("undo create");
    assert!(!created.exists());

    stack.undo_last().expect("undo edit");
    assert_eq!(fs::read(&mission).unwrap(), b"initial\n");
    assert!(stack.is_empty());
    assert!(!has_temp_files(&ws.0));
}

#[test]
fn undo_restores_deleted_file() {
    let ws = TempDir::new("delete");
    let file = ws.0.join("orbit.script");
    fs::write(&file, b"keep me\n").expect("write initial file");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    let pending = stack
        .record_before(Path::new("orbit.script"))
        .expect("record before");
    fs::remove_file(&file).expect("delete file");
    stack.commit_change(pending).expect("commit delete");

    assert!(!file.exists());
    stack.undo_last().expect("undo delete");
    assert_eq!(fs::read(&file).unwrap(), b"keep me\n");
}

#[test]
fn undo_absent_before_and_after_does_not_block_later_steps() {
    let ws = TempDir::new("absent-noop");
    let mission = ws.0.join("mission.script");
    fs::write(&mission, b"original\n").expect("write original");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    stack
        .apply_write(Path::new("mission.script"), b"edited\n")
        .expect("edit mission");

    // Record and commit a path whose file was never created.
    let pending = stack
        .record_before(Path::new("never_created.script"))
        .expect("record absent");
    stack.commit_change(pending).expect("commit absent");

    stack.undo_last().expect("undo absent step must succeed");
    stack
        .undo_last()
        .expect("earlier step must still undo cleanly");
    assert_eq!(fs::read(&mission).unwrap(), b"original\n");
    assert!(stack.is_empty());
}

#[test]
fn drop_last_unblocks_stack_after_conflict() {
    let ws = TempDir::new("drop-last");
    let first = ws.0.join("a.script");
    let second = ws.0.join("b.script");
    fs::write(&first, b"a-v1\n").expect("write a");
    fs::write(&second, b"b-v1\n").expect("write b");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    stack
        .apply_write(Path::new("a.script"), b"a-v2\n")
        .expect("edit a");
    stack
        .apply_write(Path::new("b.script"), b"b-v2\n")
        .expect("edit b");

    fs::write(&second, b"b-user-edit\n").expect("external edit on b");
    assert!(matches!(stack.undo_last(), Err(UndoError::Conflict { .. })));

    let dropped = stack.drop_last().expect("drop conflicted top step");
    assert!(dropped.path().ends_with("b.script"));
    assert_eq!(fs::read(&second).unwrap(), b"b-user-edit\n");

    stack.undo_last().expect("undo remaining step");
    assert_eq!(fs::read(&first).unwrap(), b"a-v1\n");
    assert!(stack.drop_last().is_none());
}

#[test]
fn undo_refuses_to_overwrite_file_changed_after_step() {
    let ws = TempDir::new("conflict");
    let mission = ws.0.join("mission.script");
    fs::write(&mission, b"v1\n").expect("write v1");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    stack
        .apply_write(Path::new("mission.script"), b"v2\n")
        .expect("write v2");

    fs::write(&mission, b"v3-user-edit\n").expect("write v3");

    let err = stack.undo_last().expect_err("must report conflict");
    assert!(matches!(err, UndoError::Conflict { .. }));
    assert_eq!(fs::read(&mission).unwrap(), b"v3-user-edit\n");
    assert_eq!(stack.len(), 1);
}

#[test]
fn undo_refuses_to_delete_created_file_changed_after_step() {
    let ws = TempDir::new("conflict-created");
    let created = ws.0.join("new.script");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    stack
        .apply_write(Path::new("new.script"), b"v1\n")
        .expect("create v1");

    fs::write(&created, b"v2-user-edit\n").expect("edit created file");

    let err = stack.undo_last().expect_err("must report conflict");
    assert!(matches!(err, UndoError::Conflict { .. }));
    assert_eq!(fs::read(&created).unwrap(), b"v2-user-edit\n");
}

#[test]
fn apply_pending_write_conflicts_when_file_changes_before_rename() {
    let ws = TempDir::new("pending-conflict");
    let mission = ws.0.join("mission.script");
    fs::write(&mission, b"v1\n").expect("write v1");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    let pending = stack
        .record_before(Path::new("mission.script"))
        .expect("record before");

    // Simulate another edit landing between record_before and the rename.
    fs::write(&mission, b"concurrent-edit\n").expect("concurrent write");

    let err = stack
        .apply_pending_write(Actor::User, pending, b"stale-write\n")
        .expect_err("must report conflict");
    assert!(matches!(err, UndoError::Conflict { .. }));
    assert_eq!(fs::read(&mission).unwrap(), b"concurrent-edit\n");
    assert!(stack.is_empty());
    assert!(!has_temp_files(&ws.0));

    // Also refuse when a file was absent at record_before and created before rename.
    let pending_new = stack
        .record_before(Path::new("raced.script"))
        .expect("record absent");
    fs::write(ws.0.join("raced.script"), b"created-elsewhere\n").expect("create raced");
    let err = stack
        .apply_pending_write(Actor::User, pending_new, b"our-create\n")
        .expect_err("must report conflict on raced create");
    assert!(matches!(err, UndoError::Conflict { .. }));
    assert_eq!(
        fs::read(ws.0.join("raced.script")).unwrap(),
        b"created-elsewhere\n"
    );
    assert!(!has_temp_files(&ws.0));
}

#[test]
fn undo_refuses_paths_outside_workspace_via_parent_dir_and_absolute() {
    let parent = TempDir::new("escape");
    let ws_dir = parent.0.join("ws");
    let outside_file = parent.0.join("outside.script");
    fs::create_dir_all(&ws_dir).expect("create ws");
    fs::write(&outside_file, b"untouched\n").expect("write outside");

    let mut stack = UndoStack::new(&ws_dir).expect("create undo stack");

    assert!(matches!(
        stack.apply_write(Path::new("../outside.script"), b"bad"),
        Err(UndoError::OutsideWorkspace { .. })
    ));
    assert!(matches!(
        stack.record_before(Path::new("sub/../../outside.script")),
        Err(UndoError::OutsideWorkspace { .. })
    ));
    assert!(matches!(
        stack.apply_write(&outside_file, b"bad"),
        Err(UndoError::OutsideWorkspace { .. })
    ));
    assert!(matches!(
        stack.record_before(&ws_dir),
        Err(UndoError::OutsideWorkspace { .. })
    ));
    assert_eq!(fs::read(&outside_file).unwrap(), b"untouched\n");
}

#[cfg(unix)]
#[test]
fn undo_refuses_paths_outside_workspace_through_symlinks() {
    use std::os::unix::fs::symlink;

    let parent = TempDir::new("symlink");
    let ws_dir = parent.0.join("ws");
    let outside_dir = parent.0.join("outside");
    let outside_file = outside_dir.join("secret.script");
    fs::create_dir_all(&ws_dir).expect("create ws");
    fs::create_dir_all(&outside_dir).expect("create outside");
    fs::write(&outside_file, b"untouched\n").expect("write outside");

    symlink(&outside_file, ws_dir.join("file_link")).expect("symlink file");
    symlink(&outside_dir, ws_dir.join("dir_link")).expect("symlink dir");
    symlink(outside_dir.join("future.script"), ws_dir.join("dangling")).expect("symlink dangling");
    let sub = ws_dir.join("sub");
    fs::create_dir_all(&sub).expect("create sub");
    symlink("../../outside/secret.script", sub.join("rel_link")).expect("symlink relative");

    let mut stack = UndoStack::new(&ws_dir).expect("create undo stack");

    for bad_path in [
        "file_link",
        "dir_link/secret.script",
        "dir_link/new.script",
        "dangling",
        "sub/rel_link",
    ] {
        assert!(
            matches!(
                stack.apply_write(Path::new(bad_path), b"bad"),
                Err(UndoError::OutsideWorkspace { .. })
            ),
            "expected OutsideWorkspace for {bad_path}"
        );
    }

    stack
        .apply_write(Path::new("swap.script"), b"inside\n")
        .expect("write inside");
    fs::remove_file(ws_dir.join("swap.script")).expect("remove real file");
    symlink(&outside_file, ws_dir.join("swap.script")).expect("replace with symlink");
    assert!(matches!(
        stack.undo_last(),
        Err(UndoError::OutsideWorkspace { .. })
    ));

    assert_eq!(fs::read(&outside_file).unwrap(), b"untouched\n");
    assert!(!outside_dir.join("new.script").exists());
    assert!(!outside_dir.join("future.script").exists());
}

#[cfg(unix)]
#[test]
fn symlink_to_other_workspace_file_conflicts_on_commit_and_undo() {
    use std::os::unix::fs::symlink;

    let ws = TempDir::new("symlink-inside");
    let a = ws.0.join("a.script");
    let b = ws.0.join("b.script");
    fs::write(&a, b"a-orig\n").expect("write a");
    fs::write(&b, b"shared\n").expect("write b");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");

    // commit_change must conflict if recorded path was swapped for a symlink to b.
    let pending = stack
        .record_before(Path::new("a.script"))
        .expect("record before");
    fs::remove_file(&a).expect("remove a");
    symlink(&b, &a).expect("symlink a -> b");
    assert!(matches!(
        stack.commit_change(pending),
        Err(UndoError::Conflict { .. })
    ));
    assert_eq!(fs::read(&b).unwrap(), b"shared\n");

    // undo_last must conflict if tracked file was swapped for a symlink to b,
    // even when b holds the exact same post-edit bytes as a.
    fs::remove_file(&a).expect("remove symlink a");
    fs::write(&a, b"a-orig\n").expect("restore real a");
    stack
        .apply_write(Path::new("a.script"), b"shared\n")
        .expect("edit a");
    fs::remove_file(&a).expect("remove a before undo");
    symlink(&b, &a).expect("symlink a -> b before undo");

    assert!(matches!(stack.undo_last(), Err(UndoError::Conflict { .. })));
    assert_eq!(fs::read(&b).unwrap(), b"shared\n");
}

#[cfg(unix)]
#[test]
fn replacing_preserves_permissions_and_new_file_keeps_default() {
    use std::os::unix::fs::PermissionsExt;

    let ws = TempDir::new("perms");
    let secret = ws.0.join("secret.script");
    let shared = ws.0.join("shared.script");
    fs::write(&secret, b"v1\n").expect("write secret");
    fs::write(&shared, b"v1\n").expect("write shared");
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o640)).expect("chmod 0640");

    let mut stack = UndoStack::new(&ws.0).expect("create undo stack");
    stack
        .apply_write(Path::new("secret.script"), b"v2\n")
        .expect("replace secret");
    stack
        .apply_write(Path::new("shared.script"), b"v2\n")
        .expect("replace shared");
    assert_eq!(
        fs::metadata(&secret).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&shared).unwrap().permissions().mode() & 0o777,
        0o640
    );

    stack.undo_last().expect("undo shared");
    stack.undo_last().expect("undo secret");
    assert_eq!(
        fs::metadata(&secret).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&shared).unwrap().permissions().mode() & 0o777,
        0o640
    );

    // A new file keeps the normal default mode rather than 0600.
    let plain = ws.0.join("plain.script");
    fs::File::create(&plain).expect("create plain file");
    let default_mode = fs::metadata(&plain).unwrap().permissions().mode() & 0o777;

    stack
        .apply_write(Path::new("fresh.script"), b"hello\n")
        .expect("create fresh");
    let fresh_mode = fs::metadata(ws.0.join("fresh.script"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(fresh_mode, default_mode);
}

#[test]
fn undo_keeps_at_most_100_steps_and_drops_oldest() {
    use app_core::undo::MAX_UNDO_STEPS;

    let dir = TempDir::new("step-cap");
    let file = dir.0.join("m.script");
    let mut stack = UndoStack::new(&dir.0).expect("stack");
    stack.apply_write(&file, b"v0").expect("create");
    for i in 1..=MAX_UNDO_STEPS + 5 {
        stack
            .apply_write(&file, format!("v{i}").as_bytes())
            .expect("write");
    }
    assert_eq!(stack.len(), MAX_UNDO_STEPS);
    assert_eq!(MAX_UNDO_STEPS, 100);

    for _ in 0..MAX_UNDO_STEPS {
        stack.undo_last().expect("undo");
    }
    assert!(stack.is_empty());
    // The five oldest steps were dropped, so the file is back to v5, not v0.
    assert_eq!(fs::read_to_string(&file).expect("read"), "v5");
}

#[test]
fn undo_keeps_at_most_64_mib_of_saved_contents() {
    use app_core::undo::MAX_UNDO_BYTES;

    let dir = TempDir::new("byte-cap");
    let file = dir.0.join("big.script");
    let mut stack = UndoStack::new(&dir.0).expect("stack");
    let mib = vec![b'a'; 1024 * 1024];
    stack.apply_write(&file, &mib).expect("create");
    // Each later write saves 1 MiB of the previous contents, so 66 writes save 66 MiB.
    for _ in 0..66 {
        stack.apply_write(&file, &mib).expect("write");
    }
    assert_eq!(MAX_UNDO_BYTES, 64 * 1024 * 1024);
    assert_eq!(stack.len(), 64);
}
