//! Keyboard handling for `MissionTree`. Arrows, Home and End move; Right and Left expand, collapse
//! and step out of a branch; Enter renames the command; Space activates; F2 renames; Delete asks
//! to delete; S asks for the summary; A appends, I inserts before and O inserts after the selected
//! command; Escape closes what is open. While a rename is open, only Escape reaches the tree.

use gpui_kit::{Context, KeyDownEvent, Window};

use super::{
    mission_tree::MissionTree,
    mission_tree_model::{AddPlace, MissionRow},
};

impl MissionTree {
    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keys typed into the rename box belong to it, except Escape, which cancels the rename.
        if self.rename.is_some() {
            if event.keystroke.key == "escape" {
                self.cancel_rename(cx);
                cx.stop_propagation();
            }
            return;
        }
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let current = self.focused_index.unwrap_or(0);
        if event.keystroke.modifiers.alt && matches!(key, "up" | "down") {
            self.request_move(key == "up", cx);
            cx.stop_propagation();
            return;
        }
        match key {
            "down" => {
                let next = if self.focused_index.is_some() {
                    current.saturating_add(1)
                } else {
                    0
                };
                self.move_focus(next, cx);
            }
            "up" => self.move_focus(current.saturating_sub(1), cx),
            "home" => self.move_focus(0, cx),
            "end" => self.move_focus(self.rows.len().saturating_sub(1), cx),
            "right" => self.expand_or_step_in(cx),
            "left" => self.collapse_or_step_out(cx),
            "enter" => self.enter_row(current, window, cx),
            "space" => {
                if !self.rows.is_empty() {
                    self.activate_row(current, cx);
                }
            }
            "f2" => self.start_rename(window, cx),
            "delete" | "backspace" => self.request_delete(cx),
            "s" => self.request_summary(cx),
            "a" => self.open_add(AddPlace::Append, cx),
            "i" => self.open_add_beside(AddPlace::InsertBefore, cx),
            "o" => self.open_add_beside(AddPlace::InsertAfter, cx),
            "escape" => self.escape(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Return selects the command on the row and starts a rename of it, if it can be renamed.
    fn enter_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        self.focused_index = Some(index);
        self.select(&row.path, cx);
        self.start_rename(window, cx);
    }

    /// Opens an insert list beside the selected command. With no selection nothing opens.
    pub(super) fn open_add_beside(
        &mut self,
        place: fn(Vec<usize>) -> AddPlace,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.selected.clone() {
            self.open_add(place(path), cx);
        }
    }

    /// Escape closes the first thing open: the delete confirmation, then the add list.
    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.pending_delete.is_some() {
            self.cancel_delete(cx);
        } else if self.adding.is_some() {
            self.close_add(cx);
        }
    }

    fn expand_or_step_in(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.focused_index else {
            return;
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        if !row.branch {
            return;
        }
        if row.expanded {
            self.move_focus(index + 1, cx);
        } else {
            self.toggle_branch(&row.path, cx);
        }
    }

    fn collapse_or_step_out(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.focused_index else {
            return;
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        if row.branch && row.expanded {
            self.toggle_branch(&row.path, cx);
        } else if let Some(parent) = self.parent_row(&row) {
            self.move_focus(parent, cx);
        }
    }

    /// The row of the branch that holds `row`, if it is listed.
    fn parent_row(&self, row: &MissionRow) -> Option<usize> {
        if row.path.len() < 2 {
            return None;
        }
        let parent = &row.path[..row.path.len() - 1];
        self.rows
            .iter()
            .position(|candidate| candidate.path == parent)
    }
}
