//! Event handling for the mission tree and command panel, and the reads and writes they start.
//! Reads and writes run on the background thread through `mission_ops`; the replies land here on
//! the interface thread. A write is refused while the script has unsaved text, as the resource
//! writes are, so an edit never overwrites what the user typed in the editor.

use gpui_kit::{Context, Window};
use ui::components::{CommandPanelEvent, MissionTreeEvent};

use crate::command_templates::{addable_command_types, command_template_at};
use crate::mission_ops::{
    Listing, Place, SeqWrite, after_place, append_place, before_place, edit_write, enclosing_block,
    fetch_listing, listed_at, move_place, read_only_reason, rename_write, run_write,
    shared_start_lines, tree_commands,
};
use crate::resource_book::NO_MISSION;
use crate::resource_events::UNSAVED_TEXT;
use crate::shell::MainWindow;

/// A finished `sequence.list` read, with the generation and mission epoch it was started for.
struct ListingLoad {
    generation: u64,
    epoch: u64,
    listed: Result<Listing, String>,
}

/// Builds the insert write for a command of the given type at a resolved place.
/// `enclosing` is the kind and name of the block the place is inside, or None at the top level.
fn insert_write(
    place: Result<Place, String>,
    type_name: &str,
    resources: &[crate::resource_ops::ResourceRecord],
    enclosing: Option<(String, String)>,
) -> Result<SeqWrite, String> {
    let block = enclosing
        .as_ref()
        .map(|(kind, name)| (kind.as_str(), name.as_str()));
    let text = command_template_at(type_name, resources, block).ok_or_else(|| {
        "The mission lacks resources for this command, or it cannot go at this place.".to_string()
    })?;
    place.map(|place| SeqWrite::Insert { place, text })
}

impl MainWindow {
    /// Drops the old mission's commands when a different mission opens. The reload comes later,
    /// from `resource_start_over`, once the window can run it.
    pub(crate) fn mission_mission_changed(&mut self, cx: &mut Context<Self>) {
        let book = &mut self.mission_book;
        book.mission_epoch = book.mission_epoch.wrapping_add(1);
        book.listing = Listing::default();
        book.errors.clear();
        book.action_error = None;
        book.list_task = None;
        self.summary_mission_changed(cx);
        self.mission_push(cx);
        self.mission_show_selected(cx);
    }

