//! Reads the selected resource's fields into the property page. The page shows its loading
//! state while the read runs, and the read's failure in place of the fields.

use gpui_kit::{Context, Window};
use ui::components::ResourceForm;

use super::DetailLoad;
use crate::resource_catalog::field_specs_for;
use crate::resource_line::created_line;
use crate::resource_ops::fetch_detail;
use crate::shell::MainWindow;

impl MainWindow {
    /// Reads the selected resource's fields and shows them in the panel. The panel shows its
    /// loading state first, so the fields of the last resource are not left on screen.
    pub(super) fn resource_load_detail(
        &mut self,
        errors: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self
            .resource_book
            .tree
            .read(cx)
            .selected()
            .map(str::to_owned);
        let Some(name) = selected else {
            self.resource_blank_panel(window, cx);
            return;
        };
        let Some((session, path)) = self.resource_target() else {
            self.resource_show_none(window, cx);
            return;
        };
        let type_name = self
            .resource_book
            .record(&name)
            .map(|record| record.type_name.clone())
            .unwrap_or_default();
        let panel = self.resource_book.panel.clone();
        // A refresh of the resource on screen keeps its fields. Another resource, or a page
        // with a load error, shows the loading state.
        let shows_fields = {
            let page = panel.read(cx);
            page.form().resource() == name.as_str()
                && !page.form().is_loading()
                && page.load_error().is_none()
        };
        if !shows_fields {
            let loading = ResourceForm::loading(name.clone(), type_name);
            panel.update(cx, |panel, cx| panel.set_form(loading, window, cx));
        }
        let generation = self.resource_book.generation;
        let epoch = self.resource_book.mission_epoch;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let detail = bg
                .spawn(async move { fetch_detail(&session, &path, &name) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_detail(
                    DetailLoad {
                        generation,
                        epoch,
                        detail,
                        errors,
                    },
                    window,
                    cx,
                );
            });
        });
        self.resource_book.detail_task = Some(task);
    }

    fn apply_detail(&mut self, load: DetailLoad, window: &mut Window, cx: &mut Context<Self>) {
        if load.generation != self.resource_book.generation
            || load.epoch != self.resource_book.mission_epoch
        {
            return;
        }
        // A read that lands while an Apply is checked or written would replace the typed
        // values, so it is asked for again when the Apply ends.
        if self.resource_book.applying.is_some() && self.resource_book.busy {
            self.resource_book.reload_wanted = true;
            return;
        }
        let mut errors = load.errors;
        let panel = self.resource_book.panel.clone();
        match load.detail {
            Ok(detail) => {
                let form = ResourceForm::ready(
                    detail.record.name.clone(),
                    detail.record.type_name.clone(),
                    field_specs_for(&self.resource_book.catalog, &detail),
                );
                self.resource_book.form_epoch = load.epoch;
                let script = self.mission_pane.read(cx).editor().read(cx).text(cx);
                let line = created_line(&script, &detail.record.type_name, &detail.record.name);
                let note = self
                    .resource_book
                    .write_note
                    .as_ref()
                    .filter(|(name, _)| *name == detail.record.name)
                    .map(|(_, note)| note.clone());
                panel.update(cx, |panel, cx| {
                    panel.set_form(form, window, cx);
                    panel.set_created_line(line, cx);
                    panel.set_note(note, cx);
                    panel.set_truncation(
                        crate::resource_ops::cut_value_names(&detail),
                        detail.fields_truncated,
                        cx,
                    );
                });
                self.end_apply_after_reload(cx);
                self.put_back_unwritten(&detail.record.name, &mut errors, cx);
                panel.update(cx, |panel, cx| panel.set_errors(&errors, cx));
            }
            Err(message) => {
                self.resource_book.notice = Some(message.clone());
                // Failed field writes keep their messages, listed under the read error.
                let notes: Vec<String> = errors
                    .iter()
                    .map(|(field, text)| format!("{field}: {text}"))
                    .collect();
                panel.update(cx, |panel, cx| {
                    panel.set_load_error(message, notes, window, cx)
                });
                self.end_apply_after_reload(cx);
                cx.notify();
            }
        }
    }

    /// Puts values that were not written back into the page of `resource`. On another
    /// resource's page their errors move to the tree row of their own, and leave `errors`.
    fn put_back_unwritten(
        &mut self,
        resource: &str,
        errors: &mut Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let Some(unwritten) = self.resource_book.unwritten.take() else {
            return;
        };
        if unwritten.resource != resource {
            for (field, message) in errors.drain(..) {
                self.refuse_field(Some(&unwritten.resource), field, message, cx);
            }
            return;
        }
        let panel = self.resource_book.panel.clone();
        let form = panel.read(cx).form();
        let found: Vec<(usize, &String)> = unwritten
            .values
            .iter()
            .filter_map(|(name, value)| Some((form.index_of(name)?, value)))
            .collect();
        panel.update(cx, |panel, cx| {
            for (index, value) in found {
                panel.set_field_text(index, value, cx);
            }
        });
    }
}
