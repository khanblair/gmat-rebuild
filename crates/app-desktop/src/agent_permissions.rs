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
            risk: crate::agent_chat::panel_risk(action.risk).label(),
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
    app_support_file("permission-rules.json")
}

/// macOS path of the remembered permission mode: `~/Library/Application Support/gmat-rebuild/permission-mode.json`.
/// It holds only `bypass` or `ask`, and sits beside the permission rules.
pub fn default_permission_mode_path() -> Result<PathBuf, String> {
    app_support_file("permission-mode.json")
}

/// Gives a session the saved rules and the remembered mode. Tests never touch the user's mode file.
pub fn with_saved_permissions(mut session: ActionSession) -> ActionSession {
    if let Ok(path) = default_permission_rules_path() {
        session = session.with_permission_rules(path);
    }
    if !cfg!(test)
        && let Ok(path) = default_permission_mode_path()
    {
        session = session.with_mode_file(path);
    }
    session
}

/// The chat as the window starts it, in the remembered mode.
pub fn startup_chat() -> crate::agent_chat::AgentChat {
    let mut chat = crate::agent_chat::AgentChat::new();
    chat.set_mode(remembered_startup_mode());
    chat
}

/// The mode agent jobs apply to their session, starting as the remembered one.
pub fn startup_mode_cell() -> std::sync::Arc<std::sync::Mutex<ui::components::PermissionMode>> {
    std::sync::Arc::new(std::sync::Mutex::new(remembered_startup_mode()))
}

/// The mode the window starts in: `bypass` when the remembered file says so, else `ask`.
pub fn remembered_startup_mode() -> ui::components::PermissionMode {
    if cfg!(test) {
        return ui::components::PermissionMode::Ask;
    }
    let remembered = default_permission_mode_path()
        .map(|path| app_core::mode_store::load(&path))
        .unwrap_or_default();
    match remembered {
        app_core::permissions::PermissionMode::Bypass => ui::components::PermissionMode::Bypass,
        _ => ui::components::PermissionMode::Ask,
    }
}

fn app_support_file(name: &str) -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Could not determine HOME folder for the permission settings.".to_owned())?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("gmat-rebuild")
        .join(name))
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
