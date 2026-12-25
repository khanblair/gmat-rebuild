//! Apply on the property page. The engine loads the mission with the typed values first, on a
//! copy, so a value it refuses is shown beside its field and never reaches the file.

use app_core::actions::ActionSession;
use app_core::candidate_check::{EditCheck, EditVerdict, FieldEdit};
use gpui_kit::{Context, Window};

use crate::resource_events::hold::ApplyStep;
use crate::resource_ops::{WriteFailure, WriteOp, run_writes};
use crate::resource_rules::written_value;
use crate::shell::MainWindow;

impl MainWindow {
    /// Checks the changed fields of `resource` in the engine, then writes them unless refused.
    pub(super) fn apply_form(
        &mut self,
        resource: &str,
        changes: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The engine checks the text the script will hold, so the quotes go back first.
        let kind = self
            .resource_book
            .record(resource)
            .map(|record| record.type_name.clone())
            .unwrap_or_default();
        let edits: Vec<FieldEdit> = changes
            .into_iter()
            .map(|(field, value)| FieldEdit {
                name: resource.to_owned(),
                value: written_value(&kind, &field, value),
                field,
            })
            .collect();
        let ops = set_ops(&edits);
        if let Some(message) = self.resource_refusal(&ops, cx) {
            self.refuse_writes(&ops, message, cx);
            return;
        }
        let Some((session, path)) = self.resource_target() else {
            self.refuse_writes(&ops, crate::resource_book::NO_MISSION.into(), cx);
            return;
        };
        self.resource_book.busy = true;
        self.resource_book.write_note = None;
        self.begin_apply(resource, cx);
        let epoch = self.resource_book.mission_epoch;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let check = bg
                .spawn(async move { session.check_field_edits(&path, &edits) })
                .await;
            let checked = Checked { epoch, ops, check };
            let _ = this.update_in(cx, |this, window, cx| {
                this.write_checked(checked, window, cx);
            });
        });
        self.resource_book.write_task = Some(task);
    }

    /// Writes checked values, or shows why they may not be written. Other work can have happened
    /// during the check, so the write guards run again.
    fn write_checked(&mut self, checked: Checked, window: &mut Window, cx: &mut Context<Self>) {
        let Checked { epoch, ops, check } = checked;
        // The mission was read again meanwhile, which dropped this Apply and said so.
        if epoch != self.resource_book.mission_epoch {
            return;
        }
        self.resource_book.busy = false;
        let resource = ops.first().map(|op| op.resource().to_owned());
        let note = match check.verdict {
            EditVerdict::Accepted => None,
            EditVerdict::Unchecked { reason } => {
                Some(format!("Written without an engine check. {reason}"))
            }
            EditVerdict::Refused { field, message } => {
                self.refuse_field(resource.as_deref(), field, message, cx);
                self.end_unwritten_apply(window, cx);
                return;
            }
        };
        if let Some(message) = self.resource_refusal(&ops, cx) {
            self.refuse_writes(&ops, message, cx);
            self.end_unwritten_apply(window, cx);
            return;
        }
        let Some((session, path)) = self.resource_target() else {
            self.refuse_writes(&ops, crate::resource_book::NO_MISSION.into(), cx);
            self.end_unwritten_apply(window, cx);
            return;
        };
        self.apply_step(ApplyStep::Writing);
        self.resource_book.write_note = resource.zip(note);
        self.resource_book.busy = true;
        let bg = cx.background_executor().clone();
        let expected = check.checked_text;
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = bg
                .spawn(async move { write_unchanged(&session, &path, &ops, expected) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_checked_write(epoch, result, window, cx);
            });
        });
        self.resource_book.write_task = Some(task);
    }

    fn finish_checked_write(
        &mut self,
        epoch: u64,
        result: Result<(), WriteFailure>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if epoch == self.resource_book.mission_epoch {
            self.apply_step(ApplyStep::Reloading);
            // A failed write was not made: no remark about it stays, and the typed values do.
            if result.is_err() {
                self.resource_book.write_note = None;
                self.keep_typed_values(cx);
            }
        }
        self.finish_writes(epoch, result, window, cx);
    }

    /// Puts a refusal beside its field and keeps the typed text. When the page has moved on to
    /// another resource, the message goes to the tree row instead.
    pub(super) fn refuse_field(
        &mut self,
        resource: Option<&str>,
        field: String,
        message: String,
        cx: &mut Context<Self>,
    ) {
        self.resource_book.pending_select = None;
        let panel = self.resource_book.panel.clone();
        if resource == Some(panel.read(cx).form().resource()) {
            panel.update(cx, |panel, cx| panel.set_errors(&[(field, message)], cx));
        } else if let Some(name) = resource {
            self.resource_book
                .item_errors
                .insert(name.to_owned(), format!("{field}: {message}"));
            self.resource_book.push_tree(cx);
        }
        cx.notify();
    }
}

/// An Apply whose engine check ended.
struct Checked {
    epoch: u64,
    ops: Vec<WriteOp>,
    check: EditCheck,
}

/// Writes only when the mission still holds the text the engine checked.
fn write_unchanged(
    session: &ActionSession,
    path: &str,
    ops: &[WriteOp],
    checked: Option<String>,
) -> Result<(), WriteFailure> {
    match (checked, ops.first()) {
        (Some(text), Some(op)) if !session.mission_text_is(path, &text) => Err(WriteFailure {
            op: op.clone(),
            message: "The file changed while it was checked. Apply again.".to_owned(),
        }),
        _ => run_writes(session, path, ops),
    }
}

fn set_ops(edits: &[FieldEdit]) -> Vec<WriteOp> {
    edits
        .iter()
        .map(|edit| WriteOp::Set {
            name: edit.name.clone(),
            field: edit.field.clone(),
            value: edit.value.clone(),
        })
        .collect()
}
