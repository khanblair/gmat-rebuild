//! Rows for the chat list of edits allowed for this session. Every text is fixed here, so no
//! file, result or run text is ever shown in the list.

/// One entry in the list, with the text for its remove button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionAllowanceRow {
    /// Holder key (`agent` or `mcp`), passed back when the remove button is used.
    pub key: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    pub remove_label: &'static str,
}

/// The row for a holder key. Unknown keys have no row, so they are never shown.
pub fn session_allowance_row(key: &str) -> Option<SessionAllowanceRow> {
    match key {
        "agent" => Some(SessionAllowanceRow {
            key: "agent",
            title: "Agent",
            detail: "Edits allowed for this session",
            remove_label: "Remove the agent's edit allowance",
        }),
        "mcp" => Some(SessionAllowanceRow {
            key: "mcp",
            title: "MCP client",
            detail: "Edits allowed for this session",
            remove_label: "Remove the MCP client's edit allowance",
        }),
        _ => None,
    }
}

/// Rows for the keys given, in the order given. Unknown and repeated keys are dropped.
pub fn session_allowance_rows(keys: &[&str]) -> Vec<SessionAllowanceRow> {
    let mut rows: Vec<SessionAllowanceRow> = Vec::new();
    for key in keys {
        if let Some(row) = session_allowance_row(key)
            && !rows.iter().any(|held| held.key == row.key)
        {
            rows.push(row);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys_have_rows_and_unknown_keys_do_not() {
        assert_eq!(
            session_allowance_row("agent").map(|row| row.title),
            Some("Agent")
        );
        assert_eq!(
            session_allowance_row("mcp").map(|row| row.title),
            Some("MCP client")
        );
        assert_eq!(session_allowance_row("user"), None);
        assert_eq!(session_allowance_row(""), None);
    }

    #[test]
    fn rows_keep_order_and_drop_unknown_and_repeated_keys() {
        let rows = session_allowance_rows(&["mcp", "bogus", "agent", "mcp"]);
        let keys: Vec<&str> = rows.iter().map(|row| row.key).collect();
        assert_eq!(keys, vec!["mcp", "agent"]);
        assert!(session_allowance_rows(&[]).is_empty());
    }
}
