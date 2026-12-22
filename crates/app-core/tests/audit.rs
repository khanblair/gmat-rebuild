use std::fs::{self, OpenOptions};
use std::io::Write;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::audit::{
    Actor, ArgumentDigest, AuditEntry, AuditError, AuditEvent, AuditLog, AuditResult,
    RotationConfig, format_unix_utc,
};
use app_core::permissions::Decision;

static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct CloneProbe<T>(PhantomData<T>);

impl<T: Clone> CloneProbe<T> {
    fn is_clone(&self) -> bool {
        true
    }
}

trait NotCloneProbe {
    fn is_clone(&self) -> bool {
        false
    }
}

impl<T> NotCloneProbe for &CloneProbe<T> {}

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "gmat-rebuild-audit-{label}-{}-{nanos}-{id}",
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

fn event(actor: Actor, action: &str, arg: &str) -> AuditEvent {
    AuditEvent {
        actor,
        action: action.to_string(),
        arg_digest: ArgumentDigest::of_str(arg),
        decision: Decision::Allow,
        result: AuditResult::Succeeded,
    }
}

fn entry_line(action: &str) -> String {
    let entry = AuditEntry {
        time: "2026-12-22T13:27:00.000Z".to_string(),
        actor: Actor::Agent,
        action: action.to_string(),
        arg_digest: ArgumentDigest::of_str(action),
        decision: Decision::Allow,
        result: AuditResult::Succeeded,
    };
    let mut line = serde_json::to_string(&entry).expect("serialize entry");
    line.push('\n');
    line
}

#[test]
fn formats_known_utc_timestamps() {
    assert_eq!(format_unix_utc(0, 0), "1970-01-01T00:00:00.000Z");
    assert_eq!(format_unix_utc(951_782_400, 42), "2000-02-29T00:00:00.042Z");
    assert_eq!(
        format_unix_utc(1_735_689_600, 999),
        "2025-01-01T00:00:00.999Z"
    );
    assert_eq!(
        format_unix_utc(1_797_946_020, 123),
        "2026-12-22T13:27:00.123Z"
    );
}

#[test]
fn audit_log_stores_digest_not_argument_text() {
    let dir = TempDir::new("no-secret");
    let log_path = dir.0.join("audit.jsonl");
    let log = AuditLog::open(&log_path, RotationConfig::default()).expect("open audit log");

    let secret_payload = serde_json::json!({
        "api_key": "sk-test-secret-value-never-log",
        "script_body": "Create Spacecraft Sat;\nPropagate Prop(Sat);"
    });
    let digest = ArgumentDigest::of_json(&secret_payload).expect("hash json");

    let entry = log
        .record(AuditEvent {
            actor: Actor::Agent,
            action: "script.edit".to_string(),
            arg_digest: digest.clone(),
            decision: Decision::Allow,
            result: AuditResult::Succeeded,
        })
        .expect("record entry");

    assert_eq!(entry.arg_digest, digest);
    assert_eq!(entry.arg_digest.as_str().len(), 64);
    assert!(entry.time.ends_with('Z'));

    let raw = fs::read_to_string(&log_path).expect("read raw log");
    assert!(!raw.contains("sk-test-secret-value-never-log"));
    assert!(!raw.contains("Create Spacecraft"));
    assert!(!raw.contains("script_body"));
    assert!(raw.contains(digest.as_str()));

    let parsed: serde_json::Value =
        serde_json::from_str(raw.trim()).expect("valid json line expected");
    assert_eq!(parsed["actor"], "agent");
    assert_eq!(parsed["action"], "script.edit");
    assert_eq!(parsed["decision"], "allow");
    assert_eq!(parsed["result"], "succeeded");
    assert!(parsed.get("time").is_some());
    assert!(parsed.get("arg_digest").is_some());
}

#[test]
fn audit_log_survives_rotation_and_exports_chronologically() {
    let dir = TempDir::new("rotate");
    let log_path = dir.0.join("audit.jsonl");
    let export_path = dir.0.join("export.jsonl");
    let config = RotationConfig {
        max_file_bytes: 280,
        max_rotated_files: 3,
    };
    let log = AuditLog::open(&log_path, config).expect("open audit log");

    for i in 0..6 {
        log.record(event(
            Actor::Mcp,
            &format!("action.{i}"),
            &format!("raw-arg-{i}-must-not-appear"),
        ))
        .expect("record entry");
    }

    assert!(dir.0.join("audit.jsonl.1").exists());
    assert!(dir.0.join("audit.jsonl.2").exists());

    let report = log.read_all().expect("read rotated entries");
    assert_eq!(report.skipped_lines, 0);
    let actions: Vec<&str> = report.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(actions.last().copied(), Some("action.5"));
    let indices: Vec<usize> = actions
        .iter()
        .map(|a| a.strip_prefix("action.").unwrap().parse().unwrap())
        .collect();
    let mut sorted = indices.clone();
    sorted.sort();
    assert_eq!(indices, sorted);

    let exported = log.export(&export_path).expect("export log");
    assert_eq!(exported.exported_lines, report.entries.len());
    assert_eq!(exported.skipped_lines, 0);
    let exported_text = fs::read_to_string(&export_path).expect("read exported log");
    assert!(!exported_text.contains("must-not-appear"));
    assert_eq!(exported_text.lines().count(), report.entries.len());
}

