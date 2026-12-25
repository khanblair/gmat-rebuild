//! Typed values in the property panel that are not applied yet. Picking another resource would
//! drop them, so the pick waits and the owner is asked: Apply, Discard or Cancel. Cancel keeps
//! the shown resource and its typed text. Apply and Discard then select the picked resource.

use gpui_kit::{Context, PromptLevel, Window};

use crate::shell::MainWindow;

/// Index of the Apply answer in the prompt.
const PROMPT_APPLY: usize = 0;
/// Index of the Discard answer in the prompt.
const PROMPT_DISCARD: usize = 1;

impl MainWindow {
    /// Returns `true` when a tree selection must wait. The panel holds typed values that are not
    /// applied. A selection of the same resource returns `true` and does nothing, so its values
    /// stay. Another resource starts the prompt.
    pub(crate) fn hold_unapplied_select(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.hold_select_for_apply(cx) {
            return true;
        }
        let (shown, edited) = {
            let form = self.resource_book.panel.read(cx).form();
            (
                form.resource().to_owned(),
                !form.is_loading() && form.modified_count() > 0,
            )
        };
        if !edited {
            return false;
        }
        let target = self
            .resource_book
            .tree
            .read(cx)
            .selected()
            .map(str::to_owned);
        match target {
            Some(target) if target != shown => self.ask_unapplied(target, shown, window, cx),
            _ => {}
        }
        true
    }

    /// Puts the tree back on the shown resource, then asks the owner what to do with the typed
    /// values. The answer comes back through `answer_unapplied`.
    fn ask_unapplied(
        &mut self,
        target: String,
        shown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resource_book.pending_select = Some(target);
        let tree = self.resource_book.tree.clone();
        // The tree's own Select event finds the shown resource again and returns at once.
        tree.update(cx, |tree, cx| tree.select(&shown, cx));
        let answers = ["Apply", "Discard", "Cancel"];
        let reply = window.prompt(
            PromptLevel::Warning,
            &format!("Apply the changes to {shown}?"),
            Some("The fields have typed values that are not applied. Apply them, discard them, or cancel the change of resource."),
            &answers,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let choice = reply.await.ok();
            let _ = this.update_in(cx, |this, window, cx| {
                this.answer_unapplied(choice, window, cx);
            });
        })
        .detach();
    }

    /// Carries out the owner's answer. Apply sends the writes and keeps the pick until the write
    /// ends. Discard reverts the fields and selects the pick now. Cancel drops the pick.
    fn answer_unapplied(
        &mut self,
        choice: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.resource_book.pending_select.clone() else {
            return;
        };
        let panel = self.resource_book.panel.clone();
        match choice {
            Some(PROMPT_APPLY) => {
                panel.update(cx, |panel, cx| panel.apply(cx));
                // A value the page refuses at once sends nothing, so the pick is dropped.
                if panel.read(cx).form().error_count() > 0 {
                    self.resource_book.pending_select = None;
                }
            }
            Some(PROMPT_DISCARD) => {
                self.resource_book.pending_select = None;
                panel.update(cx, |panel, cx| panel.revert(window, cx));
                self.select_pending(&target, cx);
            }
            _ => self.resource_book.pending_select = None,
        }
    }

    /// Selects a resource in the tree, which starts its read.
    pub(crate) fn select_pending(&mut self, name: &str, cx: &mut Context<Self>) {
        let tree = self.resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select(name, cx));
    }
}

#[cfg(test)]
#[path = "unsaved_tests.rs"]
mod tests;
