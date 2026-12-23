//! Sizes and scrolling of the type list a tree opens to add a resource or a command. The list
//! scrolls, shrinks when its section is short, and keeps the row with the keyboard in view.

use gpui_kit::{FocusHandle, ScrollHandle, Window};

use crate::tokens::{CONTROL_HEIGHT, ROW_HEIGHT, SPACE_1};

/// Tallest the list grows before it scrolls: about eight rows.
pub(super) const LIST_MAX: f32 = ROW_HEIGHT * 8.0;
/// Least height the list is given.
const LIST_MIN: f32 = CONTROL_HEIGHT * 3.0;
/// Room for the question above the list and Cancel below it.
const AROUND: f32 = 2.0 * CONTROL_HEIGHT + 2.0 * SPACE_1;

/// Height an open add list asks its section for, in px.
pub const ADD_LIST_HEIGHT: f32 = LIST_MAX + AROUND;
/// Least height an open add list works in, in px.
pub const ADD_LIST_MIN_HEIGHT: f32 = LIST_MIN + AROUND;

/// The list's scroll position and the rows that can take the keyboard.
#[derive(Default)]
pub(super) struct AddListScroll {
    pub(super) handle: ScrollHandle,
    /// Each choice's place among the list's children, with its focus handle.
    pub(super) rows: Vec<(usize, FocusHandle)>,
    revealed: Option<usize>,
}

impl AddListScroll {
    /// Scrolls to the row that has the keyboard, once each time it moves, so the mouse wheel
    /// still scrolls freely.
    pub(super) fn reveal_focused(&mut self, window: &Window) {
        let focused = self
            .rows
            .iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(row, _)| *row);
        if focused != self.revealed {
            if let Some(row) = focused {
                self.handle.scroll_to_item(row);
            }
            self.revealed = focused;
        }
    }
}
