//! Help panel: a search box, the result list and the text of one GMAT help page. The desktop
//! app loads pages and searches off the interface thread and hands the answers in here.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, px,
};

use super::help_model::{HelpBlockView, HelpHistory, HelpHitView, HelpPanelEvent, HelpView};
use super::safe_text::escape_str;
use crate::tokens::{
    CONTROL_HEIGHT, SPACE_2, SPACE_3, SPACE_4, TYPE_BODY_SIZE, TYPE_CODE_SIZE, TYPE_DENSE_SIZE,
    TYPE_TITLE_SIZE,
};

/// Help panel: search, Back and Close, and the page or results below them.
pub struct HelpPanel {
    view: HelpView,
    history: HelpHistory,
    query: String,
    search: Entity<InputState>,
    _search_sub: Subscription,
}

impl EventEmitter<HelpPanelEvent> for HelpPanel {}

impl HelpPanel {
    /// Creates the panel with nothing opened.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search help"));
        let search_sub = cx.subscribe(&search, Self::on_search_change);
        Self {
            view: HelpView::Empty,
            history: HelpHistory::default(),
            query: String::new(),
            search,
            _search_sub: search_sub,
        }
    }

    /// The view on screen.
    pub const fn view(&self) -> &HelpView {
        &self.view
    }

    /// True when the Back button has a view to return to.
    pub fn can_go_back(&self) -> bool {
        self.history.can_go_back()
    }

    /// Shows a new view and keeps the current one for Back. A loading view is not kept.
    pub fn navigate(&mut self, view: HelpView, cx: &mut Context<Self>) {
        let previous = std::mem::replace(&mut self.view, view);
        if previous != HelpView::Loading {
            self.history.push(previous);
        }
        cx.notify();
    }

    /// Shows a view and forgets the history, as when the panel is opened afresh.
    pub fn reset(&mut self, view: HelpView, cx: &mut Context<Self>) {
        self.history.clear();
        self.view = view;
        cx.notify();
    }

    /// Shows a view without changing the history, for an answer to a request in flight.
    pub fn replace(&mut self, view: HelpView, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    /// Returns to the view before the current one, if there is one.
    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = self.history.pop() {
            self.view = view;
            cx.notify();
        }
    }

    /// Focus handle of the search box, for focusing the panel when it opens.
    pub fn search_focus(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }

    /// Keeps the search text. Enter starts a search with it.
    fn on_search_change(
        &mut self,
        search: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.query = search.read(cx).value().to_string();
            }
            InputEvent::PressEnter { .. } => {
                self.query = search.read(cx).value().to_string();
                cx.emit(self.search_event());
            }
            _ => {}
        }
    }

    /// The event for a search with the current text. While the sample list shows, the search
    /// looks through the samples; otherwise it looks through the help pages.
    fn search_event(&self) -> HelpPanelEvent {
        match self.view {
            HelpView::Samples { .. } => HelpPanelEvent::SearchSamples(self.query.clone()),
            _ => HelpPanelEvent::Search(self.query.clone()),
        }
    }

    fn render_header(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let title = match &self.view {
            HelpView::Page { title, .. } => title.clone(),
            HelpView::Samples { .. } => "Sample missions".to_owned(),
            _ => "Help".to_owned(),
        };
        let can_back = self.history.can_go_back();
        let back = Button::new("help-back")
            .small()
            .ghost()
            .label("Back")
            .accessibility_label("Back to the previous help view")
            .tab_stop(true)
            .disabled(!can_back)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HelpPanelEvent::Back)));
        let close = Button::new("help-close")
            .small()
            .ghost()
            .label("Close")
            .accessibility_label("Close help")
            .tab_stop(true)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HelpPanelEvent::Close)));
        h_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(SPACE_2))
            .px(px(SPACE_4))
            .py(px(SPACE_2))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TYPE_TITLE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(escape_str(&title)),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(SPACE_2))
                    .child(back)
                    .child(close),
            )
            .into_any_element()
    }

    fn render_search_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let search = Input::new(&self.search)
            .aria_label("Search help")
            .flex_1()
            .min_w_0()
            .h(px(CONTROL_HEIGHT))
            .text_size(px(TYPE_DENSE_SIZE));
        let samples = Button::new("help-samples")
            .small()
            .ghost()
            .label("Samples")
            .accessibility_label("Open the sample missions")
            .tab_stop(true)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HelpPanelEvent::OpenSamples)));
        let go = Button::new("help-search")
            .small()
            .outline()
            .label("Search")
            .accessibility_label("Search help")
            .tab_stop(true)
            .on_click(cx.listener(|this, _, _, cx| cx.emit(this.search_event())));
        h_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .items_center()
            .gap(px(SPACE_2))
            .p(px(SPACE_2))
            .child(search)
            .child(samples)
            .child(go)
            .into_any_element()
    }
}

