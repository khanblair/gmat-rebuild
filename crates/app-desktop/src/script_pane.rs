//! The script editor in the main window. It loads the open mission's script and saves it
//! through the app-core script actions, as the user. It never writes the file itself.
//! A file changed on disk is never overwritten silently: the pane shows the unsynchronized
//! state and waits for the user to choose which text to keep.
//!
//! The pane keeps one `Source` (the mission's path and the session that opened it). Every
//! read, save and watch goes through that pair, so a save can never reach another mission.
//! At most one write is in flight. A newer save request waits for it (one is kept).

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Subscription, Task, Window, component::v_flex,
};
use ui::components::{CompletionSource, ScriptEditor, ScriptEditorEvent, ScriptSyncState};

mod actions;
mod bar;
mod diff;
mod feed;
mod io;
mod python;
mod recovery;
mod recovery_ui;
mod session;
mod state;
mod watch;

use diff::DiffPanel;
use feed::LoadMarks;
use io::SaveOutcome;
pub(crate) use io::{LoadedText, read_script};
pub(crate) use recovery::clear as clear_recovery;
pub(crate) use recovery::files_to_offer;
pub(crate) use recovery::recovery_path;
pub(crate) use recovery::save as save_recovery;
pub(crate) use session::SessionHold;

/// What the user asked for with a save shortcut or control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveIntent {
    Save,
    SaveAndSync,
    SyncAndRun,
}

/// Where the pane is in its life cycle. The message is shown as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PaneState {
    /// No mission is open.
    Empty,
    /// The script is being read.
    Loading,
    /// The editor text and the file agree, or the editor has unsaved text only.
    Ready,
    /// The file changed on disk while the editor had unsaved text. The user must choose.
    Unsynchronized,
    /// A load failed. The message says why. Save failures do not use this state.
    Failed(String),
}

/// Events for the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptPaneEvent {
    /// A save shortcut or control was used.
    SaveRequested(SaveIntent),
    /// The text was saved, so a Sync and Run may start the run now.
    SavedForRun,
    /// The last save request finished. `true` means the file now holds the editor text.
    SaveFinished(bool),
    RecoveryResolved,
}

/// The open mission: its path inside the workspace, the file on disk, and the session that
/// opened it. The pane reads and writes only through these.
#[derive(Clone)]
pub(crate) struct Source {
    pub(crate) path: String,
    pub(crate) file: PathBuf,
    pub(crate) recovery_file: Option<PathBuf>,
    pub(crate) session: Arc<SessionHold>,
}

