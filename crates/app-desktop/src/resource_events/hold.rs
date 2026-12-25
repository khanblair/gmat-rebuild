//! An Apply in progress. The engine checks the values, they are written, and the page is read
//! again. Until the new page is up, the fields are locked and whatever would lose the edit, or
//! run the old file, waits: picking another resource, Run, opening a mission, closing and
//! quitting.

use gpui_kit::{Context, Window};

use crate::shell::MainWindow;

/// The Apply the window is waiting for.
pub(crate) struct Apply {
    pub(crate) resource: String,
    pub(crate) step: ApplyStep,
}

/// How far an Apply has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyStep {
    Checking,
    Writing,
    Reloading,
}

/// Typed values to put back into the page after it is read again, because they were not written.
pub(crate) struct Unwritten {
    pub(crate) resource: String,
    pub(crate) values: Vec<(String, String)>,
}

impl MainWindow {
    /// For a quit that cannot wait: the engine check may hold a copy of the mission in the
    /// temporary folder, which the ending process would never remove. The edit is not written.
    pub(crate) fn remove_staged_copy_of_an_apply(&self) {
        if self.resource_book.applying.is_none() {
            return;
        }
        if let Some((session, _)) = self.resource_target() {
            app_core::candidate_check::remove_staged_copies(session.workspace());
        }
    }

    /// True, with a notice that says what to do later, while an Apply is in progress.
    pub(crate) fn apply_holds(&mut self, then: &str, cx: &mut Context<Self>) -> bool {
        let Some(apply) = self.resource_book.applying.as_ref() else {
            return false;
        };
        let message = format!("An Apply to {} is in progress. {then}.", apply.resource);
        self.set_notice(message, cx);
        true
    }

    /// The gate of a run and of opening a mission: an Apply in progress, or whatever else
    /// blocks runs.
    pub(crate) fn blocked_or_applying(&mut self, then: &str, cx: &mut Context<Self>) -> bool {
        self.apply_holds(then, cx) || self.run_actions_blocked()
    }

    /// Locks the page for an Apply to `resource`.
    pub(super) fn begin_apply(&mut self, resource: &str, cx: &mut Context<Self>) {
        self.resource_book.applying = Some(Apply {
            resource: resource.to_owned(),
            step: ApplyStep::Checking,
        });
        self.lock_panel(true, cx);
    }

    pub(super) fn apply_step(&mut self, step: ApplyStep) {
        if let Some(apply) = self.resource_book.applying.as_mut() {
            apply.step = step;
        }
    }

    /// Unlocks the page. Does nothing with no Apply in progress.
    pub(super) fn end_apply(&mut self, cx: &mut Context<Self>) {
        if self.resource_book.applying.take().is_some() {
            self.lock_panel(false, cx);
        }
    }

    /// Unlocks the page once it shows the file again. While a write runs it stays locked.
    pub(super) fn end_apply_after_reload(&mut self, cx: &mut Context<Self>) {
        if !self.resource_book.busy {
            self.end_apply(cx);
        }
    }

    fn lock_panel(&self, locked: bool, cx: &mut Context<Self>) {
        let panel = self.resource_book.panel.clone();
        panel.update(cx, |panel, cx| panel.set_busy(locked, cx));
    }

    /// Returns `true` when a tree selection must wait for the Apply in progress. The tree goes
    /// back to the resource being written, and no Discard is offered.
    pub(super) fn hold_select_for_apply(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(shown) = self
            .resource_book
            .applying
            .as_ref()
            .map(|apply| apply.resource.clone())
        else {
            return false;
        };
        let tree = self.resource_book.tree.clone();
        let picked = tree.read(cx).selected().map(str::to_owned);
        if let Some(picked) = picked.filter(|picked| *picked != shown) {
            tree.update(cx, |tree, cx| tree.select(&shown, cx));
            self.apply_holds(&format!("Open {picked} when it ends"), cx);
        }
        true
    }

    /// Forgets an Apply when the mission is read again under it, and says so when the edit was
    /// not, or may not have been, written.
    pub(super) fn drop_apply(&mut self, cx: &mut Context<Self>) {
        let dropped = self.resource_book.applying.as_ref().and_then(|apply| {
            let resource = &apply.resource;
            match apply.step {
                ApplyStep::Checking => Some(format!(
                    "The Apply to {resource} was stopped, because the mission was read again \
                     during the engine check. Nothing was written."
                )),
                ApplyStep::Writing => Some(format!(
                    "The mission was read again while the Apply to {resource} was being \
                     written. Check that {resource} holds the new values."
                )),
                ApplyStep::Reloading => None,
            }
        });
        self.end_apply(cx);
        let book = &mut self.resource_book;
        book.busy = false;
        book.write_note = None;
        book.pending_select = None;
        book.reload_wanted = false;
        book.unwritten = None;
        if let Some(message) = dropped {
            self.set_notice(message, cx);
        }
    }

    /// Keeps the shown page's typed values, to put back after the next read.
    pub(super) fn keep_typed_values(&mut self, cx: &mut Context<Self>) {
        let panel = self.resource_book.panel.read(cx);
        let form = panel.form();
        let values = form
            .changes()
            .into_iter()
            .map(|change| (change.name, change.value))
            .collect();
        self.resource_book.unwritten = Some(Unwritten {
            resource: form.resource().to_owned(),
            values,
        });
    }

    /// Ends an Apply that wrote nothing: unlocks the page, keeping the typed values. A read
    /// that was asked for meanwhile runs now, and the values are put back after it.
    pub(super) fn end_unwritten_apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resource_book.pending_select = None;
        if !std::mem::take(&mut self.resource_book.reload_wanted) {
            self.end_apply(cx);
            return;
        }
        self.apply_step(ApplyStep::Reloading);
        self.keep_typed_values(cx);
        let panel = self.resource_book.panel.read(cx);
        let errors = panel
            .form()
            .fields()
            .iter()
            .filter_map(|field| Some((field.name().to_owned(), field.error()?.to_owned())))
            .collect();
        self.resource_reload(errors, window, cx);
    }
}
