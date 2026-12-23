//! Small state checks shared by script loading, prompts, and runs.

use std::path::{Path, PathBuf};

use gpui_kit::App;

use super::{PaneState, ScriptPane};

impl ScriptPane {
    /// The file the pane holds, or `None` when no file is open in it.
    pub(crate) fn open_file(&self) -> Option<PathBuf> {
        self.source.as_ref().map(|source| source.file.clone())
    }

    /// The path the pane holds inside the workspace, shown on its tab.
    pub(crate) fn open_path(&self) -> Option<&str> {
        self.source.as_ref().map(|source| source.path.as_str())
    }

    /// True when the editor text differs from the file text the pane holds.
    pub(crate) fn is_dirty(&self, cx: &App) -> bool {
        self.editor.read(cx).text(cx).as_ref() != self.disk_text
    }

    /// True while a save runs on a background thread.
    pub(crate) fn is_saving(&self) -> bool {
        self.saving
    }

    /// A run may start only after the displayed text belongs to this mission. A ready `.py` file
    /// shown in its place also lets the mission run: the run reads the mission from disk, and
    /// the mission has no unsaved text, because opening the `.py` file asked about it first.
    pub(crate) fn shows_mission(&self, path: &str, file: &Path) -> bool {
        self.pending_open.is_none()
            && self.state == PaneState::Ready
            && (self.shows_python()
                || self
                    .source
                    .as_ref()
                    .is_some_and(|source| source.path == path && source.file == file))
    }

    /// True when the file changed on disk while the editor had unsaved text.
    pub(crate) fn is_unsynchronized(&self) -> bool {
        self.state == PaneState::Unsynchronized
    }

    /// True when the mission must not change: unsaved text, or a save in flight.
    pub(crate) fn blocks_change(&self, cx: &App) -> bool {
        self.saving || self.is_dirty(cx)
    }
}
