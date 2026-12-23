//! Guards on the script editor's unsaved text. Opening another mission, closing the window,
//! quitting and every Run go through here, so none of them can drop text or run an old file.
//! The prompt offers Save, Discard and Cancel. A Save that fails keeps the text and stops.

use std::path::PathBuf;

use gpui_kit::{App, Context, PromptLevel, Window};

use crate::script_pane::SaveIntent;
use crate::shell::MainWindow;

/// What to do once the user has answered the unsaved-text prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AfterConfirm {
    OpenMission(PathBuf),
    /// Shows a `.py` file of the workspace, by its path under the workspace folder.
    OpenPython(String),
    /// Shows the new mission save panel. It runs only after the script's text is saved or
    /// discarded, so a cancel leaves no file behind.
    NewMission,
    CloseWindow,
    Quit,
}

const PROMPT_SAVE: usize = 0;
const PROMPT_DISCARD: usize = 1;

impl MainWindow {
    /// True when the script editor holds unsaved text or a save is running.
    pub(crate) fn script_blocks_change(&self, cx: &Context<Self>) -> bool {
        self.script_pane.read(cx).blocks_change(cx)
    }

    /// Returns `true` when the caller may go on. Otherwise a prompt is shown, and `after`
    /// runs when the user saves or discards successfully. A save already in flight refuses.
    pub(crate) fn confirm_script_change(
        &mut self,
        after: AfterConfirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.script_prompt_open || self.script_after_save.is_some() {
            self.set_notice("Answer the script prompt first.", cx);
            return false;
        }
        if !self.script_blocks_change(cx) {
            return true;
        }
        if self.script_pane.read(cx).is_saving() {
            self.set_notice("Wait for the script save to finish.", cx);
            return false;
        }
        let answers = ["Save", "Discard", "Cancel"];
        let reply = window.prompt(
            PromptLevel::Warning,
            "Save the changes to the script?",
            Some("The script has unsaved text. Save it, discard it, or cancel."),
            &answers,
            cx,
        );
        self.script_prompt_open = true;
        cx.spawn_in(window, async move |this, cx| {
            let choice = reply.await.ok();
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_script_prompt(choice, after, window, cx);
            });
        })
        .detach();
        false
    }

    fn finish_script_prompt(
        &mut self,
        choice: Option<usize>,
        after: AfterConfirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.script_prompt_open = false;
        if let Some(choice) = choice {
            self.script_prompt_answer(choice, after, window, cx);
        }
    }

    fn script_prompt_answer(
        &mut self,
        choice: usize,
        after: AfterConfirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match choice {
            PROMPT_SAVE => {
                self.script_after_save = Some(after);
                let pane = self.script_pane.clone();
                pane.update(cx, |pane, cx| pane.save(SaveIntent::Save, window, cx));
            }
            PROMPT_DISCARD => {
                let pane = self.script_pane.clone();
                let path = pane.update(cx, |pane, cx| pane.discard_edits(window, cx));
                if let Some(path) = path {
                    self.clear_discard_and_resume(path, after, window, cx);
                } else {
                    self.resume_after(after, window, cx);
                }
            }
            _ => {}
        }
    }

    fn clear_discard_and_resume(
        &mut self,
        path: PathBuf,
        after: AfterConfirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = bg
                .spawn(async move { crate::script_pane::clear_recovery(&path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_discard(result, after, window, cx);
            });
        })
        .detach();
    }

    fn finish_discard(
        &mut self,
        result: Result<(), String>,
        after: AfterConfirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if result.is_err() {
            self.set_notice("Could not clear saved script recovery.", cx);
        }
        self.resume_after(after, window, cx);
    }

    /// Called when a save request finished. A save that the prompt asked for resumes its
    /// action only when it succeeded.
    pub(crate) fn on_script_save_finished(
        &mut self,
        ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ok {
            // The file changed on save, so the resource list may have changed too.
            self.resource_reload(Vec::new(), window, cx);
        }
        let Some(after) = self.script_after_save.take() else {
            return;
        };
        if ok {
            self.resume_after(after, window, cx);
        }
    }

    fn resume_after(&mut self, after: AfterConfirm, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            AfterConfirm::OpenMission(path) => self.open_mission(path, cx),
            AfterConfirm::OpenPython(rel) => self.show_python_file(rel, cx),
            AfterConfirm::NewMission => self.show_new_mission_panel(window, cx),
            AfterConfirm::CloseWindow => {
                if self.handle_window_should_close(window, cx) {
                    window.remove_window();
                }
            }
            AfterConfirm::Quit => self.request_quit(window, cx),
        }
    }

    /// Why the toolbar Save control is off, or `None` when the script has changes to save.
    pub(crate) fn save_blocked_reason(&self, cx: &App) -> Option<&'static str> {
        let pane = self.script_pane.read(cx);
        if pane.is_saving() {
            Some("The save is already running.")
        } else if !pane.is_dirty(cx) {
            Some("Nothing to save. The script has no unsaved changes.")
        } else {
            None
        }
    }

    /// Saves the script editor's text through the pane's own save path (`SaveIntent::Save`).
    pub(crate) fn save_from_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.save_blocked_reason(cx).is_some() {
            return;
        }
        let pane = self.script_pane.clone();
        pane.update(cx, |pane, cx| pane.save(SaveIntent::Save, window, cx));
    }

    /// Opens a mission the user picked. Unsaved script text is asked about first.
    pub(crate) fn request_open_mission(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.confirm_script_change(AfterConfirm::OpenMission(path.clone()), window, cx) {
            self.open_mission(path, cx);
        }
    }

    /// True when the editor holds a `.py` file. Run does not save it: the mission runs from disk.
    pub(crate) fn script_shows_python(&self, cx: &Context<Self>) -> bool {
        self.script_pane.read(cx).shows_python()
    }

    /// Run from the window (Cmd+R, the Run control). Unsaved mission text, or a save in flight,
    /// is saved first; the run starts only when that save succeeds. A `.py` file is never saved
    /// by a run.
    pub(crate) fn run_from_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.script_blocks_change(cx) && !self.script_shows_python(cx) {
            let pane = self.script_pane.clone();
            pane.update(cx, |pane, cx| pane.save(SaveIntent::SyncAndRun, window, cx));
        } else {
            self.start_run(cx);
        }
    }

    /// Run from a control that has no window handle (the toolbar). It defers to the window
    /// when the script has unsaved text, so the save and the run share one path.
    pub(crate) fn run_from_toolbar(&mut self, cx: &mut Context<Self>) {
        if !self.script_blocks_change(cx) || self.script_shows_python(cx) {
            self.start_run(cx);
            return;
        }
        let Some(handle) = self.window_handle else {
            self.set_notice("Save the script before running it.", cx);
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                shell.update(cx, |this, cx| this.run_from_window(window, cx));
            });
        });
    }
}
