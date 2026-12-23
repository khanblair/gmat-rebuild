//! Plain view types for the help panel. The panel knows nothing about `app-core`: the desktop
//! app loads the pages and searches, then maps the results to these types.

/// Views kept for the Back button. The oldest view is dropped past this count.
pub const HELP_HISTORY_LIMIT: usize = 20;

/// One block of a help page, as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpBlockView {
    Heading(String),
    Paragraph(String),
    /// Source text. Each line is shown on its own row in the mono font.
    Code(String),
    ListItem(String),
}

/// One search hit: the page name, its title and a short excerpt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpHitView {
    pub name: String,
    pub title: String,
    pub excerpt: String,
}

/// What the help panel shows right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpView {
    /// Nothing opened yet.
    Empty,
    /// A page or search is being read.
    Loading,
    /// The engine's help folder is not known, so there is nothing to read.
    NotInstalled,
    /// No page has this name.
    UnknownPage(String),
    /// Reading failed for another reason. The text says why.
    Failed(String),
    Page {
        name: String,
        title: String,
        blocks: Vec<HelpBlockView>,
        /// True when the page has more blocks than `blocks` holds.
        cut: bool,
    },
    Results {
        query: String,
        hits: Vec<HelpHitView>,
    },
    /// The sample missions that match `query`. Each hit's `name` is the sample's file name, and
    /// its `excerpt` says whether it is a tutorial.
    Samples {
        query: String,
        hits: Vec<HelpHitView>,
    },
}

/// What the help panel tells its caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpPanelEvent {
    /// The user closed the panel.
    Close,
    /// The user went back to the view before this one.
    Back,
    /// The user asked to search for this text.
    Search(String),
    /// The user chose a page by its name (the file stem).
    OpenPage(String),
    /// The user asked for the list of sample missions.
    OpenSamples,
    /// The user searched the sample list for this text.
    SearchSamples(String),
    /// The user chose a sample by its file name. The desktop app saves a copy of it.
    OpenSample(String),
}

/// Views the Back button returns to, newest last.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HelpHistory {
    views: Vec<HelpView>,
}

impl HelpHistory {
    /// Adds a view, dropping the oldest one past the limit.
    pub fn push(&mut self, view: HelpView) {
        if self.views.len() >= HELP_HISTORY_LIMIT {
            self.views.remove(0);
        }
        self.views.push(view);
    }

    /// Takes the newest view back out.
    pub fn pop(&mut self) -> Option<HelpView> {
        self.views.pop()
    }

    pub fn clear(&mut self) {
        self.views.clear();
    }

    pub fn can_go_back(&self) -> bool {
        !self.views.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_drops_the_oldest_view_past_the_limit() {
        let mut history = HelpHistory::default();
        for index in 0..=HELP_HISTORY_LIMIT {
            history.push(HelpView::UnknownPage(index.to_string()));
        }
        assert_eq!(
            history.pop(),
            Some(HelpView::UnknownPage(HELP_HISTORY_LIMIT.to_string()))
        );
        let mut count = 1;
        while history.pop().is_some() {
            count += 1;
        }
        assert_eq!(count, HELP_HISTORY_LIMIT);
        assert!(!history.can_go_back());
    }
}
