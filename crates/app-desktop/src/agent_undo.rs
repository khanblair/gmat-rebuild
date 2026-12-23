//! Undo for the agent's newest file edit: the offer on its tool row, and the user's `edit.undo`.
//!
//! A finished `script_edit` result names the file and its digest after the edit. That becomes
//! the offer on the row. A newer edit replaces an open offer, so only the newest edit keeps one.

use app_core::actions::{ActionError, ActionOutput};
use gpui_kit::Context;
use serde_json::{Value, json};
use ui::components::{AgentPanelEvent, ConversationItem, ToolCallItem, UndoOffer, UndoStatus};

use crate::{agent_chat::AgentChat, agent_wiring::background_then, shell::MainWindow};

const NO_MISSION_REASON: &str = "Open a mission before undoing an edit.";

/// The file and digest after an edit, read from a `script_edit` result. `None` for any other
/// result, or when the result text was cut and is no longer valid JSON.
fn edit_offer_from(content: &str) -> Option<UndoOffer> {
    // Only an edit result is parsed, so a large result of another tool costs nothing here.
    if !content.starts_with(r#"{"action":"script_edit""#) {
        return None;
    }
    let value: Value = serde_json::from_str(content).ok()?;
    if value.get("action")?.as_str()? != "script_edit" {
        return None;
    }
    Some(UndoOffer {
        path: value.get("path")?.as_str()?.to_owned(),
        after_digest: value.get("after_digest")?.as_str()?.to_owned(),
        status: UndoStatus::Offered,
    })
}

/// Turns the result of `edit.undo` into the status shown on the row.
fn undo_status(result: Result<ActionOutput, ActionError>) -> UndoStatus {
    match result {
        Ok(ActionOutput::EditUndo { .. }) => UndoStatus::Restored,
        Ok(_) => UndoStatus::Refused {
            reason: "the reply did not confirm that the file was restored.".to_owned(),
        },
        Err(err) => UndoStatus::Refused {
            reason: err.to_string(),
        },
    }
}

fn tool_rows(items: &mut [ConversationItem]) -> impl Iterator<Item = &mut ToolCallItem> {
    items.iter_mut().filter_map(|item| match item {
        ConversationItem::ToolCall(row) => Some(row),
        _ => None,
    })
}

fn tool_offer_mut<'a>(items: &'a mut [ConversationItem], id: &str) -> Option<&'a mut UndoOffer> {
    tool_rows(items)
        .find(|row| row.id == id)
        .and_then(|row| row.undo.as_mut())
}

impl AgentChat {
    /// Offers undo on a finished edit. An open offer on an older row is dropped.
    pub(crate) fn offer_undo(&mut self, id: &str, is_error: bool, content: &str) {
        if is_error {
            return;
        }
        let Some(offer) = edit_offer_from(content) else {
            return;
        };
        for row in tool_rows(&mut self.items) {
            if row
                .undo
                .as_ref()
                .is_some_and(|old| old.status == UndoStatus::Offered)
            {
                row.undo = None;
            }
        }
        if let Some(row) = tool_rows(&mut self.items).find(|row| row.id == id) {
            row.undo = Some(offer);
        }
    }

    /// Marks the open offer on row `id` as running. False when there is no open offer.
    pub(crate) fn begin_undo(&mut self, id: &str) -> bool {
        match tool_offer_mut(&mut self.items, id) {
            Some(offer) if offer.status == UndoStatus::Offered => {
                offer.status = UndoStatus::Running;
                true
            }
            _ => false,
        }
    }

    /// Records the outcome of the undo on row `id`.
    pub(crate) fn finish_undo(&mut self, id: &str, status: UndoStatus) {
        if let Some(offer) = tool_offer_mut(&mut self.items, id) {
            offer.status = status;
        }
    }
}

