//! The script editor in the main window. It loads the open mission's script and saves it
//! through the app-core script actions, as the user. It never writes the file itself.
//! A file changed on disk is never overwritten silently: the pane shows the unsynchronized
//! state and waits for the user to choose which text to keep.

use std::sync::Arc;

use app_core::actions::{ActionOutput, ActionSession};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    Styled, Subscription, Task, Window,
    component::{ActiveTheme as _, Sizable as _, button::Button, h_flex, v_flex},
    div,
};
use serde_json::json;
use ui::components::{ScriptEditor, ScriptEditorEvent, ScriptSyncState};

/// Lines asked for per `script.read` call. The action caps a call at its own limit too.
const PAGE_LINES: usize = 2000;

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
    /// A load or save failed. The message says why.
    Failed(String),
}

/// Events for the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptPaneEvent {
    /// A save shortcut or control was used. The window passes its open session.
    SaveRequested(SaveIntent),
    /// The text was saved, so a Sync and Run may start the run now.
    SavedForRun,
}

/// The script text as the file holds it, with the digest the action reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoadedText {
    pub(crate) text: String,
    pub(crate) digest: String,
}

/// Reads the whole script with `script.read`, page by page, as the user.
/// A digest that changes between pages means the file changed while reading.
pub(crate) fn read_script(session: &ActionSession, path: &str) -> Result<LoadedText, String> {
    let mut text = String::new();
    let mut first_line = 1usize;
    let mut digest: Option<String> = None;
    loop {
        let args = json!({
            "path": path,
            "first_line": first_line,
            "line_count": PAGE_LINES,
        });
        let output = session
            .run_as_user("script.read", args)
            .map_err(|err| err.to_string())?;
        let ActionOutput::ScriptRead {
            text: page,
            line_count,
            truncated,
            digest: page_digest,
            ..
        } = output
        else {
            return Err("The script could not be read: unexpected reply.".to_string());
        };
        match &digest {
            Some(first) if *first != page_digest => {
                return Err("The script changed while it was being read. Try again.".to_string());
            }
            Some(_) => {}
            None => digest = Some(page_digest),
        }
        text.push_str(&page);
        if !truncated {
            break;
        }
        if line_count == 0 {
            return Err("The script could not be read to its end.".to_string());
        }
        first_line += line_count;
    }
    Ok(LoadedText {
        text,
        digest: digest.unwrap_or_default(),
    })
}

/// Result of one save attempt, sent back from the background thread.
enum SaveOutcome {
    Saved {
        text: String,
        digest: String,
    },
    /// The file no longer matches what the pane last read or wrote.
    Changed {
        disk: String,
    },
    Failed(String),
}

