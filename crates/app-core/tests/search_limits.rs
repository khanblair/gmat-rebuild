//! `script.search` output and read limits, and skipping unreadable folders.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{
    ActionOutput, ActionSession, MAX_SEARCH_BYTES, MAX_SEARCH_FILES, MAX_SEARCH_LINE_CHARS,
    SearchMatch,
};
use app_core::audit::{AuditLog, RotationConfig};
use serde_json::json;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct Env {
    root: PathBuf,
    workspace: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-search-limits-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        Self { root, workspace }
    }

    fn session(&self) -> ActionSession {
        let audit = Arc::new(
            AuditLog::open(self.root.join("audit.jsonl"), RotationConfig::default())
                .expect("audit"),
        );
        ActionSession::new(&self.workspace, audit).expect("session")
    }

    fn search(&self, session: &ActionSession, query: &str) -> (Vec<SearchMatch>, bool) {
        match session
            .run_as_user("script.search", json!({ "query": query }))
            .expect("script.search")
        {
            ActionOutput::ScriptSearch { matches, truncated } => (matches, truncated),
            other => panic!("unexpected {other:?}"),
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn one_result_per_matching_line_even_with_repeats() {
    let env = Env::new("one-per-line");
    let session = env.session();
    fs::write(
        env.workspace.join("a.script"),
        "NEEDLE NEEDLE NEEDLE\nplain\n",
    )
    .expect("write");

    let (matches, truncated) = env.search(&session, "NEEDLE");
    assert!(!truncated);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].line, 1);
    assert!(!matches[0].text_cut);
}

#[test]
fn long_matching_line_is_cut_and_marked() {
    let env = Env::new("long-line");
    let session = env.session();
    let line = format!("{}NEEDLE", "a".repeat(1_000_000));
    fs::write(env.workspace.join("long.script"), format!("{line}\n")).expect("write");

    let (matches, _) = env.search(&session, "NEEDLE");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].text.chars().count(), MAX_SEARCH_LINE_CHARS);
    assert_eq!(MAX_SEARCH_LINE_CHARS, 400);
    assert!(matches[0].text_cut);
}

#[test]
fn cut_respects_character_boundaries() {
    let env = Env::new("multibyte");
    let session = env.session();
    let line = format!("{}NEEDLE", "é".repeat(500));
    fs::write(env.workspace.join("u.script"), format!("{line}\n")).expect("write");

    let (matches, _) = env.search(&session, "NEEDLE");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].text.chars().count(), 400);
    assert!(matches[0].text.chars().all(|c| c == 'é'));
    assert!(matches[0].text_cut);
}

#[test]
fn short_line_is_not_marked_cut() {
    let env = Env::new("short-line");
    let session = env.session();
    fs::write(env.workspace.join("s.script"), "x NEEDLE y\n").expect("write");

    let (matches, _) = env.search(&session, "NEEDLE");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].text, "x NEEDLE y");
    assert!(!matches[0].text_cut);
}

#[test]
fn search_stops_after_file_limit_and_reports_cut() {
    let env = Env::new("file-cap");
    let session = env.session();
    assert_eq!(MAX_SEARCH_FILES, 2000);
    // Names sort before "zz", so the match file is the one past the limit.
    for i in 0..=MAX_SEARCH_FILES {
        fs::write(env.workspace.join(format!("f{i:05}.script")), "no hit\n").expect("write");
    }
    fs::write(env.workspace.join("zz.script"), "NEEDLE\n").expect("write");

    let (matches, truncated) = env.search(&session, "NEEDLE");
    assert!(matches.is_empty());
    assert!(truncated);
}

#[test]
fn search_stops_after_byte_limit_and_reports_cut() {
    let env = Env::new("byte-cap");
    let session = env.session();
    let size = 2 * 1024 * 1024;
    assert_eq!(MAX_SEARCH_BYTES, 32 * 1024 * 1024);
    // 17 files of 2 MiB: the 17th would take the total past 32 MiB.
    let filler = "a".repeat(size);
    for i in 0..17 {
        fs::write(env.workspace.join(format!("b{i:02}.script")), &filler).expect("write");
    }
    fs::write(env.workspace.join("zz.script"), "NEEDLE\n").expect("write");

    let (matches, truncated) = env.search(&session, "NEEDLE");
    assert!(matches.is_empty());
    assert!(truncated);
}

#[cfg(unix)]
#[test]
fn unreadable_folder_is_skipped_not_fatal() {
    use std::os::unix::fs::PermissionsExt;

    let env = Env::new("unreadable");
    let session = env.session();
    let locked = env.workspace.join("locked");
    fs::create_dir_all(&locked).expect("mkdir");
    fs::write(locked.join("hidden.script"), "NEEDLE\n").expect("write");
    fs::write(env.workspace.join("ok.script"), "NEEDLE here\n").expect("write");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");

    if fs::read_dir(&locked).is_ok() {
        // Running as root: the folder is readable, so the case cannot be made here.
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("chmod back");
        return;
    }
    let (matches, truncated) = env.search(&session, "NEEDLE");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("chmod back");

    assert!(!truncated);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].path, "ok.script");
}
