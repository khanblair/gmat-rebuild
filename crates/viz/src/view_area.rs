//! `ViewArea`: shows the plot views a caller gives it, in the places `ViewLayout` decides.
//!
//! Each view has a title bar with Maximise (or Restore) and Close. Close is an event:
//! the area removes a view only when the caller calls `remove_view`. The caller owns
//! the views; this component owns only the layout and the keyboard focus.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Theme, h_flex, v_flex},
    div, px, relative,
};
use ui::{
    components::panel_placeholder,
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_LABEL_SIZE},
};

use crate::view_layout::{LayoutMode, Place, ViewLayout};

/// A view the caller gives the area: a title and a function that builds the view's element.
#[derive(Clone)]
pub struct AreaPanel {
    title: SharedString,
    body: Rc<dyn Fn() -> AnyElement>,
}

impl AreaPanel {
    /// A panel with this title. `body` builds the view's element each time the area draws.
    pub fn new(title: impl Into<SharedString>, body: impl Fn() -> AnyElement + 'static) -> Self {
        Self {
            title: title.into(),
            body: Rc::new(body),
        }
    }

    /// The title shown in the title bar.
    pub fn title(&self) -> &SharedString {
        &self.title
    }
}

/// A button in a view's title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelControl {
    /// Maximise the view, or restore the tiled layout when the view is already maximised.
    Maximise,
    /// Ask to close the view. Only the caller removes it.
    Close,
}

/// Events from the area. The caller decides what they change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewAreaEvent {
    /// The user asked to close the view at this index. The view stays until the caller removes it.
    Close(usize),
}

/// The keyboard focus of one view's title bar buttons.
struct PanelFocus {
    maximise: FocusHandle,
    close: FocusHandle,
}

/// The plot views of one area, laid out as tiles or one maximised view.
pub struct ViewArea {
    panels: Vec<AreaPanel>,
    focus: Vec<PanelFocus>,
    layout: ViewLayout,
}

impl EventEmitter<ViewAreaEvent> for ViewArea {}

impl ViewArea {
    /// An area with no views.
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            panels: Vec::new(),
            focus: Vec::new(),
            layout: ViewLayout::new(),
        }
    }

    /// The layout: the open views, the active one and the mode.
    pub fn layout(&self) -> &ViewLayout {
        &self.layout
    }

    /// The title of the view at `index`.
    pub fn title(&self, index: usize) -> Option<&SharedString> {
        self.panels.get(index).map(AreaPanel::title)
    }

    /// Adds a view at the end and makes it the active one. Returns its index.
    pub fn add_view(&mut self, panel: AreaPanel, cx: &mut Context<Self>) -> usize {
        let index = self.layout.open();
        self.panels.push(panel);
        self.focus.push(PanelFocus {
            maximise: cx.focus_handle().tab_stop(true),
            close: cx.focus_handle().tab_stop(true),
        });
        cx.notify();
        index
    }

    /// Removes the view at `index` and closes its place. The other views move up.
    /// Returns `false` when there is no view at `index`.
    pub fn remove_view(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        if !self.layout.close(index) {
            return false;
        }
        self.panels.remove(index);
        self.focus.remove(index);
        cx.notify();
        true
    }

    /// Makes the view at `index` the active one. Returns `false` when there is no such view.
    pub fn activate(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let found = self.layout.activate(index);
        if found {
            cx.notify();
        }
        found
    }

    /// Shows the view at `index` alone, filling the area. Returns `false` when there is no such view.
    pub fn maximise(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        if !self.layout.activate(index) {
            return false;
        }
        self.layout.set_mode(LayoutMode::Single);
        cx.notify();
        true
    }

    /// Returns to the tiled layout, showing every open view.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        self.layout.set_mode(LayoutMode::Tiled);
        cx.notify();
    }

    /// Moves keyboard focus to a title bar button of the view at `index`.
    /// Returns `false` when there is no such view.
    pub fn focus_control(
        &self,
        index: usize,
        control: PanelControl,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(focus) = self.focus.get(index) else {
            return false;
        };
        match control {
            PanelControl::Maximise => focus.maximise.focus(window, cx),
            PanelControl::Close => focus.close.focus(window, cx),
        }
        true
    }

    /// Runs a title bar button: maximise or restore, or ask to close.
    fn run_control(&mut self, index: usize, control: PanelControl, cx: &mut Context<Self>) {
        match control {
            PanelControl::Maximise if self.layout.mode() == LayoutMode::Single => {
                self.restore(cx);
            }
            PanelControl::Maximise => {
                self.maximise(index, cx);
            }
            PanelControl::Close => cx.emit(ViewAreaEvent::Close(index)),
        }
    }

    fn control_button(
        &self,
        index: usize,
        control: PanelControl,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (name, label) = match control {
            PanelControl::Maximise if self.layout.mode() == LayoutMode::Single => {
                ("view-area-restore", "Restore")
            }
            PanelControl::Maximise => ("view-area-maximise", "Maximise"),
            PanelControl::Close => ("view-area-close", "Close"),
        };
        let focus = match control {
            PanelControl::Maximise => &self.focus[index].maximise,
            PanelControl::Close => &self.focus[index].close,
        };
        div()
            .id(ElementId::Name(format!("{name}-{index}").into()))
            .track_focus(focus)
            .tab_stop(true)
            .test_support()
            .aria_label(label)
            .h(px(CONTROL_HEIGHT))
            .px(px(SPACE_3))
            .flex()
            .items_center()
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border)
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.foreground)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .child(label)
            // gpui sends a click to a focused element on Enter and Space, so on_click
            // covers the pointer and the keyboard. A key handler here would fire twice.
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.run_control(index, control, cx);
            }))
    }

    /// One view in its place: the title bar, then the view's element.
    fn render_panel(
        &self,
        index: usize,
        place: Place,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let panel = &self.panels[index];
        let title_bar = h_flex()
            .id(ElementId::Name(format!("view-area-title-{index}").into()))
            .w_full()
            .h(px(CONTROL_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(SPACE_3))
            .px(px(SPACE_3))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.foreground)
                    .child(panel.title.clone()),
            )
            .child(
                h_flex()
                    .gap(px(SPACE_2))
                    .flex_shrink_0()
                    .child(self.control_button(index, PanelControl::Maximise, theme, cx))
                    .child(self.control_button(index, PanelControl::Close, theme, cx)),
            );
        let frame = v_flex()
            .id(ElementId::Name(format!("view-area-panel-{index}").into()))
            .test_support()
            .aria_label(panel.title.clone())
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(px(RADIUS_CONTROL))
            .child(title_bar)
            .child(div().flex_1().min_h_0().min_w_0().child((*panel.body)()));
        div()
            .absolute()
            .left(relative(place.x))
            .top(relative(place.y))
            .w(relative(place.width))
            .h(relative(place.height))
            .p(px(SPACE_1))
            .child(frame)
    }
}

impl Render for ViewArea {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        if self.panels.is_empty() {
            return v_flex()
                .id("view-area-empty")
                .test_support()
                .aria_label("No views open")
                .size_full()
                .bg(theme.background)
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "No views open",
                    "Open a plot to see it here",
                    cx,
                ))
                .into_any_element();
        }
        let mut area = div()
            .id("view-area")
            .test_support()
            .aria_label("Plot views")
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background);
        for (index, place) in self.layout.places().into_iter().enumerate() {
            if let Some(place) = place {
                area = area.child(self.render_panel(index, place, &theme, cx));
            }
        }
        area.into_any_element()
    }
}
