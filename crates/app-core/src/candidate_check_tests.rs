use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine_client::{CheckError, LaunchConfig};
use engine_protocol::CheckResultFrame;

use super::{EditVerdict, FieldEdit, engine_text, remove_staged_copies};
use crate::actions::ActionSession;
use crate::audit::{AuditLog, RotationConfig};
use crate::run_check::{CleanChecker, RunChecker};

const MISSION: &str = "#Include 'parts/tank.script'\n\
Create Spacecraft Sat;\n\
GMAT Sat.DisplayStateType = Keplerian;\n\
GMAT Sat.SMA = 7000;\n\
GMAT Sat.ECC = 0.001;\n\
GMAT Sat.DryMass = 850;\n\
BeginMissionSequence;\n";

#[path = "candidate_check_repair_tests.rs"]
mod repair;

const SMA_ERROR: &str = "**** ERROR **** Utility Exception: The value of \"0.001\" for field \
\"ECC\" on object \"Sat\" is not an allowed value.\nThe allowed values are: [Real Number > 1 \
when SMA < 0] in line:\n   \"  10: GMAT Sat.ECC = 0.001;\"\n\n\n========================================";

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!("app-core-candidate-{tag}-{stamp}"));
        fs::create_dir_all(path.join("missions/parts")).expect("create temp directory");
        fs::write(path.join("missions/main.script"), MISSION).expect("write mission");
        fs::write(
            path.join("missions/parts/tank.script"),
            "Create ChemicalTank Tank1;\n",
        )
        .expect("write include");
        Self(fs::canonicalize(path).expect("canonical temp directory"))
    }

    fn mission(&self) -> String {
        fs::read_to_string(self.0.join("missions/main.script")).expect("read mission")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What a fake load saw: the staged mission's path and text, and its include.
type Seen = Arc<Mutex<Vec<(PathBuf, String, bool)>>>;

/// An answer that stands for a load that ran out of time.
const TIMED_OUT: &str = "timed out";

/// Answers each load with the next entry: a load message, a time-out, or a clean report.
struct FakeChecker {
    answers: Mutex<Vec<Option<&'static str>>>,
    seen: Seen,
}

impl RunChecker for FakeChecker {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        let path = config.mission_script.clone();
        let text = fs::read_to_string(&path).expect("staged mission");
        let include = path.parent().expect("folder").join("parts/tank.script");
        self.seen
            .lock()
            .expect("seen")
            .push((path, text, include.is_file()));
        match self.answers.lock().expect("answers").remove(0) {
            Some(TIMED_OUT) => Err(CheckError::TimedOut { limit: time_limit }),
            Some(message) => Err(CheckError::LoadError {
                message: message.to_owned(),
                lines: vec![],
            }),
            None => CleanChecker.check(config, time_limit),
        }
    }
}

fn session(root: &TempDir) -> ActionSession {
    let audit =
        AuditLog::open(root.0.join("audit.jsonl"), RotationConfig::default()).expect("audit log");
    ActionSession::new(&root.0, Arc::new(audit)).expect("session")
}

fn faked(root: &TempDir, answers: Vec<Option<&'static str>>) -> (ActionSession, Seen) {
    let seen = Seen::default();
    let checker = FakeChecker {
        answers: Mutex::new(answers),
        seen: Arc::clone(&seen),
    };
    let session = session(root)
        .with_engine_paths("/no/host", "/no/engine")
        .with_run_checker(Arc::new(checker));
    (session, seen)
}

