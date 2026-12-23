//! Keyboard handling for `ResourceTree`. Arrows, Home and End move; Right and Left expand and
//! collapse groups; Enter folds a group or renames a resource; Space activates; F2 renames;
//! Delete asks to delete; N opens the add
//! list; C clones. While a rename is open, only Escape reaches the tree.

use gpui_kit::{Context, KeyDownEvent, Window};

use super::{resource_tree::ResourceTree, resource_tree_model::ResourceRow};

impl ResourceTree {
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
            "n" => self.toggle_add_list(cx),
            "c" => self.clone_selected(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Return folds or unfolds a group. On a resource it selects the resource and starts a rename.
    fn enter_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows.get(index).cloned() {
            Some(ResourceRow::Item { .. }) => {
                self.activate_row(index, cx);
                self.start_rename(window, cx);
            }
            Some(ResourceRow::Group { .. }) => self.activate_row(index, cx),
            None => {}
        }
    }

    fn expand_or_step_in(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.focused_index else {
            return;
        };
        match self.rows.get(index).cloned() {
            Some(ResourceRow::Group {
                group,
                expanded: false,
                ..
            }) => self.toggle_group(group, cx),
            Some(ResourceRow::Group { .. }) => self.move_focus(index + 1, cx),
            _ => {}
        }
    }

    fn collapse_or_step_out(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.focused_index else {
            return;
        };
        match self.rows.get(index).cloned() {
            Some(ResourceRow::Group {
                group,
                expanded: true,
                ..
            }) => self.toggle_group(group, cx),
            Some(ResourceRow::Item { group, .. }) => {
                let parent = self.rows.iter().position(
                    |row| matches!(row, ResourceRow::Group { group: g, .. } if *g == group),
                );
                if let Some(parent) = parent {
                    self.move_focus(parent, cx);
                }
            }
            _ => {}
        }
    }
}
