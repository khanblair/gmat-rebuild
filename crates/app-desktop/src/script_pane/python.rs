//! A `.py` file shown in the Script tab in place of the open mission. The owner reads, edits and
//! saves it as text. Its unsaved text has a recovery file keyed by its own path. The mission's
//! completion names are not offered for it, and the mission's run marks never show on it. The open mission and its run do not change.

use std::path::Path;

use gpui_kit::{App, Context};
use ui::components::CompletionSource;

use super::ScriptPane;

/// True for a `.py` path. Only the Script tab shows these, and they are never missions.
pub(crate) fn is_python_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
}

impl ScriptPane {
    /// True when the pane holds a `.py` file rather than the open mission. This includes a
    /// `.py` file that is still loading.
    pub(crate) fn shows_python(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|source| is_python_path(&source.path))
    }

    /// True when the pane holds a `.py` file with unsaved text. A mission write must not replace it.
    pub(crate) fn holds_python_edits(&self, cx: &App) -> bool {
        self.shows_python() && self.blocks_change(cx)
    }

    /// Gives the editor the open mission's completion names. A `.py` file gets none.
    pub(crate) fn apply_completion(&self, cx: &mut Context<Self>) {
        let source = if self.shows_python() {
            CompletionSource::default()
        } else {
            self.completion.clone()
        };
        self.editor
            .update(cx, |editor, _| editor.set_completion_source(source));
    }
}