/// A line of muted text in the body: a hint, a state or an error.
fn message(text: &str, theme: &Theme) -> AnyElement {
    div()
        .w_full()
        .whitespace_normal()
        .text_size(px(TYPE_BODY_SIZE))
        .text_color(theme.muted_foreground)
        .child(escape_str(text))
        .into_any_element()
}

fn render_results(
    query: &str,
    hits: &[HelpHitView],
    theme: &Theme,
    cx: &mut Context<HelpPanel>,
) -> AnyElement {
    if query.trim().is_empty() {
        return message("Type a word and press Search to find help pages.", theme);
    }
    if hits.is_empty() {
        return message(&format!("No help page matches \"{query}\"."), theme);
    }
    render_hit_rows(hits, theme, cx, HelpPanelEvent::OpenPage)
}

fn render_samples(
    query: &str,
    hits: &[HelpHitView],
    theme: &Theme,
    cx: &mut Context<HelpPanel>,
) -> AnyElement {
    if hits.is_empty() && query.trim().is_empty() {
        return message("There are no sample missions in the engine folder.", theme);
    }
    if hits.is_empty() {
        return message(&format!("No sample mission matches \"{query}\"."), theme);
    }
    render_hit_rows(hits, theme, cx, HelpPanelEvent::OpenSample)
}

/// One button per hit, with its excerpt below. A click emits `open` with the hit's name.
fn render_hit_rows(
    hits: &[HelpHitView],
    theme: &Theme,
    cx: &mut Context<HelpPanel>,
    open: fn(String) -> HelpPanelEvent,
) -> AnyElement {
    let rows = hits.iter().enumerate().map(|(index, hit)| {
        let name = hit.name.clone();
        let button = Button::new(format!("help-hit-{index}"))
            .small()
            .ghost()
            .label(escape_str(&hit.title))
            .accessibility_label(format!("Open {}", hit.title))
            .tab_stop(true)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(open(name.clone()))));
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .child(button)
            .child(
                div()
                    .w_full()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(escape_str(&hit.excerpt)),
            )
    });
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_3))
        .children(rows)
        .into_any_element()
}

fn render_block(block: &HelpBlockView, theme: &Theme) -> AnyElement {
    match block {
        HelpBlockView::Heading(text) => div()
            .w_full()
            .pt(px(SPACE_3))
            .whitespace_normal()
            .text_size(px(TYPE_TITLE_SIZE))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(escape_str(text))
            .into_any_element(),
        HelpBlockView::Paragraph(text) => div()
            .w_full()
            .whitespace_normal()
            .text_size(px(TYPE_BODY_SIZE))
            .text_color(theme.foreground)
            .child(escape_str(text))
            .into_any_element(),
        HelpBlockView::Code(text) => {
            let lines = text.split('\n').map(|line| {
                let shown = if line.is_empty() {
                    " ".to_owned()
                } else {
                    escape_str(line)
                };
                div()
                    .w_full()
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(TYPE_CODE_SIZE))
                    .text_color(theme.foreground)
                    .child(shown)
            });
            v_flex()
                .w_full()
                .min_w_0()
                .p(px(SPACE_3))
                .bg(theme.muted)
                .border_1()
                .border_color(theme.border)
                .children(lines)
                .into_any_element()
        }
        HelpBlockView::ListItem(text) => h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_BODY_SIZE))
            .text_color(theme.foreground)
            .child(div().flex_shrink_0().child("-"))
            .child(div().min_w_0().whitespace_normal().child(escape_str(text)))
            .into_any_element(),
    }
}

fn render_body(view: &HelpView, theme: &Theme, cx: &mut Context<HelpPanel>) -> AnyElement {
    match view {
        HelpView::Empty => message("Search the help, or open a help page from a panel.", theme),
        HelpView::Loading => message("Loading help", theme),
        HelpView::NotInstalled => message(
            "Help is not installed. The GMAT help pages come with the engine.",
            theme,
        ),
        HelpView::UnknownPage(name) => {
            message(&format!("There is no help page named \"{name}\"."), theme)
        }
        HelpView::Failed(text) => message(&format!("Help could not be read: {text}"), theme),
        HelpView::Results { query, hits } => render_results(query, hits, theme, cx),
        HelpView::Samples { query, hits } => render_samples(query, hits, theme, cx),
        HelpView::Page { blocks, cut, .. } => v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .children(blocks.iter().map(|block| render_block(block, theme)))
            .children(
                cut.then(|| message("This page is cut: only its first part is shown.", theme)),
            )
            .into_any_element(),
    }
}

impl Render for HelpPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let header = self.render_header(&theme, cx);
        let search_row = self.render_search_row(cx);
        let body = render_body(&self.view, &theme, cx);

        v_flex()
            .id("help-panel")
            .test_support()
            .aria_label("Help")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.background)
            .child(header)
            .child(search_row)
            .child(
                div()
                    .id("help-body")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p(px(SPACE_4))
                    .child(body),
            )
    }
}
