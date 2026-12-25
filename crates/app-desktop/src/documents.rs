//! The work area's one row of document tabs. Each open script, resource form, command summary,
//! plot and report is one tab. This is a plain model: it knows no window, no drawing and no
//! files. The window reads it and draws the tabs.
//!
//! A tab is identified by its kind and its key (a path, resource name, command, plot or report
//! name). Two tabs may share a title if their keys differ.
//!
//! Layout: from `WIDE_WIDTH_PX` two groups show. Scripts and resource forms sit on the left;
//! command summaries, plots and reports sit on the right. Below that width there is one group.
//! The model keeps no width, so resizing never changes the tabs or the focused one.

/// Window width, in pixels, from which the tabs split into two groups.
pub const WIDE_WIDTH_PX: f32 = 1600.0;

/// The kinds of document a tab can show. `Command` is the command summary, one tab that shows the
/// selected command's summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    Script,
    Resource,
    Command,
    Plot,
    Report,
    Record,
}

/// The two tab groups in a wide window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Left,
    Right,
}

impl Group {
    fn slot(self) -> usize {
        match self {
            Group::Left => 0,
            Group::Right => 1,
        }
    }
}

impl DocKind {
    /// The group this kind belongs to in a wide window.
    pub fn group(self) -> Group {
        match self {
            DocKind::Script | DocKind::Resource => Group::Left,
            DocKind::Command | DocKind::Plot | DocKind::Report | DocKind::Record => Group::Right,
        }
    }
}

/// One open document. The title is stored as given. A preview tab is replaced by the next
/// preview; it becomes an ordinary tab when kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocTab {
    pub kind: DocKind,
    pub key: String,
    pub title: String,
    pub unsaved: bool,
    pub preview: bool,
}

/// The result of asking to close a tab. The window closes script tabs through their pane's own
/// unsaved-text prompt, so this model rule is kept for the tests and the rules it states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum CloseOutcome {
    /// The tab closed.
    Closed,
    /// The tab has unsaved text, so nothing closed. Ask the owner, then call `close_anyway`.
    NeedsConfirmation,
    /// No tab has this kind and key.
    NotOpen,
}

/// The open tabs, in order, and which one has focus. `group_focus` remembers the tab each
/// wide-window group last showed, by kind and key. A remembered tab that has closed is ignored.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Documents {
    tabs: Vec<DocTab>,
    focused: Option<usize>,
    group_focus: [Option<(DocKind, String)>; 2],
    /// The plots whose tabs have been offered.
    plots_offered: Vec<String>,
    /// The tab that comes back when it is asked for after a close: the mission's script.
    home: Option<(DocKind, String, String)>,
    /// The home tab closes once the save in flight succeeds.
    pub closing_home: bool,
}

impl Documents {
    /// No tabs open.
    pub fn new() -> Self {
        Self::default()
    }

    /// All open tabs, in order.
    pub fn tabs(&self) -> &[DocTab] {
        &self.tabs
    }

    /// The focused tab, if any.
    pub fn focused(&self) -> Option<&DocTab> {
        self.focused.and_then(|index| self.tabs.get(index))
    }

