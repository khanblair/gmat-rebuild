//! Event handling for the resource tree and panel, and the reads and writes they start. Reads
//! and writes run on the background thread through `resource_ops`; the replies land here on
//! the interface thread. A write is refused while the script has unsaved text, so a form edit
//! never overwrites what the user typed in the editor.

use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::engine_catalog::{Catalog, CatalogError};
use gpui_kit::{Context, Window};
use ui::components::{ResourceForm, ResourcePanelEvent, ResourceTreeEvent};

use crate::panels::work_area::WorkTab;
use crate::resource_catalog::{CatalogState, field_specs_for};
use crate::resource_ops::{
    ResourceDetail, ResourceRecord, WriteFailure, WriteOp, fetch_detail, fetch_list, run_writes,
    unique_name,
};
use crate::shell::MainWindow;

/// The message for a form edit or a tree action that the script's unsaved text blocks.
pub(crate) const UNSAVED_TEXT: &str = "The script has unsaved text. Save it or discard it first.";

impl MainWindow {
    /// The open mission's session and its path in the workspace, or `None` with no mission.
    pub(crate) fn resource_target(&self) -> Option<(Arc<ActionSession>, String)> {
        let runner = self.runner.as_ref()?;
        let path = runner.mission_relative_path()?.to_owned();
        let session = self.open_mission_session()?;
        Some((session, path))
    }

