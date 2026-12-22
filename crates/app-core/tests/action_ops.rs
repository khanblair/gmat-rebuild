use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{
    ActionError, ActionOutput, ActionSession, MAX_FILE_BYTES, MAX_READ_LINES, MAX_SEARCH_MATCHES,
};
use app_core::audit::{Actor, AuditLog, AuditResult, RotationConfig};
use app_core::permissions::Decision;
use serde_json::json;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct OpsEnv {
    root: PathBuf,
    workspace: PathBuf,
    outside: PathBuf,
    audit_path: PathBuf,
}

impl OpsEnv {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-action-ops-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        let outside = root.join("outside");
        let audit_path = root.join("audit.jsonl");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::create_dir_all(&outside).expect("create outside");
        Self {
            root,
            workspace,
            outside,
            audit_path,
        }
    }

    fn session(&self) -> ActionSession {
        let audit =
            Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"));
        ActionSession::new(&self.workspace, audit).expect("session")
    }

    fn write_file(&self, rel: &str, text: &str) {
        let full = self.workspace.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&full, text).expect("write file");
    }
}

impl Drop for OpsEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn path_rules_refuse_escape_reserved_extension_and_oversized_files() {
    let env = OpsEnv::new("paths");
    let session = env.session();
    let agent = session.agent_handle();

    let outside_script = env.outside.join("secret.script");
    fs::write(&outside_script, "Create Spacecraft Secret;\n").expect("write outside");
    env.write_file(".gmat-rebuild/runs/a.script", "hidden\n");
    env.write_file("notes.txt", "not a mission\n");
    let oversized = "x".repeat(MAX_FILE_BYTES as usize + 1);
    env.write_file("huge.script", &oversized);

    let mut bad_paths = vec![
        "../outside/secret.script".to_string(),
        outside_script.to_string_lossy().into_owned(),
        ".gmat-rebuild/runs/a.script".to_string(),
        ".GMAT-REBUILD/runs/a.script".to_string(),
        "notes.txt".to_string(),
        "huge.script".to_string(),
    ];
    #[cfg(unix)]
    {
        symlink(&outside_script, env.workspace.join("escape.script")).expect("escape symlink");
        symlink(
            env.outside.join("dangling.script"),
            env.workspace.join("dangling.script"),
        )
        .expect("dangling symlink");
        symlink(
            env.workspace.join(".Gmat-Rebuild/runs/a.script"),
            env.workspace.join("to_reserved.script"),
        )
        .expect("reserved symlink");
        bad_paths.push("escape.script".to_string());
        bad_paths.push("dangling.script".to_string());
        bad_paths.push("to_reserved.script".to_string());
    }

    for bad in &bad_paths {
        assert!(agent.call("script.read", json!({ "path": bad })).is_err());
        assert!(
            session
                .run_as_user("script.read", json!({ "path": bad }))
                .is_err()
        );
    }

    let big_new = session.run_as_user(
        "mission.new",
        json!({ "path": "big.script", "content": oversized }),
    );
    assert!(matches!(big_new, Err(ActionError::FileTooLarge { .. })));
}

#[test]
fn mission_new_and_open_report_line_count_and_digest() {
    let env = OpsEnv::new("mission-new-open");
    let session = env.session();

    let created = session
        .run_as_user(
            "mission.new",
            json!({ "path": "leo.script", "content": "Sat.SMA = 7000;\nSat.ECC = 0.001;\n" }),
        )
        .expect("mission.new");
    let created_digest = match created {
        ActionOutput::MissionNew {
            line_count, digest, ..
        } => {
            assert_eq!(line_count, 2);
            digest
        }
        other => panic!("unexpected {other:?}"),
    };
    assert!(
        session
            .run_as_user("mission.new", json!({ "path": "leo.script" }))
            .is_err()
    );

    let opened = session
        .run_as_user("mission.open", json!({ "path": "leo.script" }))
        .expect("mission.open");
    assert!(matches!(
        opened,
        ActionOutput::MissionOpen { path, line_count: 2, digest }
            if path == "leo.script" && digest == created_digest
    ));
}

