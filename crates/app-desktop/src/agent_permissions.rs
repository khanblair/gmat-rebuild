//! Desktop side of the session allowance list and the saved permission rules. The decisions
//! are all in `app-core`; this file only maps them to chat rows and finds the settings file.
//!
//! The functions lock the session, so never call them on the interface thread. The window reads
//! the lists with `read_permission_rows` on the background executor and keeps the result; the
//! drawing code only reads that kept copy.
//!
use std::env;
use std::path::PathBuf;

use app_core::actions::{ActionError, ActionSession};
use app_core::audit::Actor;
use app_core::permission_rules::PermissionRule;
use app_core::permissions::RiskClass;
use ui::components::{PermissionRuleRow, SessionAllowanceRow, session_allowance_rows};

/// The rows of the permission lists, as the window keeps them between redraws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionRows {
    pub allowances: Vec<SessionAllowanceRow>,
    pub problem: Option<String>,
    pub rules: Vec<PermissionRuleRow>,
}

/// The permission rows the window keeps between redraws, and the count of reads that produced
/// them. The rows are read off the interface thread; drawing uses only this kept copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionRowState {
    pub rows: PermissionRows,
    /// Counts the reads. A read that is no longer the newest is dropped.
    pub seq: u64,
}

/// Reads all three lists from the session. A read that fails leaves its list empty.
/// Blocking: it locks the session, so call it off the interface thread.
pub fn read_permission_rows(session: &ActionSession) -> PermissionRows {
    PermissionRows {
        allowances: allowance_rows(session).unwrap_or_default(),
        problem: rules_problem(session).ok().flatten(),
        rules: rule_rows(session).unwrap_or_default(),
    }
}

/// The holder key the list uses for an actor that can hold a session allowance.
pub fn allowance_key(actor: Actor) -> Option<&'static str> {
    match actor {
        Actor::Agent => Some("agent"),
        Actor::Mcp => Some("mcp"),
        Actor::User | Actor::System => None,
    }
}

/// True when a read started with sequence number `read` is still the newest one, so its rows
/// may replace the kept copy. An older read that finishes late must not overwrite newer rows.
pub fn is_newest_read(newest: u64, read: u64) -> bool {
    newest == read
}

/// The rows for the chat list, in the order the session allowed them.
pub fn allowance_rows(session: &ActionSession) -> Result<Vec<SessionAllowanceRow>, ActionError> {
    let keys: Vec<&str> = session
        .session_allowances()?
        .into_iter()
        .filter_map(allowance_key)
        .collect();
    Ok(session_allowance_rows(&keys))
}

/// Removes the session allowance for the list row with `key`. Its edits ask again at once.
pub fn remove_allowance(session: &ActionSession, key: &str) -> Result<(), ActionError> {
    let actor = match key {
        "agent" => Actor::Agent,
        "mcp" => Actor::Mcp,
        _ => return Ok(()),
    };
    session.revoke_session_allowance(actor)
}

/// Why the saved rules file was not used, for the settings screen. `None` when it loaded.
pub fn rules_problem(session: &ActionSession) -> Result<Option<String>, ActionError> {
    Ok(session.permission_rules()?.problem().map(str::to_string))
}

pub fn rule_rows(session: &ActionSession) -> Result<Vec<PermissionRuleRow>, ActionError> {
    let rules = session.permission_rules()?;
    Ok(session
        .list_actions()
        .into_iter()
        .map(|action| PermissionRuleRow {
            action: action.name.to_string(),
            rule: rules.rule_for(action.name).map(PermissionRule::label),
            can_loosen: action.risk == RiskClass::Edit,
        })
        .collect())
}

pub fn change_rule(
    session: &ActionSession,
    action: &str,
    rule: Option<&str>,
) -> Result<(), ActionError> {
    let value = match rule {
        None => None,
        Some("refuse") => Some(PermissionRule::Refuse),
        Some("ask") => Some(PermissionRule::Ask),
        Some("allow") => Some(PermissionRule::Allow),
        Some(_) => {
            return Err(ActionError::InvalidArguments {
                action: "permission.rule".to_string(),
                message: "unknown rule".to_string(),
            });
        }
    };
    session.set_permission_rule(action, value)
}

/// macOS path of the saved permission rules: `~/Library/Application Support/gmat-rebuild/permission-rules.json`.
/// It sits beside the provider settings and is never in a mission workspace.
pub fn default_permission_rules_path() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Could not determine HOME folder for the permission rules.".to_owned())?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("gmat-rebuild")
        .join("permission-rules.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_read_that_is_not_the_newest_is_dropped() {
        assert!(is_newest_read(3, 3));
        assert!(!is_newest_read(4, 3));
    }

    #[test]
    fn only_the_agent_and_mcp_keys_have_a_list_row() {
        assert_eq!(allowance_key(Actor::Agent), Some("agent"));
        assert_eq!(allowance_key(Actor::Mcp), Some("mcp"));
        assert_eq!(allowance_key(Actor::User), None);
        assert_eq!(allowance_key(Actor::System), None);
    }
}