pub(crate) struct ScriptPane {
    path: Option<String>,
    editor: Entity<ScriptEditor>,
    /// The file text as last read from, or written to, disk.
    disk_text: String,
    digest: Option<String>,
    /// The disk text found when a save failed because the file changed.
    changed_disk_text: Option<String>,
    state: PaneState,
    generation: u64,
    task: Option<Task<()>>,
    /// A mission to show, taken on the next render (which has a window to load into).
    pending_open: Option<(Option<String>, Option<Arc<ActionSession>>)>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ScriptPaneEvent> for ScriptPane {}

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
            path: None,
            editor,
            disk_text: String::new(),
            digest: None,
            changed_disk_text: None,
            state: PaneState::Empty,
            generation: 0,
            task: None,
            pending_open: None,
            _subs: subs,
        }
    }

    /// Queues the open mission for the next render. `None` means no mission is open.
    pub(crate) fn request_open(
        &mut self,
        path: Option<String>,
        session: Option<Arc<ActionSession>>,
        cx: &mut Context<Self>,
    ) {
        self.pending_open = Some((path, session));
        cx.notify();
    }

    fn show_empty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dirty(cx) {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.path = None;
        self.disk_text.clear();
        self.digest = None;
        self.changed_disk_text = None;
        self.editor
            .update(cx, |editor, cx| editor.set_text("", window, cx));
        self.state = PaneState::Empty;
        self.refresh_sync(window, cx);
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> &PaneState {
        &self.state
    }

    #[cfg(test)]
    pub(crate) fn editor(&self) -> &Entity<ScriptEditor> {
        &self.editor
    }

    /// True when the editor text differs from the file text the pane holds.
    pub(crate) fn is_dirty(&self, cx: &App) -> bool {
        self.editor.read(cx).text(cx).as_ref() != self.disk_text
    }

    /// Reads `path` in the background and shows it in the editor when the read finishes.
    /// Unsaved editor text is kept: the pane then stays with its old path and the caller
    /// must ask the user first.
    pub(crate) fn open(
        &mut self,
        path: String,
        session: Option<Arc<ActionSession>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dirty(cx) {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.path = Some(path.clone());
        self.changed_disk_text = None;
        let Some(session) = session else {
            self.state = PaneState::Empty;
            cx.notify();
            return;
        };
        self.state = PaneState::Loading;
        let bg = cx.background_executor().clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = bg.spawn(async move { read_script(&session, &path) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_loaded(generation, result, window, cx);
            });
        }));
    }

    fn apply_loaded(
        &mut self,
        generation: u64,
        result: Result<LoadedText, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        match result {
            Ok(loaded) => {
                self.disk_text = loaded.text.clone();
                self.digest = Some(loaded.digest);
                self.editor
                    .update(cx, |editor, cx| editor.set_text(&loaded.text, window, cx));
                self.state = PaneState::Ready;
            }
            Err(message) => {
                self.disk_text.clear();
                self.digest = None;
                self.editor
                    .update(cx, |editor, cx| editor.set_text("", window, cx));
                self.state = PaneState::Failed(message);
            }
        }
        self.refresh_sync(window, cx);
        cx.notify();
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

    /// Saves the editor text over the file's last known text, as the user.
    /// The window passes its session. A Sync and Run emits `SavedForRun` only after the
    /// save succeeds, so a failed save never starts a run.
    pub(crate) fn save(
        &mut self,
        intent: SaveIntent,
        session: Option<Arc<ActionSession>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state != PaneState::Ready {
            return;
        }
        let (Some(path), Some(session)) = (self.path.clone(), session) else {
            return;
        };
        let text = self.editor.read(cx).text(cx).to_string();
        if text == self.disk_text {
            self.finish_save(intent, cx);
            return;
        }
        if self.disk_text.is_empty() {
            self.state = PaneState::Failed(
                "An empty script cannot be saved from the window yet.".to_string(),
            );
            cx.notify();
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let old_text = self.disk_text.clone();
        let bg = cx.background_executor().clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = bg
                .spawn(async move { run_save(&session, &path, old_text, text) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_save((generation, intent), outcome, window, cx);
            });
        }));
    }

    /// `ticket` is the save's generation and the user's intent, from `save`.
    fn apply_save(
        &mut self,
        ticket: (u64, SaveIntent),
        outcome: SaveOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (generation, intent) = ticket;
        if generation != self.generation {
            return;
        }
        match outcome {
            SaveOutcome::Saved { text, digest } => {
                self.disk_text = text;
                self.digest = Some(digest);
                self.state = PaneState::Ready;
                self.finish_save(intent, cx);
            }
            SaveOutcome::Changed { disk } => {
                self.changed_disk_text = Some(disk);
                self.state = PaneState::Unsynchronized;
            }
            SaveOutcome::Failed(message) => {
                self.state = PaneState::Failed(message);
            }
        }
        self.refresh_sync(window, cx);
        cx.notify();
    }

    /// Runs the event that follows a successful or unneeded save.
    fn finish_save(&mut self, intent: SaveIntent, cx: &mut Context<Self>) {
        if intent == SaveIntent::SyncAndRun {
            cx.emit(ScriptPaneEvent::SavedForRun);
        }
    }

    /// Unsynchronized: keep the editor text. The file text becomes the base for the next
    /// save, so the next save replaces the file's changed text with the editor text.
    pub(crate) fn keep_editor_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state != PaneState::Unsynchronized {
            return;
        }
        if let Some(disk) = self.changed_disk_text.take() {
            self.disk_text = disk;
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
        self.state = PaneState::Ready;
        self.refresh_sync(window, cx);
        cx.notify();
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
    }
}

/// Runs on the background thread. Writes the editor text over the file's last known text.
fn run_save(session: &ActionSession, path: &str, old_text: String, text: String) -> SaveOutcome {
    let args = json!({
        "path": path,
        "old_text": old_text.clone(),
        "new_text": text.clone(),
    });
    match session.run_as_user("script.edit", args) {
        Ok(ActionOutput::ScriptEdit { after_digest, .. }) => SaveOutcome::Saved {
            text,
            digest: after_digest,
        },
        Ok(_) => SaveOutcome::Failed("The save returned an unexpected reply.".to_string()),
        Err(err) => match read_script(session, path) {
            Ok(disk) if disk.text != old_text => SaveOutcome::Changed { disk: disk.text },
            Ok(_) => SaveOutcome::Failed(err.to_string()),
            Err(read_err) => SaveOutcome::Failed(read_err),
        },
    }
}

impl Render for ScriptPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((path, session)) = self.pending_open.take() {
            match path {
                Some(path) => self.open(path, session, window, cx),
                None => self.show_empty(window, cx),
            }
        }
        let message = match &self.state {
            PaneState::Empty => "No mission is open.".to_string(),
            PaneState::Loading => "Loading the script...".to_string(),
            PaneState::Ready => String::new(),
            PaneState::Unsynchronized => {
                "The file changed on disk. Keep the editor text or use the file text.".to_string()
            }
            PaneState::Failed(message) => message.clone(),
        };
        let theme = cx.theme();
        let choice = (self.state == PaneState::Unsynchronized).then(|| {
            h_flex()
                .gap_2()
                .px_2()
                .child(
                    Button::new("script-keep-editor")
                        .small()
                        .label("Keep editor text")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.keep_editor_text(window, cx);
                        })),
                )
                .child(
                    Button::new("script-use-file")
                        .small()
                        .label("Use file text")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.use_file_text(window, cx);
                        })),
                )
        });
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .px_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(message),
            )
            .children(choice)
            .child(div().flex_1().min_h_0().child(self.editor.clone()))
    }
}
