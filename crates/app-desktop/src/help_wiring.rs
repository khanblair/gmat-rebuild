//! Help panel wiring: opens the help overlay, reads pages and searches off the interface thread,
//! and drops an answer that arrives after the user has moved on.

#[cfg(test)]
use std::path::PathBuf;

use app_core::{HelpBlock, HelpError, HelpLibrary, HelpPage, help_page_for};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task, Window};
use ui::components::{HelpBlockView, HelpHitView, HelpPanel, HelpPanelEvent, HelpView};

use crate::shell::MainWindow;

/// Most hits one search returns.
const HELP_SEARCH_LIMIT: usize = 20;
/// Most blocks the panel renders for one page. A longer page is cut.
const MAX_PANEL_BLOCKS: usize = 2000;

/// Help overlay state kept by the main window.
pub(crate) struct HelpWiring {
    pub(crate) panel: Entity<HelpPanel>,
    pub(crate) open: bool,
    /// Counts each request and each close. An answer with an older number is dropped.
    generation: u64,
    task: Option<Task<()>>,
    _subs: Vec<Subscription>,
    /// Help folder for window tests, used in place of the engine's.
    #[cfg(test)]
    pub(crate) test_dir: Option<PathBuf>,
}

impl HelpWiring {
    /// Creates the panel, closed, and routes its events to the window.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let panel = cx.new(|cx| HelpPanel::new(window, cx));
        let sub = cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &HelpPanelEvent, window, cx| {
                this.on_help_event(event.clone(), window, cx);
            },
        );
        Self {
            panel,
            open: false,
            generation: 0,
            task: None,
            _subs: vec![sub],
            #[cfg(test)]
            test_dir: None,
        }
    }
}

impl MainWindow {
    /// Opens the help overlay on the index page.
    pub fn open_help_index(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_help_page("index", window, cx);
    }

    /// Opens the help page of a resource type or a command name.
    pub(crate) fn open_help_for(
        &mut self,
        type_or_command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = help_page_for(type_or_command);
        self.open_help_page(page, window, cx);
    }

    /// Opens the overlay on one page and drops whatever it showed before.
    pub(crate) fn open_help_page(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.help.open = true;
        let name = name.to_owned();
        self.help_request(true, move |library| page_view(&library, &name), window, cx);
        let focus = self.help.panel.read(cx).search_focus(cx);
        focus.focus(window, cx);
        cx.notify();
    }

    /// Closes the overlay. Any read still running is dropped.
    pub(crate) fn close_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.help.open {
            return;
        }
        self.help.open = false;
        self.help.generation = self.help.generation.wrapping_add(1);
        self.help.task = None;
        self.help
            .panel
            .update(cx, |panel, cx| panel.reset(HelpView::Empty, cx));
        let focus = self.work_focus().clone();
        focus.focus(window, cx);
        cx.notify();
    }

    fn on_help_event(
        &mut self,
        event: HelpPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            HelpPanelEvent::Close => self.close_help(window, cx),
            HelpPanelEvent::Back => self.help_back(cx),
            HelpPanelEvent::Search(query) => {
                let work = move |library: HelpLibrary| search_view(&library, &query);
                self.help_request(false, work, window, cx);
            }
            HelpPanelEvent::OpenPage(name) => {
                self.help_request(false, move |library| page_view(&library, &name), window, cx);
            }
        }
    }

    /// Goes back one view. A read still running is dropped, so it cannot overwrite the result.
    fn help_back(&mut self, cx: &mut Context<Self>) {
        self.help.generation = self.help.generation.wrapping_add(1);
        self.help.task = None;
        self.help.panel.update(cx, |panel, cx| panel.go_back(cx));
        cx.notify();
    }

    /// Shows the loading state, then runs `work` on the background executor with the help
    /// library. `reset` clears the history; otherwise the current view is kept for Back.
    fn help_request<F>(&mut self, reset: bool, work: F, window: &mut Window, cx: &mut Context<Self>)
    where
        F: FnOnce(HelpLibrary) -> HelpView + Send + 'static,
    {
        self.help.generation = self.help.generation.wrapping_add(1);
        self.help.panel.update(cx, |panel, cx| {
            if reset {
                panel.reset(HelpView::Loading, cx);
            } else {
                panel.navigate(HelpView::Loading, cx);
            }
        });
        let generation = self.help.generation;
        let Some(library) = self.help_library() else {
            self.help_apply(generation, HelpView::NotInstalled, cx);
            return;
        };
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let view = bg.spawn(async move { work(library) }).await;
            let _ = this.update_in(cx, |this, _window, cx| {
                this.help_apply(generation, view, cx);
            });
        });
        self.help.task = Some(task);
    }

    /// Shows an answer, unless the user has moved on since the request.
    fn help_apply(&mut self, generation: u64, view: HelpView, cx: &mut Context<Self>) {
        if generation != self.help.generation || !self.help.open {
            return;
        }
        self.help
            .panel
            .update(cx, |panel, cx| panel.replace(view, cx));
    }

    /// The help library for the current session. None when the engine is not set up.
    fn help_library(&self) -> Option<HelpLibrary> {
        self.test_help_library().or_else(|| {
            self.runner
                .as_ref()
                .and_then(|runner| runner.active_session())
                .and_then(|session| session.help_library())
        })
    }

    #[cfg(test)]
    fn test_help_library(&self) -> Option<HelpLibrary> {
        self.help.test_dir.clone().map(HelpLibrary::open)
    }

    #[cfg(not(test))]
    fn test_help_library(&self) -> Option<HelpLibrary> {
        None
    }
}

fn page_view(library: &HelpLibrary, name: &str) -> HelpView {
    match library.page(name) {
        Ok(page) => panel_page_view(page),
        Err(err) => error_view(err, name),
    }
}

/// The panel view of a page. The panel renders at most `MAX_PANEL_BLOCKS` blocks
/// and says so when it has cut the page.
pub(crate) fn panel_page_view(page: HelpPage) -> HelpView {
    let cut = page.blocks.len() > MAX_PANEL_BLOCKS;
    HelpView::Page {
        name: page.name,
        title: page.title,
        blocks: page
            .blocks
            .into_iter()
            .take(MAX_PANEL_BLOCKS)
            .map(block_view)
            .collect(),
        cut,
    }
}

fn search_view(library: &HelpLibrary, query: &str) -> HelpView {
    match library.search(query, HELP_SEARCH_LIMIT) {
        Ok(hits) => HelpView::Results {
            query: query.to_owned(),
            hits: hits
                .into_iter()
                .map(|hit| HelpHitView {
                    name: hit.name,
                    title: hit.title,
                    excerpt: hit.excerpt,
                })
                .collect(),
        },
        Err(err) => error_view(err, query),
    }
}

fn block_view(block: HelpBlock) -> HelpBlockView {
    match block {
        HelpBlock::Heading(text) => HelpBlockView::Heading(text),
        HelpBlock::Paragraph(text) => HelpBlockView::Paragraph(text),
        HelpBlock::Code(text) => HelpBlockView::Code(text),
        HelpBlock::ListItem(text) => HelpBlockView::ListItem(text),
    }
}

fn error_view(err: HelpError, name: &str) -> HelpView {
    match err {
        HelpError::NotInstalled => HelpView::NotInstalled,
        HelpError::UnknownPage(_) => HelpView::UnknownPage(name.to_owned()),
        other => HelpView::Failed(other.to_string()),
    }
}