#[test]
fn partial_line_starts_new_line_and_skips_bad_lines_on_read_and_export() {
    let dir = TempDir::new("partial-line");
    let log_path = dir.0.join("audit.jsonl");
    let export_path = dir.0.join("export.jsonl");
    let log = AuditLog::open(&log_path, RotationConfig::default()).expect("open audit log");

    log.record(event(Actor::Agent, "before.crash", "arg-1"))
        .expect("record first");

    let mut raw_file = OpenOptions::new()
        .append(true)
        .open(&log_path)
        .expect("open log for crash simulation");
    raw_file
        .write_all(b"{\"time\":\"2026-12-22T00:00:00.000Z\",\"actor\":\"ag")
        .expect("write truncated json without newline");
    drop(raw_file);

    log.record(event(Actor::Agent, "after.crash", "arg-2"))
        .expect("record after crash");

    let report = log.read_all().expect("read_all must recover");
    assert_eq!(report.skipped_lines, 1);
    let actions: Vec<&str> = report.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(actions, vec!["before.crash", "after.crash"]);

    let exported = log.export(&export_path).expect("export must recover");
    assert_eq!(exported.exported_lines, 2);
    assert_eq!(exported.skipped_lines, 1);
    let exported_text = fs::read_to_string(&export_path).expect("read export");
    let exported_lines: Vec<&str> = exported_text.lines().collect();
    assert_eq!(exported_lines.len(), 2);
    for line in exported_lines {
        serde_json::from_str::<AuditEntry>(line).expect("exported line must be valid");
    }
}

#[test]
fn rotation_with_gap_keeps_file_beyond_first_free_slot() {
    let dir = TempDir::new("gap");
    let log_path = dir.0.join("audit.jsonl");
    fs::write(dir.0.join("audit.jsonl.3"), entry_line("step.oldest")).expect("write .3");
    fs::write(dir.0.join("audit.jsonl.1"), entry_line("step.mid")).expect("write .1");
    fs::write(&log_path, entry_line("step.prev_active")).expect("write active");

    let config = RotationConfig {
        max_file_bytes: 200,
        max_rotated_files: 3,
    };
    let log = AuditLog::open(&log_path, config).expect("open audit log");
    log.record(event(Actor::Agent, "step.new", "arg"))
        .expect("record triggers rotation");

    assert!(dir.0.join("audit.jsonl.3").exists());
    assert!(dir.0.join("audit.jsonl.2").exists());
    assert!(dir.0.join("audit.jsonl.1").exists());

    let report = log.read_all().expect("read after gap rotation");
    assert_eq!(report.skipped_lines, 0);
    let actions: Vec<&str> = report.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(
        actions,
        vec!["step.oldest", "step.mid", "step.prev_active", "step.new"]
    );
}

#[test]
fn lowering_max_rotated_files_removes_higher_numbered_files_on_rotation() {
    let dir = TempDir::new("lower-max");
    let log_path = dir.0.join("audit.jsonl");
    let large_cfg = RotationConfig {
        max_file_bytes: 200,
        max_rotated_files: 4,
    };
    let log = AuditLog::open(&log_path, large_cfg).expect("open with max 4");
    for i in 0..5 {
        log.record(event(Actor::Agent, &format!("entry.{i}"), "arg"))
            .expect("record entry");
    }
    assert!(dir.0.join("audit.jsonl.4").exists());
    assert!(dir.0.join("audit.jsonl.3").exists());

    let smaller_cfg = RotationConfig {
        max_file_bytes: 200,
        max_rotated_files: 2,
    };
    let smaller_log = AuditLog::open(&log_path, smaller_cfg).expect("open with max 2");
    smaller_log
        .record(event(Actor::Agent, "entry.5", "arg"))
        .expect("trigger rotation with lowered max");

    assert!(!dir.0.join("audit.jsonl.4").exists());
    assert!(!dir.0.join("audit.jsonl.3").exists());
    assert!(dir.0.join("audit.jsonl.2").exists());
    assert!(dir.0.join("audit.jsonl.1").exists());

    let report = smaller_log.read_all().expect("read after lowering max");
    let actions: Vec<&str> = report.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(actions, vec!["entry.3", "entry.4", "entry.5"]);
}

fn seed_entries(log: &AuditLog, count: usize) {
    for i in 0..count {
        log.record(event(Actor::Agent, &format!("script.read.{i}"), "secret"))
            .expect("record entry");
    }
}