fn edit(field: &str, value: &str) -> FieldEdit {
    FieldEdit {
        name: "Sat".to_owned(),
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

fn check(session: &ActionSession, edits: &[FieldEdit]) -> EditVerdict {
    session
        .check_field_edits("missions/main.script", edits)
        .verdict
}

#[test]
fn the_engine_text_loses_its_banner_and_the_quoted_line() {
    assert_eq!(
        engine_text(SMA_ERROR),
        "The value of \"0.001\" for field \"ECC\" on object \"Sat\" is not an allowed value. \
The allowed values are: [Real Number > 1 when SMA < 0]"
    );
}

#[test]
fn accepted_edits_are_loaded_from_a_copy_that_is_removed() {
    let root = TempDir::new("accepted");
    let (session, seen) = faked(&root, vec![None]);
    let verdict = check(&session, &[edit("SMA", "8000"), edit("DryMass", "900")]);
    assert_eq!(verdict, EditVerdict::Accepted);
    let seen = seen.lock().expect("seen");
    let (path, text, include_copied) = &seen[0];
    assert!(text.contains("Sat.SMA = 8000;") && text.contains("Sat.DryMass = 900;"));
    assert!(include_copied, "the include is staged beside the mission");
    assert!(
        !path.starts_with(&root.0),
        "the copy is outside the workspace"
    );
    assert!(!path.exists(), "the copy is removed");
    assert_eq!(root.mission(), MISSION, "the mission is only read");
}

#[test]
fn a_new_load_error_refuses_the_edit_it_belongs_to() {
    let root = TempDir::new("refused");
    let (session, seen) = faked(&root, vec![Some(SMA_ERROR), None]);
    let verdict = check(&session, &[edit("SMA", "-1")]);
    let EditVerdict::Refused { field, message } = verdict else {
        panic!("expected a refusal, got {verdict:?}");
    };
    assert_eq!(field, "SMA");
    assert!(message.contains("for field \"ECC\""), "{message}");
    // The second load was the unedited copy.
    assert_eq!(seen.lock().expect("seen")[1].1, MISSION);
}

#[test]
fn a_mission_that_already_fails_is_not_blamed_on_another_field() {
    let root = TempDir::new("broken");
    let old = "**** ERROR **** Interpreter Exception: the tank is too small";
    let (session, _) = faked(&root, vec![Some(old), Some(old)]);
    let verdict = check(&session, &[edit("SMA", "8000")]);
    let EditVerdict::Unchecked { reason } = verdict else {
        panic!("expected no verdict, got {verdict:?}");
    };
    assert!(reason.contains("the tank is too small"), "{reason}");
}

#[test]
fn a_new_error_is_refused_however_the_unedited_copy_fails() {
    let old = "**** ERROR **** Interpreter Exception: the tank is too small";
    for (tag, second) in [("other-error", old), ("second-timeout", TIMED_OUT)] {
        let root = TempDir::new(tag);
        let (session, _) = faked(&root, vec![Some(SMA_ERROR), Some(second)]);
        let verdict = check(&session, &[edit("SMA", "-1")]);
        let EditVerdict::Refused { field, message } = verdict else {
            panic!("{tag}: expected a refusal, got {verdict:?}");
        };
        assert_eq!(field, "SMA");
        assert!(message.contains("for field \"ECC\""), "{message}");
    }
}

#[test]
fn an_error_that_names_the_edited_field_refuses_even_a_broken_mission() {
    let root = TempDir::new("named");
    let message = "**** ERROR **** Interpreter Exception: The value of \"850x\" for field \
\"DryMass\" on object \"Sat\" is not an allowed value.";
    let (session, seen) = faked(&root, vec![Some(message)]);
    let verdict = check(&session, &[edit("SMA", "8000"), edit("DryMass", "850x")]);
    assert!(
        matches!(&verdict, EditVerdict::Refused { field, .. } if field == "DryMass"),
        "{verdict:?}"
    );
    assert_eq!(seen.lock().expect("seen").len(), 1);
}

#[test]
fn without_an_engine_there_is_no_verdict() {
    let root = TempDir::new("no-engine");
    let verdict = check(&session(&root), &[edit("SMA", "8000")]);
    assert!(
        matches!(verdict, EditVerdict::Unchecked { .. }),
        "{verdict:?}"
    );
}

#[test]
fn the_checked_text_tells_whether_the_file_changed() {
    let root = TempDir::new("changed");
    let (session, _) = faked(&root, vec![None]);
    let checked = session.check_field_edits("missions/main.script", &[edit("SMA", "8000")]);
    let text = checked.checked_text.expect("the mission was read");
    assert!(session.mission_text_is("missions/main.script", &text));
    fs::write(root.0.join("missions/main.script"), "% new\n").expect("write mission");
    assert!(!session.mission_text_is("missions/main.script", &text));
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn the_engine_refuses_a_bad_mass_and_an_impossible_orbit() {
    let root = TempDir::new("engine");
    let host = env::var_os("GMAT_HOST").expect("GMAT_HOST must be set for ignored tests");
    let engine = env::var_os("GMAT_ENGINE").expect("GMAT_ENGINE must be set for ignored tests");
    let session = session(&root).with_engine_paths(Path::new(&host), Path::new(&engine));
    for (field, value) in [("DryMass", "850x"), ("SMA", "-1")] {
        let verdict = check(&session, &[edit(field, value)]);
        println!("{field} = {value}: {verdict:?}");
        assert!(
            matches!(&verdict, EditVerdict::Refused { field: found, .. } if found == field),
            "{verdict:?}"
        );
    }
    // A negative axis is legal for a hyperbola, so the engine takes the pair.
    let pair = [edit("SMA", "-7000"), edit("ECC", "1.5")];
    assert_eq!(check(&session, &pair), EditVerdict::Accepted);
    assert_eq!(root.mission(), MISSION);
}

/// Records which of `names` exist beside the staged mission, then reports a clean load or the
/// given message.
struct Lists {
    names: &'static [&'static str],
    found: Arc<Mutex<Vec<String>>>,
    answer: Option<&'static str>,
}

impl RunChecker for Lists {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        let folder = config.mission_script.parent().expect("folder");
        let mut found = self.found.lock().expect("found");
        found.clear();
        found.extend(
            self.names
                .iter()
                .filter(|name| folder.join(name).is_file())
                .map(|name| (*name).to_owned()),
        );
        match self.answer {
            Some(message) => Err(CheckError::LoadError {
                message: message.to_owned(),
                lines: vec![],
            }),
            None => CleanChecker.check(config, time_limit),
        }
    }
}

#[test]
fn the_files_a_mission_names_are_staged_and_links_never_leave_the_workspace() {
    let root = TempDir::new("staged");
    let missions = root.0.join("missions");
    let outside = TempDir::new("staged-outside");
    fs::create_dir_all(missions.join("models")).expect("folder");
    fs::create_dir_all(missions.join("functions")).expect("folder");
    fs::write(missions.join("parts/burn.inc"), "Create ImpulsiveBurn B;\n").expect("include");
    fs::write(missions.join("models/sat.3ds"), [0u8, 159, 146, 150]).expect("model");
    fs::write(missions.join("models/eph.oem"), "data\n").expect("ephemeris");
    fs::write(missions.join("functions/f.gmf"), "function f\n").expect("function");
    std::os::unix::fs::symlink("tank.script", missions.join("parts/link.script")).expect("link");
    std::os::unix::fs::symlink(
        outside.0.join("missions/main.script"),
        missions.join("secret.txt"),
    )
    .expect("link out");
    let text = "#Include 'parts/burn.inc'\n\
#Include 'parts/link.script'\n\
Create Spacecraft Sat;\n\
GMAT Sat.ModelFile = 'models/sat.3ds';\n\
GMAT Sat.EphemerisName = models/eph.oem;\n\
GMAT Sat.Id = 'secret.txt';\n\
GMAT F.FunctionPath = 'functions';\n\
BeginMissionSequence;\n";
    fs::write(missions.join("main.script"), text).expect("mission");
    let found = Arc::new(Mutex::new(Vec::new()));
    let checker = Lists {
        names: &[
            "parts/burn.inc",
            "parts/link.script",
            "models/sat.3ds",
            "models/eph.oem",
            "functions/f.gmf",
            "secret.txt",
        ],
        found: Arc::clone(&found),
        answer: Some("**** ERROR **** Interpreter Exception: no such thing"),
    };
    let session = session(&root)
        .with_engine_paths("/no/host", "/no/engine")
        .with_run_checker(Arc::new(checker));

    let verdict = check(&session, &[edit("DryMass", "900")]);

    assert_eq!(
        *found.lock().expect("found"),
        [
            "parts/burn.inc",
            "parts/link.script",
            "models/sat.3ds",
            "models/eph.oem",
            "functions/f.gmf",
        ]
    );
    let EditVerdict::Unchecked { reason } = verdict else {
        panic!("expected no verdict, got {verdict:?}");
    };
    assert!(reason.contains("secret.txt"), "{reason}");
}

/// Removes the staged copies of its workspace while it looks, as a quit would.
struct Quits(PathBuf, Arc<Mutex<Option<bool>>>);

impl RunChecker for Quits {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        remove_staged_copies(&self.0);
        *self.1.lock().expect("seen") = Some(config.mission_script.exists());
        CleanChecker.check(config, time_limit)
    }
}

