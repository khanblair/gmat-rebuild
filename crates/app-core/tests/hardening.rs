//! Hardening checks: oversized argument digests and run records that belong to another store.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionSession, MAX_ARG_BYTES};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_store::{RunStore, RunStoreError};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A scratch folder that is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-hardening-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch folder");
        Self(root)
    }

    /// A workspace folder inside the scratch folder, with one mission file.
    fn workspace(&self, name: &str) -> PathBuf {
        let ws = self.0.join(name);
        fs::create_dir_all(&ws).expect("workspace");
        fs::write(ws.join("mission.script"), "Create Spacecraft sat;\n").expect("mission");
        ws
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn two_oversized_arguments_get_different_audit_digests() {
    let scratch = Scratch::new("digest");
    let ws = scratch.workspace("ws");
    let audit = Arc::new(
        AuditLog::open(scratch.0.join("audit.jsonl"), RotationConfig::default()).expect("audit"),
    );
    let session = ActionSession::new(&ws, Arc::clone(&audit)).expect("session");
    let agent = session.agent_handle();

    // The two values differ only after the size limit, so a digest of a prefix would match.
    let shared = "x".repeat(MAX_ARG_BYTES);
    let first = format!("{shared}a");
    let second = format!("{shared}b");
    let before = audit.read_all().expect("read").entries.len();

    for value in [first, second] {
        let result = agent.call("script.search", json!({ "query": value }));
        assert!(result.is_err(), "oversized call must be refused");
    }

    let entries = audit.read_all().expect("read").entries;
    assert_eq!(entries.len(), before + 2, "one audit line per refusal");
    let digest_a = entries[before].arg_digest.as_str();
    let digest_b = entries[before + 1].arg_digest.as_str();
    assert_eq!(digest_a.len(), 64);
    assert_eq!(digest_b.len(), 64);
    assert_ne!(
        digest_a, digest_b,
        "different oversized values need different digests"
    );
}

#[test]
fn save_refuses_a_record_from_another_store() {
    let scratch = Scratch::new("foreign");
    let ws_a = scratch.workspace("a");
    let ws_b = scratch.workspace("b");
    let store_a = RunStore::open(&ws_a).expect("store a");
    let store_b = RunStore::open(&ws_b).expect("store b");
    let prepared_b = store_b.create("mission.script").expect("run in b");

    let result = store_a.save(&prepared_b.record);
    assert!(
        matches!(result, Err(RunStoreError::NotFound { .. })),
        "a record from another workspace must be refused as not found: {result:?}"
    );
    assert!(
        store_b.load(&prepared_b.record.id).is_ok(),
        "the other store's record must be left alone"
    );
}

#[test]
fn save_refuses_a_run_folder_without_its_output_folder() {
    let scratch = Scratch::new("no-output");
    let ws = scratch.workspace("ws");
    let store = RunStore::open(&ws).expect("store");
    let prepared = store.create("mission.script").expect("run");
    let output = ws
        .join(".gmat-rebuild")
        .join("runs")
        .join(&prepared.record.id)
        .join("output");
    fs::remove_dir(&output).expect("remove output folder");

    let result = store.save(&prepared.record);
    assert!(
        matches!(
            &result,
            Err(RunStoreError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound
        ),
        "a folder this store did not make must be refused as missing its output folder: {result:?}"
    );
}