pub(crate) struct ScriptPane {
    source: Option<Source>,
    editor: Entity<ScriptEditor>,
    /// The file text as last read from, or written to, disk.
    disk_text: String,
    digest: Option<String>,
    /// The disk text found when the file changed while the editor had unsaved text.
    changed_disk_text: Option<String>,
    changed_disk_digest: Option<String>,
    state: PaneState,
    /// Message from the last failed save. The text stays editable.
    save_error: Option<String>,
    /// A save is running on a background thread.
    saving: bool,
    /// One newer save request, kept while a save is running.
    queued: Option<SaveIntent>,
    generation: u64,
    task: Option<Task<()>>,
    watch_task: Option<Task<()>>,
    /// A mission to show, taken on the next render (which has a window to load into).
    pending_open: Option<Option<Source>>,
    marks: LoadMarks,
    /// The open mission's completion names, kept so they return when a `.py` file closes.
    completion: CompletionSource,
    /// The "Show changes" panel.
    diff: DiffPanel,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ScriptPaneEvent> for ScriptPane {}

/// Keeps the stronger of two save intents: a run wins over a plain save.
fn merge_intent(a: Option<SaveIntent>, b: Option<SaveIntent>) -> Option<SaveIntent> {
    match (a, b) {
        (Some(SaveIntent::SyncAndRun), _) | (_, Some(SaveIntent::SyncAndRun)) => {
            Some(SaveIntent::SyncAndRun)
        }
        (Some(SaveIntent::SaveAndSync), _) | (_, Some(SaveIntent::SaveAndSync)) => {
            Some(SaveIntent::SaveAndSync)
        }
        (a, b) => a.or(b),
    }
}

impl ScriptPane {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| ScriptEditor::new(window, cx));
        let subs = vec![cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &ScriptEditorEvent, window, cx| {
                this.on_editor_event(*event, window, cx);
            },
        )];
        Self {
            source: None,
            editor,
            disk_text: String::new(),
            digest: None,
            changed_disk_text: None,
            changed_disk_digest: None,
            state: PaneState::Empty,
            save_error: None,
            saving: false,
            queued: None,
            generation: 0,
            task: None,
            watch_task: None,
            pending_open: None,
            marks: LoadMarks::default(),
            completion: CompletionSource::default(),
            diff: DiffPanel::default(),
            _subs: subs,
        }
    }

    /// Queues the open mission for the next render. `None` means no mission is open.
    pub(crate) fn request_open(&mut self, source: Option<Source>, cx: &mut Context<Self>) {
        self.pending_open = Some(source);
        cx.notify();
    }

    fn show_empty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.blocks_change(cx) {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.source = None;
        self.watch_task = None;
        self.disk_text.clear();
        self.digest = None;
        self.changed_disk_text = None;
        self.changed_disk_digest = None;
        self.save_error = None;
        self.editor
            .update(cx, |editor, cx| editor.set_text("", window, cx));
        self.state = PaneState::Empty;
        self.refresh_sync(window, cx);
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> &PaneState {
        &self.state
    }

    /// The editor the pane shows. The Edit menu runs its commands on it.
    pub(crate) fn editor(&self) -> &Entity<ScriptEditor> {
        &self.editor
    }

    #[cfg(test)]
    pub(crate) fn source(&self) -> Option<Source> {
        self.source.clone()
    }

    #[cfg(test)]
    pub(crate) fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }

    /// Drops the editor text and goes back to the file text. Used by the "Discard" choice.
    pub(crate) fn discard_edits(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<PathBuf> {
        if self.saving || self.state != PaneState::Ready && self.state != PaneState::Unsynchronized
        {
            return None;
        }
        if let Some(disk) = self.changed_disk_text.take() {
            self.disk_text = disk;
            self.digest = self.changed_disk_digest.take();
        }
        let disk = self.disk_text.clone();
        self.editor
            .update(cx, |editor, cx| editor.set_text(&disk, window, cx));
        self.changed_disk_text = None;
        self.changed_disk_digest = None;
        self.save_error = None;
        self.state = PaneState::Ready;
        self.refresh_sync(window, cx);
        cx.notify();
        self.source
            .as_ref()
            .and_then(|source| source.recovery_file.clone())
    }

    /// Reads the mission's script in the background and shows it when the read finishes.
    /// Unsaved text or a save in flight keeps the old mission: the caller must ask first.
    pub(crate) fn open(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        if self.blocks_change(cx) {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.watch_task = None;
        // The previous file's text and digest must not stay while this one loads.
        self.disk_text.clear();
        self.digest = None;
        self.changed_disk_text = None;
        self.changed_disk_digest = None;
        self.save_error = None;
        let session = source.session.clone();
        let path = source.path.clone();
        let recovery_file = source.recovery_file.clone();
        let mission_file = source.file.clone();
        self.source = Some(source);
        self.apply_completion(cx);
        self.state = PaneState::Loading;
        self.refresh_sync(window, cx);
        let bg = cx.background_executor().clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let loaded = bg
                .spawn(async move {
                    let result = read_script(&session, &path);
                    let recovery = recovery_file
                        .as_ref()
                        .map(|file| recovery::load(file, &mission_file))
                        .unwrap_or(Ok(None));
                    (result, recovery)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_loaded(generation, loaded, window, cx);
            });
        }));
    }

    fn on_editor_event(
        &mut self,
        event: ScriptEditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let intent = match event {
            ScriptEditorEvent::TextChanged => {
                self.refresh_sync(window, cx);
                return;
            }
            ScriptEditorEvent::Save => SaveIntent::Save,
            ScriptEditorEvent::SaveAndSync => SaveIntent::SaveAndSync,
            ScriptEditorEvent::SyncAndRun => SaveIntent::SyncAndRun,
        };
        cx.emit(ScriptPaneEvent::SaveRequested(intent));
    }

    /// Saves the editor text over the file's last known text, through the mission's session.
    /// A save already running takes this request as its newer one (at most one is kept).
    /// Every call ends with `SaveFinished`, except a request that waits in the queue.
    pub(crate) fn save(&mut self, intent: SaveIntent, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            self.queued = merge_intent(self.queued, Some(intent));
            return;
        }
        if self.state != PaneState::Ready {
            self.save_error = Some(match self.state {
                PaneState::Unsynchronized => {
                    "The file changed on disk. Keep the editor text or use the file text first."
                        .to_string()
                }
                _ => "No script is open to save.".to_string(),
            });
            self.finish_save(intent, false, cx);
            return;
        }
        let Some(source) = self.source.clone() else {
            self.finish_save(intent, false, cx);
            return;
        };
        let text = self.editor.read(cx).text(cx).to_string();
        if text == self.disk_text {
            self.clear_recovery_then_finish(source.recovery_file, intent, window, cx);
            return;
        }
        if self.disk_text.is_empty() {
            self.save_error =
                Some("An empty script cannot be saved from the window yet.".to_string());
            self.finish_save(intent, false, cx);
            return;
        }
        self.saving = true;
        self.save_error = None;
        let old_text = self.disk_text.clone();
        let bg = cx.background_executor().clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = bg
                .spawn(async move { recovery_ui::run_save_and_clear(&source, old_text, text) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_save(intent, outcome, window, cx);
            });
        }));
    }

    /// Takes the save's outcome. A failed save keeps the editor text editable and shows the
    /// message. A queued request then runs; otherwise the save reports its result.
    fn apply_save(
        &mut self,
        intent: SaveIntent,
        outcome: SaveOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        self.task = None;
        let queued = self.queued.take();
        let ok = match outcome {
            SaveOutcome::Saved {
                text,
                digest,
                recovery_warning,
            } => {
                self.disk_text = text;
                self.digest = Some(digest);
                self.state = PaneState::Ready;
                self.save_error = recovery_warning.map(|_| {
                    "Script saved, but saved recovery text could not be cleared.".to_string()
                });
                true
            }
            SaveOutcome::Changed { disk, digest } => {
                self.changed_disk_text = Some(disk);
                self.changed_disk_digest = Some(digest);
                self.state = PaneState::Unsynchronized;
                self.save_error = None;
                false
            }
            SaveOutcome::Failed(message) => {
                self.save_error = Some(message);
                false
            }
        };
        self.refresh_sync(window, cx);
        match queued {
            Some(next) => {
                let carry = (ok && intent == SaveIntent::SyncAndRun).then_some(intent);
                let next = merge_intent(Some(next), carry).unwrap_or(next);
                self.save(next, window, cx);
            }
            None => self.finish_save(intent, ok, cx),
        }
        cx.notify();
    }

    /// Emits the save's end: a run request after a good save, then the result.
    fn finish_save(&mut self, intent: SaveIntent, ok: bool, cx: &mut Context<Self>) {
        if ok && intent == SaveIntent::SyncAndRun {
            cx.emit(ScriptPaneEvent::SavedForRun);
        }
        cx.emit(ScriptPaneEvent::SaveFinished(ok));
        cx.notify();
    }

    /// Unsynchronized: keep the editor text. The file text becomes the base for the next
    /// save, so the next save replaces the file's changed text with the editor text.
    pub(crate) fn keep_editor_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state != PaneState::Unsynchronized {
            return;
        }
        if let Some(disk) = self.changed_disk_text.take() {
            self.disk_text = disk;
            self.digest = self.changed_disk_digest.take();
        }
        self.state = PaneState::Ready;
        self.refresh_sync(window, cx);
        cx.notify();
    }

    /// Unsynchronized: take the file text and drop the editor text.
    pub(crate) fn use_file_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state != PaneState::Unsynchronized {
            return;
        }
        let Some(disk) = self.changed_disk_text.take() else {
            return;
        };
        self.editor
            .update(cx, |editor, cx| editor.set_text(&disk, window, cx));
        self.disk_text = disk;
        self.digest = self.changed_disk_digest.take();
        self.state = PaneState::Ready;
        self.refresh_sync(window, cx);
        cx.notify();
    }

    /// The sync state the Script tab shows, for the status bar.
    pub(crate) fn sync_state(&self, cx: &gpui_kit::App) -> ScriptSyncState {
        self.editor.read(cx).sync_state()
    }

    /// Shows the sync state beside the editor.
    fn refresh_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sync = match self.state {
            PaneState::Empty | PaneState::Loading | PaneState::Failed(_) => {
                ScriptSyncState::ReadOnly
            }
            PaneState::Unsynchronized => ScriptSyncState::Unsynchronized,
            PaneState::Ready => {
                if self.is_dirty(cx) {
                    ScriptSyncState::ScriptModified
                } else {
                    ScriptSyncState::Synchronized
                }
            }
        };
        self.editor
            .update(cx, |editor, cx| editor.set_sync_state(sync, window, cx));
        self.refresh_marks(cx);
        self.refresh_diff(window, cx);
    }
}

impl Render for ScriptPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.blocks_change(cx)
            && let Some(source) = self.pending_open.take()
        {
            match source {
                Some(source) => self.open(source, window, cx),
                None => self.show_empty(window, cx),
            }
        }
        if self.save_error.is_none() && self.state == PaneState::Empty {
            return actions::render_no_mission(cx).into_any_element();
        }
        let message = match (&self.save_error, &self.state) {
            (Some(error), _) => error.clone(),
            (None, PaneState::Empty) => String::new(),
            (None, PaneState::Loading) => "Loading the script...".to_string(),
            (None, PaneState::Ready) => String::new(),
            (None, PaneState::Unsynchronized) => {
                "The file changed on disk. Keep the editor text or use the file text.".to_string()
            }
            (None, PaneState::Failed(message)) => message.clone(),
        };
        let mut column = v_flex().size_full().min_h_0().min_w_0();
        if self.state != PaneState::Empty {
            column = column.child(self.render_bar(cx));
        }
        if let Some(line) = self.render_message_line(message, cx) {
            column = column.child(line);
        }
        column.child(self.render_body(cx)).into_any_element()
    }
}