    /// Asks for a resource reload once the window can run it. Called when a mission opens.
    pub(crate) fn resource_mission_changed(&mut self, cx: &mut Context<Self>) {
        // The engine catalog belongs to the session, so a new mission asks again. Replies and
        // tasks from the old mission are dropped: the epoch moves on and the catalog task ends.
        let book = &mut self.resource_book;
        book.mission_epoch = book.mission_epoch.wrapping_add(1);
        book.catalog = CatalogState::NotLoaded;
        book.catalog_task = None;
        book.records.clear();
        book.item_errors.clear();
        book.push_tree(cx);
        self.mission_mission_changed(cx);
        self.push_completion_names(cx);
        let Some(handle) = self.window_handle else {
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                shell.update(cx, |this, cx| this.resource_start_over(window, cx));
            });
        });
    }

    /// Blanks the panel of the old mission, then reads the new one.
    fn resource_start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resource_blank_panel(window, cx);
        self.resource_reload(Vec::new(), window, cx);
        self.mission_reload(window, cx);
    }

    pub(crate) fn on_tree_event(
        &mut self,
        event: ResourceTreeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ResourceTreeEvent::Select { .. } => self.resource_select(window, cx),
            ResourceTreeEvent::Add { type_name, .. } => self.resource_add(type_name, window, cx),
            ResourceTreeEvent::Clone { name } => self.resource_clone(&name, window, cx),
            ResourceTreeEvent::Rename { name, new_name } => {
                self.resource_write(vec![WriteOp::Rename { name, new_name }], window, cx);
            }
            ResourceTreeEvent::Delete { name } => {
                self.resource_write(vec![WriteOp::Remove { name }], window, cx);
            }
        }
    }

    pub(crate) fn on_panel_event(
        &mut self,
        event: ResourcePanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ResourcePanelEvent::Apply { resource, changes } => {
                let ops = changes
                    .into_iter()
                    .map(|change| WriteOp::Set {
                        name: resource.clone(),
                        field: change.name,
                        value: change.value,
                    })
                    .collect();
                self.resource_write(ops, window, cx);
            }
            ResourcePanelEvent::ShowScript { .. } => self.set_active_tab(WorkTab::Script, cx),
            ResourcePanelEvent::OpenHelp { type_name } => {
                self.open_help_for(&type_name, window, cx);
            }
        }
    }

    fn resource_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resource_book.generation = self.resource_book.generation.wrapping_add(1);
        self.resource_load_detail(Vec::new(), window, cx);
    }

    fn resource_add(&mut self, type_name: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = unique_name(&type_name, &self.resource_book.records);
        let op = WriteOp::Add {
            type_name,
            name,
            clone_from: None,
        };
        self.resource_write(vec![op], window, cx);
    }

    fn resource_clone(&mut self, source: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self.resource_book.record(source).cloned() else {
            return;
        };
        let name = unique_name(source, &self.resource_book.records);
        let op = WriteOp::Add {
            type_name: record.type_name,
            name,
            clone_from: Some(source.to_owned()),
        };
        self.resource_write(vec![op], window, cx);
    }

    /// The reason a write may not start now, or `None` when it may.
    fn resource_refusal(&self, ops: &[WriteOp], cx: &Context<Self>) -> Option<String> {
        if self.resource_book.busy {
            return Some(
                "Another resource change is still running. Try again when it ends.".into(),
            );
        }
        let pane = self.script_pane.read(cx);
        if pane.is_unsynchronized() {
            return Some(
                "The file changed on disk. Keep the editor text or use the file text first.".into(),
            );
        }
        if pane.blocks_change(cx) {
            return Some(UNSAVED_TEXT.into());
        }
        let book = &self.resource_book;
        let has_set = ops.iter().any(|op| matches!(op, WriteOp::Set { .. }));
        if has_set && book.form_epoch != book.mission_epoch {
            return Some("The form is from another mission. Wait for it to reload.".into());
        }
        ops.iter().find_map(|op| {
            let record = self.resource_book.record(op.resource())?;
            let file = record.include.as_ref()?;
            Some(format!(
                "{} comes from {file}. It is read only.",
                record.name
            ))
        })
    }

    /// Shows a refusal beside the field of a form edit, or on the tree row of a tree action.
    fn refuse_writes(&mut self, ops: &[WriteOp], message: String, cx: &mut Context<Self>) {
        match ops.first() {
            Some(WriteOp::Set { field, .. }) => {
                let errors = [(field.clone(), message)];
                let panel = self.resource_book.panel.clone();
                panel.update(cx, |panel, cx| panel.set_errors(&errors, cx));
            }
            Some(op) => {
                self.resource_book
                    .item_errors
                    .insert(op.resource().to_owned(), message);
                self.resource_book.push_tree(cx);
            }
            None => {}
        }
        cx.notify();
    }

    /// Runs the writes in order on the background thread, unless a refusal applies.
    fn resource_write(&mut self, ops: Vec<WriteOp>, window: &mut Window, cx: &mut Context<Self>) {
        if ops.is_empty() {
            return;
        }
        if let Some(message) = self.resource_refusal(&ops, cx) {
            self.refuse_writes(&ops, message, cx);
            return;
        }
        let Some((session, path)) = self.resource_target() else {
            self.refuse_writes(&ops, crate::resource_book::NO_MISSION.into(), cx);
            return;
        };
        self.resource_book.busy = true;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = bg
                .spawn(async move { run_writes(&session, &path, &ops) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_writes(result, window, cx);
            });
        });
        self.resource_book.write_task = Some(task);
    }

    /// Takes the end of a write: records a failure, then reloads the tree and the script.
    fn finish_writes(
        &mut self,
        result: Result<(), WriteFailure>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resource_book.busy = false;
        self.resource_book.write_task = None;
        let errors = match result {
            Ok(()) => {
                self.resource_book.item_errors.clear();
                Vec::new()
            }
            Err(failure) => self.record_write_failure(failure),
        };
        // The editor re-reads the file. Its own guard refuses if the user typed meanwhile.
        self.script_mission_changed(cx);
        self.resource_reload(errors, window, cx);
    }

    /// Stores a failed write's message: beside the field for a `Set`, else on the tree row.
    fn record_write_failure(&mut self, failure: WriteFailure) -> Vec<(String, String)> {
        match failure.op.field() {
            Some(field) => vec![(field.to_owned(), failure.message)],
            None => {
                self.resource_book
                    .item_errors
                    .insert(failure.op.resource().to_owned(), failure.message);
                Vec::new()
            }
        }
    }

    /// Reads the resource list in the background and shows it. `errors` go to the panel after
    /// its fields are reloaded, so a failed edit keeps its message.
    pub(crate) fn resource_reload(
        &mut self,
        errors: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resource_book.busy {
            return;
        }
        let Some((session, path)) = self.resource_target() else {
            self.resource_show_none(window, cx);
            return;
        };
        self.resource_catalog_start(Arc::clone(&session), &path, window, cx);
        self.resource_book.generation = self.resource_book.generation.wrapping_add(1);
        let generation = self.resource_book.generation;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let listed = bg.spawn(async move { fetch_list(&session, &path) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_list(
                    ListLoad {
                        generation,
                        listed,
                        errors,
                    },
                    window,
                    cx,
                );
            });
        });
        self.resource_book.list_task = Some(task);
    }

    /// No mission: an empty tree, a notice and a blank panel.
    fn resource_show_none(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resource_book.records.clear();
        self.resource_book.notice = Some(crate::resource_book::NO_MISSION.to_string());
        self.resource_book.push_tree(cx);
        self.push_completion_names(cx);
        self.resource_blank_panel(window, cx);
    }

    /// No resource selected: a blank panel. The tree and its notice stay as they are.
    fn resource_blank_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.resource_book.panel.clone();
        let blank = ResourceForm::ready(String::new(), String::new(), Vec::new());
        panel.update(cx, |panel, cx| {
            panel.set_form(blank, window, cx);
            panel.set_errors(&[], cx);
        });
    }

    fn apply_list(&mut self, load: ListLoad, window: &mut Window, cx: &mut Context<Self>) {
        if load.generation != self.resource_book.generation {
            return;
        }
        let errors = load.errors;
        match load.listed {
            Ok(records) => {
                let mut notes = Vec::new();
                if records.is_empty() {
                    notes.push("This mission has no resources yet.".to_string());
                }
                notes.extend(self.catalog_note());
                self.resource_book.notice = (!notes.is_empty()).then(|| notes.join(" "));
                self.resource_book.records = records;
                self.resource_book.push_tree(cx);
                self.push_completion_names(cx);
                self.mission_push(cx);
                self.resource_load_detail(errors, window, cx);
            }
            Err(message) => {
                self.resource_book.records.clear();
                self.resource_book.notice = Some(format!("Resources could not be read. {message}"));
                self.resource_book.push_tree(cx);
                self.push_completion_names(cx);
            }
        }
    }

    /// Asks the session for the engine catalog once, off the interface thread. With no engine it
    /// settles at once and the panel keeps the script-only view. A failed ask is tried again.
    fn resource_catalog_start(
        &mut self,
        session: Arc<ActionSession>,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resource_book.catalog.settled() || self.resource_book.catalog_task.is_some() {
            return;
        }
        if !session.has_engine() {
            self.resource_book.catalog = CatalogState::NotConfigured;
            return;
        }
        let mission = session.workspace().join(path);
        let epoch = self.resource_book.mission_epoch;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let answer = bg
                .spawn(async move { session.engine_catalog(&mission) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_catalog(CatalogLoad { epoch, answer }, window, cx);
            });
        });
        self.resource_book.catalog_task = Some(task);
    }

    /// Keeps the catalog answer, refreshes the tree's add menu, and redraws the selected
    /// resource so its fields follow the engine's list. An answer from an older mission is
    /// dropped. A form with unapplied edits is left as it is.
    pub(crate) fn apply_catalog(
        &mut self,
        load: CatalogLoad,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if load.epoch != self.resource_book.mission_epoch {
            return;
        }
        self.resource_book.catalog = CatalogState::from_answer(load.answer);
        self.resource_book.catalog_task = None;
        if let CatalogState::Failed(message) = &self.resource_book.catalog {
            self.resource_book.notice =
                Some(format!("The engine's fields could not be read. {message}"));
        }
        self.resource_book.push_tree(cx);
        self.push_completion_names(cx);
        let edited = self.resource_book.panel.read(cx).form().modified_count() > 0;
        if self.resource_book.tree.read(cx).selected().is_some() && !edited {
            self.resource_load_detail(Vec::new(), window, cx);
        }
        cx.notify();
    }

    /// The note under the list about the engine's fields, or `None` when there is nothing to say.
    fn catalog_note(&self) -> Option<String> {
        match &self.resource_book.catalog {
            CatalogState::NotConfigured => Some(
                "No engine is configured, so the panel shows only the script's fields."
                    .to_string(),
            ),
            CatalogState::Ready(_) => Some(
                "Fields the script does not set are empty. The engine's default applies when the mission runs."
                    .to_string(),
            ),
            CatalogState::NotLoaded | CatalogState::Failed(_) => None,
        }
    }

    /// Reads the selected resource's fields and shows them in the panel.
    fn resource_load_detail(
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
        let errors = load.errors;
        let panel = self.resource_book.panel.clone();
        match load.detail {
            Ok(detail) => {
                let form = ResourceForm::ready(
                    detail.record.name.clone(),
                    detail.record.type_name.clone(),
                    field_specs_for(&self.resource_book.catalog, &detail),
                );
                self.resource_book.form_epoch = load.epoch;
                panel.update(cx, |panel, cx| {
                    panel.set_form(form, window, cx);
                    panel.set_truncation(
                        crate::resource_ops::cut_value_names(&detail),
                        detail.fields_truncated,
                        cx,
                    );
                    panel.set_errors(&errors, cx);
                });
            }
            Err(message) => {
                self.resource_book.notice = Some(message);
                cx.notify();
            }
        }
    }
}

/// A finished resource list read, with the generation it was started for.
struct ListLoad {
    generation: u64,
    listed: Result<Vec<ResourceRecord>, String>,
    errors: Vec<(String, String)>,
}

/// A finished detail read, with the generation and mission epoch it was started for.
struct DetailLoad {
    generation: u64,
    epoch: u64,
    detail: Result<ResourceDetail, String>,
    errors: Vec<(String, String)>,
}

/// A finished catalog ask, with the mission epoch it was started for.
pub(crate) struct CatalogLoad {
    pub(crate) epoch: u64,
    pub(crate) answer: Result<Arc<Catalog>, CatalogError>,
}