#[test]
fn user_mission_new_records_success_and_refuses_an_unwritable_audit() {
    let env = OpsEnv::new("mission-new-audit");
    let session = env.session();
    session
        .run_as_user("mission.new", json!({"path": "one.script"}))
        .expect("create");
    let lines = fs::read_to_string(&env.audit_path).expect("audit lines");
    let entry: serde_json::Value =
        serde_json::from_str(lines.lines().last().expect("line")).expect("json");
    assert_eq!(
        entry["actor"],
        serde_json::to_value(Actor::User).expect("actor")
    );
    assert_eq!(entry["action"], "mission.new");
    assert_eq!(
        entry["decision"],
        serde_json::to_value(Decision::Allow).expect("decision")
    );
    assert_eq!(
        entry["result"],
        serde_json::to_value(AuditResult::Succeeded).expect("result")
    );
    fs::remove_file(&env.audit_path).expect("remove audit file");
    fs::create_dir(&env.audit_path).expect("block audit path");
    assert!(
        session
            .run_as_user("mission.new", json!({"path": "two.script"}))
            .is_err()
    );
    assert!(!env.workspace.join("two.script").exists());
}

#[test]
fn script_read_caps_at_2000_lines_and_reports_truncation() {
    let env = OpsEnv::new("script-read");
    let session = env.session();

    let many_lines: String = (1..=2005).map(|i| format!("line {i}\n")).collect();
    env.write_file("long.script", &many_lines);

    let out = session
        .run_as_user("script.read", json!({ "path": "long.script" }))
        .expect("script.read");
    assert!(matches!(
        out,
        ActionOutput::ScriptRead {
            first_line: 1,
            line_count: MAX_READ_LINES,
            total_lines: 2005,
            truncated: true,
            ..
        }
    ));

    let tail = session
        .run_as_user(
            "script.read",
            json!({ "path": "long.script", "first_line": 2004, "line_count": 10 }),
        )
        .expect("script.read tail");
    assert!(matches!(
        tail,
        ActionOutput::ScriptRead {
            line_count: 2,
            truncated: false,
            ..
        }
    ));
}

#[test]
fn script_edit_requires_exact_single_match_including_overlaps() {
    let env = OpsEnv::new("script-edit");
    let session = env.session();
    env.write_file("dup.script", "aaa\nfoo\nfoo\n");

    let missing = session.run_as_user(
        "script.edit",
        json!({ "path": "dup.script", "old_text": "missing", "new_text": "x" }),
    );
    assert!(matches!(missing, Err(ActionError::EditTextNotFound { .. })));

    let repeated = session.run_as_user(
        "script.edit",
        json!({ "path": "dup.script", "old_text": "foo", "new_text": "bar" }),
    );
    assert!(matches!(
        repeated,
        Err(ActionError::EditTextNotUnique { count: 2, .. })
    ));

    let overlapping = session.run_as_user(
        "script.edit",
        json!({ "path": "dup.script", "old_text": "aa", "new_text": "b" }),
    );
    assert!(matches!(
        overlapping,
        Err(ActionError::EditTextNotUnique { .. })
    ));
}

#[test]
fn script_search_skips_reserved_links_and_caps_at_200_matches() {
    let env = OpsEnv::new("script-search");
    let session = env.session();

    env.write_file(".Gmat-Rebuild/hidden.script", "NEEDLE\n");
    env.write_file("notes.txt", "NEEDLE\n");
    env.write_file("helper.gmf", "NEEDLE one\n");
    let many_hits: String = (0..205).map(|_| "NEEDLE\n").collect();
    env.write_file("hits.script", &many_hits);
    #[cfg(unix)]
    {
        let linked = env.outside.join("linked.script");
        fs::write(&linked, "NEEDLE outside\n").expect("write linked");
        symlink(&linked, env.workspace.join("linked.script")).expect("file symlink");
        symlink(&env.outside, env.workspace.join("linked_dir")).expect("dir symlink");
    }

    let out = session
        .run_as_user("script.search", json!({ "query": "NEEDLE" }))
        .expect("script.search");
    match out {
        ActionOutput::ScriptSearch { matches, truncated } => {
            assert_eq!(matches.len(), MAX_SEARCH_MATCHES);
            assert!(truncated);
            assert!(
                matches
                    .iter()
                    .all(|m| m.path == "helper.gmf" || m.path == "hits.script")
            );
        }
        other => panic!("unexpected {other:?}"),
    }
}