impl MainWindow {
    /// Runs `edit.undo` as the user for an open offer, then shows the result on its row.
    pub(crate) fn agent_undo_edit(&mut self, event: &AgentPanelEvent, cx: &mut Context<Self>) {
        // Same gate as the other run and file actions: while one is blocked, the offer stays open.
        if self.run_actions_blocked() {
            return;
        }
        let AgentPanelEvent::UndoEdit {
            id,
            path,
            after_digest,
        } = event
        else {
            return;
        };
        if !self.agent.begin_undo(id) {
            return;
        }
        let Some(session) = self.open_mission_session() else {
            let reason = NO_MISSION_REASON.to_owned();
            self.agent.finish_undo(id, UndoStatus::Refused { reason });
            self.agent_render(cx);
            return;
        };
        let args = json!({ "path": path, "after_digest": after_digest });
        let row_id = id.clone();
        background_then(
            cx,
            move || session.run_as_user("edit.undo", args),
            move |this, result, cx| {
                this.agent.finish_undo(&row_id, undo_status(result));
                this.agent_render(cx);
            },
        )
        .detach();
        self.agent_render(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::components::{DiffContent, ToolCallState};

    fn edit_json(path: &str, after: &str) -> String {
        format!(
            r#"{{"action":"script_edit","path":"{path}","before_digest":"before","after_digest":"{after}","line_count":3}}"#
        )
    }

    fn tool_row(id: &str) -> ConversationItem {
        ConversationItem::ToolCall(ToolCallItem {
            id: id.to_owned(),
            action: "script_edit".to_owned(),
            target: "Hohmann.script".to_owned(),
            state: ToolCallState::Done,
            arguments: Vec::new(),
            detail: None,
            diff: DiffContent::None,
            expanded: false,
            undo: None,
        })
    }

    fn offer_of(chat: &AgentChat, id: &str) -> Option<UndoOffer> {
        chat.items.iter().find_map(|item| match item {
            ConversationItem::ToolCall(row) if row.id == id => row.undo.clone(),
            _ => None,
        })
    }

    #[test]
    fn only_a_script_edit_result_makes_an_offer() {
        let offer = edit_offer_from(&edit_json("Hohmann.script", "digest-after"));
        assert_eq!(
            offer,
            Some(UndoOffer {
                path: "Hohmann.script".to_owned(),
                after_digest: "digest-after".to_owned(),
                status: UndoStatus::Offered,
            })
        );
        assert!(edit_offer_from(r#"{"action":"run_status","run_id":"r1"}"#).is_none());
        assert!(edit_offer_from("not json").is_none());
        // A cut result is no longer valid JSON, so no offer is made.
        let full = edit_json("Hohmann.script", "digest-after");
        assert!(edit_offer_from(&full[..30]).is_none());
    }

    #[test]
    fn only_the_newest_edit_keeps_an_offer() {
        let mut chat = AgentChat::default();
        chat.items.push(tool_row("t1"));
        chat.items.push(tool_row("t2"));
        chat.offer_undo("t1", false, &edit_json("Hohmann.script", "d1"));
        chat.offer_undo("t2", false, &edit_json("Hohmann.script", "d2"));
        assert_eq!(offer_of(&chat, "t1"), None);
        let newest = offer_of(&chat, "t2");
        assert_eq!(newest.map(|o| o.after_digest), Some("d2".to_owned()));
    }

    #[test]
    fn a_failed_edit_makes_no_offer_and_keeps_the_old_one() {
        let mut chat = AgentChat::default();
        chat.items.push(tool_row("t1"));
        chat.items.push(tool_row("t2"));
        chat.offer_undo("t1", false, &edit_json("Hohmann.script", "d1"));
        chat.offer_undo("t2", true, &edit_json("Hohmann.script", "d2"));
        assert!(offer_of(&chat, "t1").is_some());
        assert_eq!(offer_of(&chat, "t2"), None);
    }

    #[test]
    fn restored_undo_is_shown_and_cannot_run_again() {
        let mut chat = AgentChat::default();
        chat.items.push(tool_row("t1"));
        chat.offer_undo("t1", false, &edit_json("Hohmann.script", "d1"));
        assert!(chat.begin_undo("t1"));
        assert!(!chat.begin_undo("t1"), "a running undo cannot start twice");
        let restored = Ok(ActionOutput::EditUndo {
            path: "Hohmann.script".to_owned(),
        });
        chat.finish_undo("t1", undo_status(restored));
        let offer = offer_of(&chat, "t1").expect("offer stays on the row");
        assert_eq!(offer.status, UndoStatus::Restored);
        assert!(offer.message().is_some_and(|m| m.starts_with("Restored")));
    }

    #[test]
    fn refused_undo_shows_the_reason() {
        let mut chat = AgentChat::default();
        chat.items.push(tool_row("t1"));
        chat.offer_undo("t1", false, &edit_json("Hohmann.script", "d1"));
        assert!(chat.begin_undo("t1"));
        let refused = Err(ActionError::UndoNotNewest {
            path: "Hohmann.script".to_owned(),
        });
        chat.finish_undo("t1", undo_status(refused));
        let offer = offer_of(&chat, "t1").expect("offer stays on the row");
        assert!(matches!(offer.status, UndoStatus::Refused { .. }));
        assert!(
            offer
                .message()
                .is_some_and(|m| m.starts_with("Undo refused: "))
        );
    }
}
