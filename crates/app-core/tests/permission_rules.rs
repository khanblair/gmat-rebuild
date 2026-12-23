//! Saved rules and session allowances, decided by `decide_with_rule`, and the rules file.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::audit::Actor;
use app_core::permission_rules::{MAX_RULES_FILE_BYTES, PermissionRule, PermissionRules};
use app_core::permissions::{
    Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances, decide_with_rule,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn decide_rule(
    mode: PermissionMode,
    risk: RiskClass,
    rule: Option<PermissionRule>,
) -> (Decision, bool) {
    let session = SessionAllowances::new();
    let request = PermissionRequest {
        mode,
        risk,
        action: "script.edit",
        arg_digest: "digest",
    };
    let outcome = decide_with_rule(Actor::Agent, request, &session, rule, None);
    (outcome.decision, outcome.by_rule)
}

const ALL_MODES: [PermissionMode; 3] = [
    PermissionMode::ReadOnly,
    PermissionMode::Ask,
    PermissionMode::Auto,
];

#[test]
fn without_a_rule_the_modes_decide_as_before() {
    let expected = [
        (PermissionMode::ReadOnly, RiskClass::Read, Decision::Allow),
        (PermissionMode::ReadOnly, RiskClass::Edit, Decision::Refuse),
        (
            PermissionMode::ReadOnly,
            RiskClass::External,
            Decision::Refuse,
        ),
        (
            PermissionMode::ReadOnly,
            RiskClass::Forbidden,
            Decision::Refuse,
        ),
        (PermissionMode::Ask, RiskClass::Read, Decision::Allow),
        (PermissionMode::Ask, RiskClass::Edit, Decision::Ask),
        (PermissionMode::Ask, RiskClass::External, Decision::Ask),
        (PermissionMode::Ask, RiskClass::Forbidden, Decision::Refuse),
        (PermissionMode::Auto, RiskClass::Read, Decision::Allow),
        (PermissionMode::Auto, RiskClass::Edit, Decision::Allow),
        (PermissionMode::Auto, RiskClass::External, Decision::Ask),
        (PermissionMode::Auto, RiskClass::Forbidden, Decision::Refuse),
    ];
    for (mode, risk, want) in expected {
        assert_eq!(
            decide_rule(mode, risk, None),
            (want, false),
            "{mode:?} {risk:?}"
        );
    }
}

#[test]
fn refuse_rule_tightens_every_risk_class_in_every_mode() {
    for mode in ALL_MODES {
        for risk in [
            RiskClass::Read,
            RiskClass::Edit,
            RiskClass::External,
            RiskClass::Forbidden,
        ] {
            let (decision, _) = decide_rule(mode, risk, Some(PermissionRule::Refuse));
            assert_eq!(decision, Decision::Refuse, "{mode:?} {risk:?}");
        }
    }
    let (decision, by_rule) = decide_rule(
        PermissionMode::Auto,
        RiskClass::Edit,
        Some(PermissionRule::Refuse),
    );
    assert_eq!((decision, by_rule), (Decision::Refuse, true));
}

#[test]
fn edit_ask_rule_makes_an_allowed_edit_ask() {
    assert_eq!(
        decide_rule(
            PermissionMode::Auto,
            RiskClass::Edit,
            Some(PermissionRule::Ask)
        ),
        (Decision::Ask, true)
    );
    // In ask mode an edit already asks, so the rule changes nothing.
    assert_eq!(
        decide_rule(
            PermissionMode::Ask,
            RiskClass::Edit,
            Some(PermissionRule::Ask)
        ),
        (Decision::Ask, false)
    );
    // In read-only mode the edit is refused, and an ask would loosen that, so it is ignored.
    assert_eq!(
        decide_rule(
            PermissionMode::ReadOnly,
            RiskClass::Edit,
            Some(PermissionRule::Ask)
        ),
        (Decision::Refuse, false)
    );
}

#[test]
fn edit_allow_rule_allows_an_edit_that_asks_and_nothing_else() {
    assert_eq!(
        decide_rule(
            PermissionMode::Ask,
            RiskClass::Edit,
            Some(PermissionRule::Allow)
        ),
        (Decision::Allow, true)
    );
    assert_eq!(
        decide_rule(
            PermissionMode::Auto,
            RiskClass::Edit,
            Some(PermissionRule::Allow)
        ),
        (Decision::Allow, false)
    );
    assert_eq!(
        decide_rule(
            PermissionMode::ReadOnly,
            RiskClass::Edit,
            Some(PermissionRule::Allow)
        ),
        (Decision::Refuse, false),
        "read-only ignores a rule that would loosen"
    );
}

#[test]
fn no_rule_loosens_external_or_forbidden() {
    for rule in [
        PermissionRule::Ask,
        PermissionRule::Allow,
        PermissionRule::Refuse,
    ] {
        for mode in ALL_MODES {
            let (external, _) = decide_rule(mode, RiskClass::External, Some(rule));
            let (base, _) = decide_rule(mode, RiskClass::External, None);
            assert!(
                external == Decision::Refuse || external == base,
                "{rule:?} must not loosen external in {mode:?}: got {external:?}, base {base:?}"
            );
            let (forbidden, _) = decide_rule(mode, RiskClass::Forbidden, Some(rule));
            assert_eq!(forbidden, Decision::Refuse, "{rule:?} {mode:?}");
        }
    }
    assert_eq!(
        decide_rule(
            PermissionMode::Ask,
            RiskClass::External,
            Some(PermissionRule::Allow)
        ),
        (Decision::Ask, false)
    );
}

#[test]
fn ask_rule_does_not_change_a_read() {
    for mode in ALL_MODES {
        let (ask, _) = decide_rule(mode, RiskClass::Read, Some(PermissionRule::Ask));
        let (base, _) = decide_rule(mode, RiskClass::Read, None);
        assert_eq!(ask, base, "{mode:?}: ask must not change a read");
    }
}

#[test]
fn removing_a_session_allowance_makes_the_edit_ask_again() {
    let mut allowances = SessionAllowances::new();
    allowances
        .allow_for_session_as(Actor::Agent, PermissionMode::Ask, RiskClass::Edit)
        .expect("agent may hold an edit allowance");
    let request = PermissionRequest {
        mode: PermissionMode::Ask,
        risk: RiskClass::Edit,
        action: "script.edit",
        arg_digest: "digest",
    };
    let before = decide_with_rule(Actor::Agent, request, &allowances, None, None).decision;
    assert_eq!(before, Decision::Allow);
    assert_eq!(allowances.actors(), vec![Actor::Agent]);

    assert!(allowances.revoke_as(Actor::Agent));
    assert!(allowances.actors().is_empty());
    let after = decide_with_rule(Actor::Agent, request, &allowances, None, None).decision;
    assert_eq!(after, Decision::Ask);
    assert!(
        !allowances.revoke_as(Actor::Agent),
        "second removal finds nothing"
    );
}

// ---- The rules file -------------------------------------------------------

struct Dir(PathBuf);

impl Dir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "gmat-rebuild-rules-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create dir");
        Self(path)
    }

    fn file(&self, text: &str) -> PathBuf {
        let path = self.0.join("permission-rules.json");
        fs::write(&path, text).expect("write rules");
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn file_with(rules: &str) -> String {
    format!(r#"{{"version": 1, "rules": {{{rules}}}}}"#)
}

#[test]
fn a_missing_file_gives_no_rules_and_no_problem() {
    let dir = Dir::new("missing");
    let rules = PermissionRules::load(dir.0.join("absent.json"));
    assert_eq!(rules.iter().count(), 0);
    assert!(rules.problem().is_none());
}

#[test]
fn a_valid_file_loads_each_rule_by_action_name() {
    let dir = Dir::new("valid");
    let path = dir.file(&file_with(
        r#""script.edit": "allow", "run.stop": "allow", "script.read": "refuse""#,
    ));
    let rules = PermissionRules::load(path);
    assert!(rules.problem().is_none());
    assert_eq!(rules.rule_for("script.edit"), Some(PermissionRule::Allow));
    assert_eq!(rules.rule_for("run.stop"), Some(PermissionRule::Allow));
    assert_eq!(rules.rule_for("script.read"), Some(PermissionRule::Refuse));
    assert_eq!(rules.rule_for("script.search"), None);
}

#[test]
fn a_broken_file_gives_no_rules_at_all() {
    let cases = [
        ("not json", "{ this is not json".to_string()),
        (
            "unknown version",
            r#"{"version": 2, "rules": {}}"#.to_string(),
        ),
        (
            "unknown field",
            r#"{"version": 1, "rules": {}, "extra": 1}"#.to_string(),
        ),
        (
            "unknown action",
            file_with(r#""script.edit": "refuse", "mission.destroy": "refuse""#),
        ),
        ("tool name", file_with(r#""script_edit": "refuse""#)),
        (
            "allow on a read action",
            file_with(r#""script.read": "allow""#),
        ),
        (
            "ask on an external action",
            file_with(r#""run.start": "ask""#),
        ),
        ("unknown rule value", file_with(r#""script.edit": "maybe""#)),
        (
            "duplicate action",
            file_with(r#""script.edit": "refuse", "script.edit": "allow""#),
        ),
        (
            "too large",
            format!(
                "{{\"version\": 1, \"rules\": {{}}, \"pad\": \"{}\"}}",
                "x".repeat(MAX_RULES_FILE_BYTES as usize)
            ),
        ),
    ];
    for (label, text) in cases {
        let dir = Dir::new("broken");
        // Put a refusal in the file alongside the bad part: none of it may apply.
        let path = dir.file(&text);
        let rules = PermissionRules::load(path);
        assert!(
            rules.problem().is_some(),
            "{label}: problem must be reported"
        );
        assert_eq!(rules.iter().count(), 0, "{label}: no rules may be applied");
    }
}

#[test]
fn a_folder_at_the_rules_path_gives_no_rules() {
    let dir = Dir::new("folder");
    let path = dir.0.join("as-folder.json");
    fs::create_dir_all(&path).expect("create folder");
    let rules = PermissionRules::load(path);
    assert!(rules.problem().is_some());
    assert_eq!(rules.iter().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_to_a_good_file_gives_no_rules() {
    let dir = Dir::new("link");
    let target = dir.file(&file_with(r#""script.edit": "allow""#));
    let link = dir.0.join("linked.json");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    let rules = PermissionRules::load(link);
    assert!(rules.problem().is_some());
    assert_eq!(rules.rule_for("script.edit"), None);
}
