use std::marker::PhantomData;

use app_core::permissions::{
    ActionApproval, Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances,
    decide,
};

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

fn req<'a>(mode: PermissionMode, risk: RiskClass) -> PermissionRequest<'a> {
    PermissionRequest {
        mode,
        risk,
        action: "script.edit",
        arg_digest: "abc123",
    }
}

#[test]
fn default_mode_is_ask() {
    assert_eq!(PermissionMode::default(), PermissionMode::Ask);
}

#[test]
fn action_approval_is_not_clone() {
    let string_probe = CloneProbe::<String>(PhantomData);
    assert!(string_probe.is_clone());

    let approval_probe = CloneProbe::<ActionApproval>(PhantomData);
    assert!(!(&approval_probe).is_clone());
}

#[test]
fn matrix_covers_every_mode_and_risk_class() {
    let empty = SessionAllowances::new();
    let cases = [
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

    for (mode, risk, expected) in cases {
        assert_eq!(
            decide(req(mode, risk), &empty, None),
            expected,
            "mode={mode:?} risk={risk:?}"
        );
    }
}

#[test]
fn session_allowance_only_accepts_edit_in_ask_mode() {
    let modes = [
        PermissionMode::ReadOnly,
        PermissionMode::Ask,
        PermissionMode::Auto,
    ];
    let risks = [
        RiskClass::Read,
        RiskClass::Edit,
        RiskClass::External,
        RiskClass::Forbidden,
    ];

    for mode in modes {
        for risk in risks {
            let mut session = SessionAllowances::new();
            let result = session.allow_for_session(mode, risk);
            if mode == PermissionMode::Ask && risk == RiskClass::Edit {
                assert!(result.is_ok(), "expected Ok for {mode:?} / {risk:?}");
            } else {
                assert!(result.is_err(), "expected Err for {mode:?} / {risk:?}");
                assert!(!session.allows(mode, risk));
            }
        }
    }
}

#[test]
fn session_allowance_never_covers_external_or_forbidden() {
    let mut session = SessionAllowances::new();
    session
        .allow_for_session(PermissionMode::Ask, RiskClass::Edit)
        .expect("edit in ask mode should allow session grant");

    let cases = [
        (PermissionMode::Ask, RiskClass::Edit, Decision::Allow),
        (PermissionMode::Ask, RiskClass::External, Decision::Ask),
        (PermissionMode::Auto, RiskClass::External, Decision::Ask),
        (PermissionMode::Ask, RiskClass::Forbidden, Decision::Refuse),
        (PermissionMode::Auto, RiskClass::Forbidden, Decision::Refuse),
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
    ];

    for (mode, risk, expected) in cases {
        assert_eq!(
            decide(req(mode, risk), &session, None),
            expected,
            "mode={mode:?} risk={risk:?}"
        );
    }
}