#[test]
fn a_quit_during_a_check_removes_the_staged_copy() {
    let root = TempDir::new("quit");
    let left = Arc::new(Mutex::new(None));
    let session = session(&root)
        .with_engine_paths("/no/host", "/no/engine")
        .with_run_checker(Arc::new(Quits(root.0.clone(), Arc::clone(&left))));

    check(&session, &[edit("SMA", "8000")]);

    assert_eq!(*left.lock().expect("seen"), Some(false));
}

fn text_edit(field: &str, value: &str) -> FieldEdit {
    FieldEdit {
        name: "Sat".to_owned(),
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

#[test]
fn a_file_named_only_by_the_new_value_is_staged() {
    let root = TempDir::new("new-value");
    fs::write(root.0.join("missions/new.oem"), "data\n").expect("ephemeris");
    let found = Arc::new(Mutex::new(Vec::new()));
    let checker = Lists {
        names: &["new.oem"],
        found: Arc::clone(&found),
        answer: None,
    };
    let session = session(&root)
        .with_engine_paths("/no/host", "/no/engine")
        .with_run_checker(Arc::new(checker));

    let checked = session.check_field_edits(
        "missions/main.script",
        &[text_edit("EphemerisName", "'new.oem'")],
    );

    assert_eq!(checked.verdict, EditVerdict::Accepted);
    assert_eq!(*found.lock().expect("found"), ["new.oem"]);
    assert_eq!(checked.checked_text.as_deref(), Some(MISSION));
}

#[test]
fn a_new_value_that_cannot_be_staged_is_not_refused_for_it() {
    let root = TempDir::new("new-value-out");
    let outside = TempDir::new("new-value-outside");
    let target = outside.0.join("missions/main.script");
    std::os::unix::fs::symlink(target, root.0.join("missions/away.oem")).expect("link out");
    let missing = "**** ERROR **** Interpreter Exception: the file was not found";
    let (session, _) = faked(&root, vec![Some(missing), None]);

    let verdict = check(&session, &[text_edit("EphemerisName", "'away.oem'")]);

    let EditVerdict::Unchecked { reason } = verdict else {
        panic!("expected no verdict, got {verdict:?}");
    };
    assert!(reason.contains("away.oem"), "{reason}");
}

#[test]
fn a_bad_value_beside_an_unstaged_file_is_still_refused() {
    let root = TempDir::new("new-value-mixed");
    let outside = TempDir::new("new-value-mixed-outside");
    let target = outside.0.join("missions/main.script");
    std::os::unix::fs::symlink(target, root.0.join("missions/away.oem")).expect("link out");
    let named = "**** ERROR **** Interpreter Exception: The value of \"850x\" for field \
\"DryMass\" on object \"Sat\" is not an allowed value.";
    let (session, _) = faked(&root, vec![Some(named)]);

    let edits = [
        text_edit("EphemerisName", "'away.oem'"),
        text_edit("DryMass", "850x"),
    ];
    let verdict = check(&session, &edits);

    assert!(
        matches!(&verdict, EditVerdict::Refused { field, .. } if field == "DryMass"),
        "{verdict:?}"
    );
}