    /// The position of the tab with this kind and key, if it is open.
    pub fn position(&self, kind: DocKind, key: &str) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.kind == kind && tab.key == key)
    }

    /// Opens the home tab: the one `focus` brings back after a close.
    pub fn set_home(&mut self, kind: DocKind, key: &str, title: &str) {
        self.home = Some((kind, key.to_owned(), title.to_owned()));
        self.open(kind, key, title);
    }

    /// Puts a closed home tab back in front of the others. It takes the focus only when no tab
    /// has it.
    pub fn restore_home(&mut self) {
        let Some((kind, key, title)) = self.home.clone() else {
            return;
        };
        if self.position(kind, &key).is_some() {
            return;
        }
        self.tabs.insert(0, new_tab(kind, &key, &title, false));
        match self.focused {
            Some(index) => self.focused = Some(index + 1),
            None => self.set_focus(0),
        }
    }

    /// Opens a tab at the end and focuses it. If the tab is already open, it only gets focus and
    /// keeps its place and title.
    pub fn open(&mut self, kind: DocKind, key: &str, title: &str) {
        self.open_with(kind, key, title, false);
    }

    /// Shows a preview tab. A preview is replaced by the next preview, so arrow keys in the tree
    /// do not leave a trail of tabs. A tab that is already open only gets focus. A preview with
    /// unsaved text is not replaced: the new preview opens as a tab of its own.
    pub fn open_preview(&mut self, kind: DocKind, key: &str, title: &str) {
        if self.position(kind, key).is_some() {
            self.open_with(kind, key, title, false);
            return;
        }
        let replaceable = self.tabs.iter().position(|tab| tab.preview && !tab.unsaved);
        match replaceable {
            Some(index) => {
                self.tabs[index] = new_tab(kind, key, title, true);
                self.set_focus(index);
            }
            None => self.open_with(kind, key, title, true),
        }
    }

    /// Makes a preview an ordinary tab, so the next preview leaves it alone. Returns false if the
    /// tab is not open.
    pub fn keep(&mut self, kind: DocKind, key: &str) -> bool {
        match self.position(kind, key) {
            Some(index) => {
                self.tabs[index].preview = false;
                true
            }
            None => false,
        }
    }

    /// Focuses an open tab. A closed home tab opens again. Returns false if the tab is not open.
    pub fn focus(&mut self, kind: DocKind, key: &str) -> bool {
        if self
            .home
            .as_ref()
            .is_some_and(|(home, name, _)| *home == kind && name == key)
        {
            self.restore_home();
        }
        match self.position(kind, key) {
            Some(index) => {
                self.set_focus(index);
                true
            }
            None => false,
        }
    }

    /// The tab after the focused one, or before it, wrapping at the ends. `None` when no tab is
    /// open.
    pub fn neighbour(&self, forward: bool) -> Option<(DocKind, String)> {
        let count = self.tabs.len();
        if count == 0 {
            return None;
        }
        let current = self.focused.unwrap_or(0);
        let next = if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        };
        self.tabs.get(next).map(|tab| (tab.kind, tab.key.clone()))
    }

    /// Adds the tab of a plot the first time the plot is there, without taking the focus. A tab
    /// the owner closed stays closed until the plots are cleared. Returns true if a tab was
    /// added.
    pub fn offer_plot(&mut self, key: &str, available: bool) -> bool {
        let offered = self.plots_offered.iter().position(|name| name == key);
        match (available, offered) {
            (false, Some(index)) => {
                self.plots_offered.remove(index);
                return false;
            }
            (true, None) => self.plots_offered.push(key.to_owned()),
            _ => return false,
        }
        if self.position(DocKind::Plot, key).is_some() {
            return false;
        }
        self.tabs.push(new_tab(DocKind::Plot, key, key, false));
        if self.focused.is_none() {
            self.set_focus(self.tabs.len() - 1);
        }
        true
    }

    /// Forgets which plots had their tab offered, when the plots are cleared.
    pub fn forget_offered_plots(&mut self) {
        self.plots_offered.clear();
    }

    /// Drops every tab of these kinds, whatever its state. Used when another mission opens.
    pub fn drop_kinds(&mut self, kinds: &[DocKind]) {
        let mut index = self.tabs.len();
        while index > 0 {
            index -= 1;
            if kinds.contains(&self.tabs[index].kind) {
                self.remove_at(index);
            }
        }
    }

    /// Closes a tab, unless it has unsaved text. Closing the focused tab focuses its right
    /// neighbour, else its left one, else nothing. Closing another tab keeps the focus where it is.
    #[allow(dead_code)]
    pub fn close(&mut self, kind: DocKind, key: &str) -> CloseOutcome {
        let Some(index) = self.position(kind, key) else {
            return CloseOutcome::NotOpen;
        };
        if self.tabs[index].unsaved {
            return CloseOutcome::NeedsConfirmation;
        }
        self.remove_at(index);
        CloseOutcome::Closed
    }

    /// Closes a tab even if it has unsaved text. The owner must confirm first. Returns false if
    /// the tab is not open.
    pub fn close_anyway(&mut self, kind: DocKind, key: &str) -> bool {
        match self.position(kind, key) {
            Some(index) => {
                self.remove_at(index);
                true
            }
            None => false,
        }
    }

    /// Marks a tab as holding unsaved text, or as saved. Returns false if it is not open.
    #[allow(dead_code)]
    pub fn set_unsaved(&mut self, kind: DocKind, key: &str, unsaved: bool) -> bool {
        match self.position(kind, key) {
            Some(index) => {
                self.tabs[index].unsaved = unsaved;
                true
            }
            None => false,
        }
    }

    /// Changes a tab's title and keeps its place, key and focus. Returns false if the tab is not
    /// open.
    pub fn set_title(&mut self, kind: DocKind, key: &str, title: &str) -> bool {
        match self.position(kind, key) {
            Some(index) => {
                self.tabs[index].title = title.to_string();
                true
            }
            None => false,
        }
    }

    /// Renames a tab's key and title, for a resource that was renamed. Returns false if the tab
    /// is not open, or if another tab of the same kind already has `new_key`.
    pub fn rename(&mut self, kind: DocKind, old_key: &str, new_key: &str, new_title: &str) -> bool {
        let Some(index) = self.position(kind, old_key) else {
            return false;
        };
        if old_key != new_key && self.position(kind, new_key).is_some() {
            return false;
        }
        let tab = &mut self.tabs[index];
        tab.key = new_key.to_string();
        tab.title = new_title.to_string();
        for slot in self.group_focus.iter_mut() {
            if let Some((remembered, key)) = slot
                && *remembered == kind
                && key.as_str() == old_key
            {
                *key = new_key.to_string();
            }
        }
        true
    }

    /// Drops a tab whatever its state, for a resource that was deleted. Returns false if the tab
    /// is not open.
    pub fn remove(&mut self, kind: DocKind, key: &str) -> bool {
        self.close_anyway(kind, key)
    }

    /// Whether a window of this width shows two groups.
    pub fn is_wide(width_px: f32) -> bool {
        width_px >= WIDE_WIDTH_PX
    }

    /// The index of the tab a group shows at this width. A wide window shows the focused tab in
    /// its own group, else the group's last shown tab that is still open, else its first tab.
    /// A narrow window has one group, which shows the focused tab; the right group shows nothing.
    pub fn group_selected(&self, group: Group, width_px: f32) -> Option<usize> {
        if !Self::is_wide(width_px) {
            return match group {
                Group::Left => self.focused,
                Group::Right => None,
            };
        }
        if let Some(index) = self.focused
            && self.tabs[index].kind.group() == group
        {
            return Some(index);
        }
        if let Some((kind, key)) = &self.group_focus[group.slot()]
            && let Some(index) = self.position(*kind, key)
        {
            return Some(index);
        }
        self.tabs.iter().position(|tab| tab.kind.group() == group)
    }

    /// The indices of the tabs shown in `group` at this width. Below `WIDE_WIDTH_PX` there is
    /// one group, so every tab is in `Group::Left` and `Group::Right` is empty.
    pub fn tabs_in_group(&self, group: Group, width_px: f32) -> Vec<usize> {
        let wide = Self::is_wide(width_px);
        self.tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| {
                if wide {
                    tab.kind.group() == group
                } else {
                    group == Group::Left
                }
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Opens a tab at the end, or focuses it if it is open. A new preview takes `preview`.
    fn open_with(&mut self, kind: DocKind, key: &str, title: &str, preview: bool) {
        match self.position(kind, key) {
            Some(index) => self.set_focus(index),
            None => {
                self.tabs.push(new_tab(kind, key, title, preview));
                self.set_focus(self.tabs.len() - 1);
            }
        }
    }

    /// Focuses the tab at `index` and remembers it for its group.
    fn set_focus(&mut self, index: usize) {
        self.focused = Some(index);
        let tab = &self.tabs[index];
        self.group_focus[tab.kind.group().slot()] = Some((tab.kind, tab.key.clone()));
    }

    /// Removes the tab at `index` and moves focus as the rules above say.
    fn remove_at(&mut self, index: usize) {
        self.tabs.remove(index);
        self.focused = match self.focused {
            Some(focus) if focus == index => {
                if index < self.tabs.len() {
                    Some(index)
                } else if index > 0 {
                    Some(index - 1)
                } else {
                    None
                }
            }
            Some(focus) if focus > index => Some(focus - 1),
            other => other,
        };
    }
}

fn new_tab(kind: DocKind, key: &str, title: &str, preview: bool) -> DocTab {
    DocTab {
        kind,
        key: key.to_string(),
        title: title.to_string(),
        unsaved: false,
        preview,
    }
}

#[cfg(test)]
#[path = "documents_tests.rs"]
mod tests;
