//! A session allowance belongs to the actor whose request the user allowed. The agent's
//! allowance does not cover an MCP client's edit, and the reverse.

use app_core::audit::Actor;
use app_core::permissions::{
    Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances, decide_as,
};

fn edit_in_ask(actor: Actor, allowances: &SessionAllowances) -> Decision {
    decide_as(
        actor,
        PermissionRequest {
            mode: PermissionMode::Ask,
            risk: RiskClass::Edit,
            action: "script.edit",
            arg_digest: "digest",
        },
        allowances,
        None,
    )
}

#[test]
fn an_mcp_allowance_does_not_cover_the_agent() {
    let mut allowances = SessionAllowances::new();
    allowances
        .allow_for_session_as(Actor::Mcp, PermissionMode::Ask, RiskClass::Edit)
        .expect("MCP may hold an edit allowance");
    assert_eq!(edit_in_ask(Actor::Mcp, &allowances), Decision::Allow);
    assert_eq!(edit_in_ask(Actor::Agent, &allowances), Decision::Ask);
}

#[test]
fn an_agent_allowance_does_not_cover_mcp() {
    let mut allowances = SessionAllowances::new();
    allowances
        .allow_for_session_as(Actor::Agent, PermissionMode::Ask, RiskClass::Edit)
        .expect("agent may hold an edit allowance");
    assert_eq!(edit_in_ask(Actor::Agent, &allowances), Decision::Allow);
    assert_eq!(edit_in_ask(Actor::Mcp, &allowances), Decision::Ask);
}

#[test]
fn the_user_and_system_cannot_hold_an_allowance() {
    let mut allowances = SessionAllowances::new();
    assert!(
        allowances
            .allow_for_session_as(Actor::User, PermissionMode::Ask, RiskClass::Edit)
            .is_err()
    );
    assert!(
        allowances
            .allow_for_session_as(Actor::System, PermissionMode::Ask, RiskClass::Edit)
            .is_err()
    );
    assert_eq!(edit_in_ask(Actor::User, &allowances), Decision::Ask);
}

#[test]
fn a_fresh_allowance_set_holds_nothing_for_any_actor() {
    let allowances = SessionAllowances::new();
    assert_eq!(edit_in_ask(Actor::Agent, &allowances), Decision::Ask);
    assert_eq!(edit_in_ask(Actor::Mcp, &allowances), Decision::Ask);
}
