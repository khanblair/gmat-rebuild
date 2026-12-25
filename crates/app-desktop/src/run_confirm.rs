//! The question a run asks before it saves unsaved script text.
//!
//! The Run button, Cmd+R, the menu, the editor's run key and the Run button of an empty report
//! tab come here. The save and the run themselves stay in the script guards
//! (`run_from_window`), which save first and run only when that save succeeds.

use gpui_kit::{Context, Window};
use ui::components::escape_visible_text;

use crate::confirm_dialog::Question;
use crate::shell::MainWindow;

/// Position of "Save and run" in the question's answers.
const SAVE_AND_RUN: usize = 1;

impl MainWindow {
    /// The Run the user asks for. Unsaved text in the mission's script is saved only after the
    /// user agrees, because a run uses the saved file. A save already in flight, or a file
    /// changed on disk, needs no question: the pane queues or refuses the save itself.
    pub(crate) fn request_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.mission_pane.read(cx);
        let settled = pane.is_saving() || pane.is_unsynchronized();
        if settled || !self.mission_blocks_change(cx) {
            self.run_from_window(window, cx);
            return;
        }
        if self.script_prompt_open {
            return;
        }
        let name = escape_visible_text(self.mission_name().unwrap_or("The script")).text;
        let question = Question {
            title: format!("{name} has unsaved changes"),
            body: "A run uses the saved file. Save your changes and run, or go back to the editor."
                .to_owned(),
            choices: &["Cancel", "Save and run"],
        };
        self.script_prompt_open = true;
        self.ask(question, window, cx, |this, choice, window, cx| {
            this.script_prompt_open = false;
            if choice == Some(SAVE_AND_RUN) {
                this.run_from_window(window, cx);
            }
            cx.notify();
        });
    }

    /// The Run button of the header, which has no window handle of its own.
    pub(crate) fn request_run_from_toolbar(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self
            .window_handle
            .filter(|_| self.mission_blocks_change(cx))
        else {
            self.run_from_toolbar(cx);
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                shell.update(cx, |this, cx| this.request_run(window, cx));
            });
        });
    }
}