#[test]
fn only_user_can_clear_and_new_log_records_clear_first() {
    let dir = TempDir::new("clear");
    let log_path = dir.0.join("audit.jsonl");
    let config = RotationConfig {
        max_file_bytes: 200,
        max_rotated_files: 3,
    };
    let log = AuditLog::open(&log_path, config).expect("open audit log");
    seed_entries(&log, 3);
    assert!(dir.0.join("audit.jsonl.1").exists());

    for denied_actor in [Actor::Agent, Actor::Mcp, Actor::System] {
        let err = log.clear(denied_actor).expect_err("clear must be denied");
        assert!(matches!(err, AuditError::ClearDenied { actor } if actor == denied_actor));
    }
    assert_eq!(log.read_all().expect("read").entries.len(), 3);

    let clear_entry = log.clear(Actor::User).expect("user can clear audit log");
    assert_eq!(clear_entry.actor, Actor::User);
    assert_eq!(clear_entry.action, "audit.clear");
    assert_eq!(clear_entry.decision, Decision::Allow);
    assert_eq!(clear_entry.result, AuditResult::Recorded);
    assert!(!dir.0.join("audit.jsonl.1").exists());

    let after = log.read_all().expect("read after user clear");
    assert_eq!(after.entries.len(), 1);
    assert_eq!(after.entries[0].action, "audit.clear");
    assert_eq!(after.entries[0].actor, Actor::User);
}

#[test]
fn clear_failure_on_oldest_rotated_keeps_active_entries() {
    let dir = TempDir::new("clear-fail");
    let log_path = dir.0.join("audit.jsonl");
    let log = AuditLog::open(&log_path, RotationConfig::default()).expect("open audit log");

    log.record(event(Actor::Agent, "active.one", "arg-1"))
        .expect("record active 1");
    log.record(event(Actor::Agent, "active.two", "arg-2"))
        .expect("record active 2");
    fs::write(dir.0.join("audit.jsonl.1"), entry_line("rotated.one")).expect("write .1");
    // A directory at .2 forces remove_file to fail on the oldest rotated entry.
    fs::create_dir(dir.0.join("audit.jsonl.2")).expect("create blocking dir at .2");

    let err = log
        .clear(Actor::User)
        .expect_err("clear must fail when oldest rotated cannot be removed");
    assert!(matches!(err, AuditError::Io { .. }));
    assert!(dir.0.join("audit.jsonl.1").exists());

    fs::remove_dir(dir.0.join("audit.jsonl.2")).expect("remove blocking dir");
    let report = log.read_all().expect("active entries must survive");
    let actions: Vec<&str> = report.entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(actions, vec!["rotated.one", "active.one", "active.two"]);
}

#[test]
fn audit_log_is_not_clone_and_handles_concurrent_records_via_arc() {
    let string_probe = CloneProbe::<String>(PhantomData);
    assert!(string_probe.is_clone());
    let log_probe = CloneProbe::<AuditLog>(PhantomData);
    assert!(!(&log_probe).is_clone());

    let dir = TempDir::new("concurrent");
    let log_path = dir.0.join("audit.jsonl");
    let config = RotationConfig {
        max_file_bytes: 300,
        max_rotated_files: 100,
    };
    let log = Arc::new(AuditLog::open(&log_path, config).expect("open audit log"));

    let mut handles = Vec::new();
    for worker in 0..4 {
        let shared = Arc::clone(&log);
        handles.push(thread::spawn(move || {
            for seq in 0..15 {
                shared
                    .record(event(Actor::Agent, &format!("w{worker}.{seq}"), "arg"))
                    .expect("concurrent record");
                let _ = shared.read_all().expect("concurrent read");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("join thread");
    }

    let report = log.read_all().expect("read all concurrent entries");
    assert_eq!(report.skipped_lines, 0);
    assert_eq!(report.entries.len(), 60);
}

#[cfg(unix)]
#[test]
fn audit_log_files_are_created_0600_including_clear() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("perms");
    let log_path = dir.0.join("audit.jsonl");
    let config = RotationConfig {
        max_file_bytes: 200,
        max_rotated_files: 3,
    };
    let log = AuditLog::open(&log_path, config).expect("open audit log");

    // Clear before any record must still create a 0600 file.
    log.clear(Actor::User).expect("clear fresh log");
    let mode_after_fresh_clear = fs::metadata(&log_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode_after_fresh_clear, 0o600);

    // Record enough to trigger rotation and check both active and rotated modes.
    log.record(event(Actor::Agent, "entry.1", "arg"))
        .expect("record 1");
    log.record(event(Actor::Agent, "entry.2", "arg"))
        .expect("record 2");
    assert_eq!(
        fs::metadata(&log_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(dir.0.join("audit.jsonl.1"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );

    // Clear an existing log (even if its mode was widened) must produce 0600.
    fs::set_permissions(&log_path, fs::Permissions::from_mode(0o644)).expect("widen mode");
    log.clear(Actor::User).expect("clear existing log");
    assert_eq!(
        fs::metadata(&log_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn rejects_zero_rotation_limits() {
    let dir = TempDir::new("invalid-cfg");
    let log_path = dir.0.join("audit.jsonl");

    assert!(matches!(
        AuditLog::open(
            &log_path,
            RotationConfig {
                max_file_bytes: 0,
                max_rotated_files: 3,
            }
        ),
        Err(AuditError::InvalidConfig { .. })
    ));
    assert!(matches!(
        AuditLog::open(
            &log_path,
            RotationConfig {
                max_file_bytes: 1024,
                max_rotated_files: 0,
            }
        ),
        Err(AuditError::InvalidConfig { .. })
    ));
}
