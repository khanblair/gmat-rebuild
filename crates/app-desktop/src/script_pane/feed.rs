//! What the pane gives the editor from outside: the load-error marks of the last run, and the
//! names completion may offer. The marks show only while the editor holds the text that ran.

use app_core::runs::RunRecord;
use gpui_kit::{App, Context};
use ui::components::{CompletionSource, ScriptDiagnostic};

use super::{PaneState, ScriptPane};
use crate::script_diagnostics::load_error_marks;

/// The load-error marks of the last run that ended with load errors on this mission.
#[derive(Debug, Default)]
pub(crate) struct LoadMarks {
    /// The mission the run was for, relative to the workspace.
    path: String,
    /// The file digest of the script that ran.
    digest: String,
    /// The marks for the text that ran. Cleared when the text changes.
    items: Vec<ScriptDiagnostic>,
    /// The marks the editor shows now.
    shown: Vec<ScriptDiagnostic>,
}

impl ScriptPane {
    /// Takes an ended run. Its load errors are marked when the editor holds the text that ran.
    /// A run of this mission with no load errors clears the marks. Runs of other missions are
    /// ignored.
    pub(crate) fn apply_run_result(&mut self, record: &RunRecord, cx: &mut Context<Self>) {
        let Some(path) = self.source.as_ref().map(|source| source.path.clone()) else {
            return;
        };
        if record.mission != path {
            return;
        }
        self.marks =
            if record.load_errors.is_empty() || !self.shows_digest(&record.script_sha256, cx) {
                LoadMarks::default()
            } else {
                let text = self.editor.read(cx).text(cx).to_string();
                LoadMarks {
                    path,
                    digest: record.script_sha256.clone(),
                    items: load_error_marks(&record.load_errors, &text),
                    shown: Vec::new(),
                }
            };
        self.refresh_marks(cx);
    }

    /// Keeps the open mission's completion names and hands them to the editor. A `.py` file
    /// shown in the editor gets none (see `apply_completion`).
    pub(crate) fn set_completion_source(
        &mut self,
        source: CompletionSource,
        cx: &mut Context<Self>,
    ) {
        self.completion = source;
        self.apply_completion(cx);
    }

    /// Shows the marks while the editor holds the text that ran. Any other text, or another
    /// mission, drops them for good: they do not come back when the old text returns.
    pub(crate) fn refresh_marks(&mut self, cx: &mut Context<Self>) {
        let matches = self.marks_match(cx);
        if !matches {
            self.marks.items.clear();
        }
        if self.marks.items == self.marks.shown {
            return;
        }
        self.marks.shown = self.marks.items.clone();
        let shown = self.marks.shown.clone();
        self.editor
            .update(cx, |editor, cx| editor.set_diagnostics(shown, cx));
    }

    /// True when the marks belong to the open mission and its text is the text that ran.
    fn marks_match(&self, cx: &Context<Self>) -> bool {
        let Some(source) = self.source.as_ref() else {
            return false;
        };
        source.path == self.marks.path && self.shows_digest(&self.marks.digest, cx)
    }

    /// True when the editor shows the file with this digest, with no unsaved text.
    fn shows_digest(&self, digest: &str, cx: &Context<Self>) -> bool {
        self.state == PaneState::Ready
            && self.digest.as_deref() == Some(digest)
            && !self.is_dirty(cx)
    }

    /// True when the editor shows the file with this digest and has no unsaved text. The command
    /// summary uses it to tell whether the script still matches the run.
    pub(crate) fn shows_saved_digest(&self, digest: &str, cx: &App) -> bool {
        self.state == PaneState::Ready
            && self.digest.as_deref() == Some(digest)
            && !self.is_dirty(cx)
    }

    /// The file digest of the script the pane shows.
    #[cfg(test)]
    pub(crate) fn digest(&self) -> Option<&str> {
        self.digest.as_deref()
    }
}