    /// Reads the mission sequence in the background and shows it. With no mission, the tree is
    /// empty and the notice says so.
    pub(crate) fn mission_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mission_book.busy {
            return;
        }
        let Some((session, path)) = self.resource_target() else {
            self.mission_book.listing = Listing::default();
            self.mission_book.notice = Some(NO_MISSION.to_string());
            self.mission_push(cx);
            self.mission_show_selected(cx);
            return;
        };
        self.mission_book.generation = self.mission_book.generation.wrapping_add(1);
        let generation = self.mission_book.generation;
        let epoch = self.mission_book.mission_epoch;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let listed = bg
                .spawn(async move { fetch_listing(&session, &path) })
                .await;
            let _ = this.update_in(cx, |this, _window, cx| {
                this.mission_apply_list(
                    ListingLoad {
                        generation,
                        epoch,
                        listed,
                    },
                    cx,
                );
            });
        });
        self.mission_book.list_task = Some(task);
    }

    /// Shows a finished read. A reply from an older reload or mission is dropped.
    fn mission_apply_list(&mut self, load: ListingLoad, cx: &mut Context<Self>) {
        if load.generation != self.mission_book.generation
            || load.epoch != self.mission_book.mission_epoch
        {
            return;
        }
        match load.listed {
            Ok(listing) => {
                let empty = listing.commands.is_empty();
                self.mission_book.notice =
                    empty.then(|| "This mission has no commands yet.".to_string());
                self.mission_book.listing = listing;
            }
            Err(message) => {
                self.mission_book.listing = Listing::default();
                self.mission_book.notice =
                    Some(format!("Mission commands could not be read. {message}"));
            }
        }
        self.mission_push(cx);
        self.mission_show_selected(cx);
        cx.notify();
    }

    /// Puts the listing and the action errors into the tree.
    pub(crate) fn mission_push(&self, cx: &mut Context<Self>) {
        let items = tree_commands(
            &self.mission_book.listing.commands,
            &self.mission_book.errors,
            &self.resource_book.records,
        );
        self.mission_book.tree.update(cx, |tree, cx| {
            tree.set_commands(
                items,
                addable_command_types(&self.resource_book.records),
                cx,
            )
        });
    }

    /// Shows the selected command in the panel, or empties the panel when no command is selected.
    fn mission_show_selected(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .mission_book
            .tree
            .read(cx)
            .selected()
            .map(|path| path.to_vec());
        // A command that shares its line is read only: the panel stays empty and the notice says why.
        let read_only = selected
            .as_deref()
            .and_then(|path| read_only_reason(&self.mission_book.listing.commands, path));
        let shown = selected.and_then(|path| {
            listed_at(&self.mission_book.listing.commands, &path)
                .filter(|_| read_only.is_none())
                .map(|command| (command.kind.clone(), command.text.clone()))
        });
        self.mission_book.read_only_notice = read_only.map(str::to_string);
        let panel = self.mission_book.panel.clone();
        panel.update(cx, |panel, cx| match shown {
            Some((kind, text)) => panel.set_command(kind, text, cx),
            None => panel.clear(cx),
        });
    }

    /// Routes a tree event to the read or the write it asks for.
    pub(crate) fn on_mission_tree_event(
        &mut self,
        event: MissionTreeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            MissionTreeEvent::Select { path } => {
                self.mission_book.panel_closed = false;
                self.mission_show_selected(cx);
                // The command panel takes room under the outline, so the row moves into view.
                self.mission_book
                    .tree
                    .update(cx, |tree, cx| tree.reveal_selected(cx));
                self.summary_select(Some(path), window, cx);
            }
            MissionTreeEvent::Activate { path } => self.summary_open(Some(path), window, cx),
            MissionTreeEvent::Summary { path } => self.summary_toggle(Some(path), window, cx),
            MissionTreeEvent::Append { type_name } => {
                let place = Ok(append_place(&self.mission_book.listing.commands));
                self.mission_insert(
                    insert_write(place, &type_name, &self.resource_book.records, None),
                    None,
                    window,
                    cx,
                );
            }
            MissionTreeEvent::InsertBefore { path, type_name } => {
                let commands = &self.mission_book.listing.commands;
                let place = before_place(commands, &path);
                let enclosing = enclosing_block(commands, &path);
                self.mission_insert(
                    insert_write(place, &type_name, &self.resource_book.records, enclosing),
                    Some(path),
                    window,
                    cx,
                );
            }
            MissionTreeEvent::InsertAfter { path, type_name } => {
                let commands = &self.mission_book.listing.commands;
                let place = after_place(commands, &path);
                let enclosing = enclosing_block(commands, &path);
                self.mission_insert(
                    insert_write(place, &type_name, &self.resource_book.records, enclosing),
                    Some(path),
                    window,
                    cx,
                );
            }
            MissionTreeEvent::Rename { path, new_name } => {
                self.mission_rename(&path, &new_name, window, cx);
            }
            MissionTreeEvent::Delete { path } => self.mission_delete(&path, window, cx),
            MissionTreeEvent::Move { path, up } => self.mission_move(&path, up, window, cx),
        }
    }

    /// Routes a field edit of the command panel to a write of the whole command text.
    pub(crate) fn on_command_panel_event(
        &mut self,
        event: CommandPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_statement = match event {
            CommandPanelEvent::StatementChanged { new_statement, .. } => new_statement,
            CommandPanelEvent::Close => {
                self.mission_book.panel_closed = true;
                cx.notify();
                return;
            }
            CommandPanelEvent::ShowSummary => {
                let path = self
                    .mission_book
                    .tree
                    .read(cx)
                    .selected()
                    .map(|path| path.to_vec());
                self.summary_toggle(path, window, cx);
                return;
            }
        };
        let Some(path) = self
            .mission_book
            .tree
            .read(cx)
            .selected()
            .map(|path| path.to_vec())
        else {
            return;
        };
        let Some(command) = listed_at(&self.mission_book.listing.commands, &path).cloned() else {
            return;
        };
        if shared_start_lines(&self.mission_book.listing.commands).contains(&command.line) {
            self.mission_fail(
                Some(path),
                "Another command shares this line. Edit the script directly.".to_string(),
                cx,
            );
            return;
        }
        match edit_write(&command, &new_statement) {
            Ok(write) => self.mission_write(write, Some(path), window, cx),
            Err(message) => self.mission_fail(Some(path), message, cx),
        }
    }

    fn mission_insert(
        &mut self,
        write: Result<SeqWrite, String>,
        error_path: Option<Vec<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match write {
            Ok(write) => self.mission_write(write, error_path, window, cx),
            Err(message) => self.mission_fail(error_path, message, cx),
        }
    }

    fn mission_rename(
        &mut self,
        path: &[usize],
        new_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(command) = listed_at(&self.mission_book.listing.commands, path).cloned() else {
            self.mission_fail(Some(path.to_vec()), NOT_THERE.to_string(), cx);
            return;
        };
        match rename_write(&command, new_name) {
            Ok(write) => self.mission_write(write, Some(path.to_vec()), window, cx),
            Err(message) => self.mission_fail(Some(path.to_vec()), message, cx),
        }
    }

    fn mission_delete(&mut self, path: &[usize], window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = listed_at(&self.mission_book.listing.commands, path).map(|c| c.line)
        else {
            self.mission_fail(Some(path.to_vec()), NOT_THERE.to_string(), cx);
            return;
        };
        self.mission_write(SeqWrite::Remove { line }, Some(path.to_vec()), window, cx);
    }

    fn mission_move(
        &mut self,
        path: &[usize],
        up: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let commands = &self.mission_book.listing.commands;
        let line = listed_at(commands, path).map(|command| command.line);
        let target = move_place(commands, path, up);
        match (line, target) {
            (Some(line), Ok(Some(place))) => {
                self.mission_write(
                    SeqWrite::Move { line, place },
                    Some(path.to_vec()),
                    window,
                    cx,
                );
            }
            // Already at the end in that direction: nothing to do.
            (Some(_), Ok(None)) => {}
            (_, Err(message)) => self.mission_fail(Some(path.to_vec()), message, cx),
            (None, _) => self.mission_fail(Some(path.to_vec()), NOT_THERE.to_string(), cx),
        }
    }

    /// The reason a write may not start now, or `None` when it may.
    fn mission_refusal(&self, cx: &Context<Self>) -> Option<String> {
        if self.mission_book.busy {
            return Some("Another mission change is still running. Try again when it ends.".into());
        }
        if self.resource_book.busy {
            return Some("A resource change is still running. Try again when it ends.".into());
        }
        let panes = self.script_panes();
        if panes.iter().any(|pane| pane.read(cx).is_unsynchronized()) {
            return Some(
                "The file changed on disk. Keep the editor text or use the file text first.".into(),
            );
        }
        if panes.iter().any(|pane| pane.read(cx).blocks_change(cx)) {
            return Some(UNSAVED_TEXT.into());
        }
        if self.mission_book.listing.digest.is_empty() {
            return Some("The mission commands are not read yet. Try again when they load.".into());
        }
        None
    }

    /// Runs one write in the background, unless a refusal applies. The write is checked against
    /// the digest of the listing it was planned on.
    fn mission_write(
        &mut self,
        write: SeqWrite,
        error_path: Option<Vec<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(message) = self.mission_refusal(cx) {
            self.mission_fail(error_path, message, cx);
            return;
        }
        let Some((session, path)) = self.resource_target() else {
            self.mission_fail(error_path, NO_MISSION.into(), cx);
            return;
        };
        let digest = self.mission_book.listing.digest.clone();
        self.mission_book.busy = true;
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = bg
                .spawn(async move { run_write(&session, &path, &digest, &write) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.mission_finish(result, error_path, window, cx);
            });
        });
        self.mission_book.write_task = Some(task);
    }

    /// Takes the end of a write. A failure is shown on its command, or above the tree when the
    /// write has no command. Then the tree, the panel, the script and the resources reload.
    fn mission_finish(
        &mut self,
        result: Result<(), String>,
        error_path: Option<Vec<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mission_book.busy = false;
        self.mission_book.write_task = None;
        match result {
            Ok(()) => {
                self.mission_book.errors.clear();
                self.mission_book.action_error = None;
            }
            Err(message) => self.mission_fail(error_path, message, cx),
        }
        // The editor re-reads the file. Its own guard refuses if the user typed meanwhile.
        self.script_mission_changed(cx);
        self.mission_reload(window, cx);
        self.resource_reload(Vec::new(), window, cx);
    }

    /// Shows a refusal or an action error: on the command's row when there is one, else above
    /// the tree.
    fn mission_fail(
        &mut self,
        error_path: Option<Vec<usize>>,
        message: String,
        cx: &mut Context<Self>,
    ) {
        match error_path {
            Some(path) => {
                self.mission_book.errors.insert(path, message);
                self.mission_push(cx);
            }
            None => self.mission_book.action_error = Some(message),
        }
        cx.notify();
    }
}

/// Message for a path that no longer names a command.
const NOT_THERE: &str = "The command is no longer in the mission. Reload and try again.";
