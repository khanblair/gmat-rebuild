//! Virtualized, filterable engine message list grouped by run.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    Context, ElementId, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, Role, ScrollStrategy, Size, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Theme, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list},
    div, px, size,
};

use crate::{
    components::{
        message_model::{
            MESSAGE_WRAP_COLS, MessageCounts, MessageFilter, MessageListEvent, MessageListRow,
            MessageListState, flatten_message_rows,
        },
        message_rows::{
            FilterButtonState, render_empty_state, render_filter_button, render_filtered_empty,
            render_message_row_content, render_notice_bar, render_run_header_row,
            render_streaming_bar,
        },
    },
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_3},
};

const PAGE_SCROLL_MESSAGES: usize = 8;

/// Virtualized, keyboard-navigable list of engine messages grouped by run.
pub struct MessageList {
    state: MessageListState,
    filter: MessageFilter,
    rows: Vec<MessageListRow>,
    /// Row heights for the virtual list, built once per row change, not per frame.
    item_sizes: Rc<Vec<Size<Pixels>>>,
    total_counts: MessageCounts,
    had_escaped: bool,
    wrap_cols: usize,
    focused_index: Option<usize>,
    last_rendered_range: Range<usize>,
    focus_handle: FocusHandle,
    /// One focus handle per filter button, in `MessageFilter::ALL` order.
    filter_focus: Vec<FocusHandle>,
    show_all_focus: FocusHandle,
    scroll_handle: VirtualListScrollHandle,
}

impl EventEmitter<MessageListEvent> for MessageList {}

impl MessageList {
    /// Creates a `MessageList` from plain run state.
    pub fn new(state: MessageListState, cx: &mut Context<Self>) -> Self {
        let mut list = Self {
            state: MessageListState::Empty,
            filter: MessageFilter::All,
            rows: Vec::new(),
            item_sizes: Rc::new(Vec::new()),
            total_counts: MessageCounts::default(),
            had_escaped: false,
            wrap_cols: MESSAGE_WRAP_COLS,
            focused_index: None,
            last_rendered_range: 0..0,
            focus_handle: cx.focus_handle().tab_stop(true),
            filter_focus: MessageFilter::ALL
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            show_all_focus: cx.focus_handle().tab_stop(true),
            scroll_handle: VirtualListScrollHandle::new(),
        };
        list.set_state(state, cx);
        list
    }

    pub fn state(&self) -> &MessageListState {
        &self.state
    }

    pub fn filter(&self) -> MessageFilter {
        self.filter
    }

    pub fn rows(&self) -> &[MessageListRow] {
        &self.rows
    }

    pub fn total_counts(&self) -> MessageCounts {
        self.total_counts
    }

    pub fn had_escaped(&self) -> bool {
        self.had_escaped
    }

    pub fn focused_index(&self) -> Option<usize> {
        self.focused_index
    }

    pub fn last_rendered_range(&self) -> Range<usize> {
        self.last_rendered_range.clone()
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Focus handle of the filter button for `filter`.
    pub fn filter_focus(&self, filter: MessageFilter) -> &FocusHandle {
        let ix = MessageFilter::ALL
            .iter()
            .position(|f| *f == filter)
            .unwrap_or(0);
        &self.filter_focus[ix]
    }

    /// Replaces the displayed message state while keeping the current filter.
    pub fn set_state(&mut self, state: MessageListState, cx: &mut Context<Self>) {
        self.state = state;
        self.rebuild_rows();
        cx.notify();
    }

    /// Changes the active level filter and scrolls back to the top.
    pub fn set_filter(&mut self, filter: MessageFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.focused_index = None;
        self.rebuild_rows();
        self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub(crate) fn on_filter_key_down(
        &mut self,
        filter: MessageFilter,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
            self.set_filter(filter, cx);
            cx.stop_propagation();
        }
    }

    pub fn scroll_to_row(&mut self, row_index: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let clamped = row_index.min(self.rows.len() - 1);
        self.scroll_handle
            .scroll_to_item(clamped, ScrollStrategy::Top);
        cx.notify();
    }

    fn is_streaming(&self) -> bool {
        matches!(self.state, MessageListState::Streaming(_))
    }

    fn rebuild_rows(&mut self) {
        let runs = match &self.state {
            MessageListState::Empty => {
                self.rows = Vec::new();
                self.item_sizes = Rc::new(Vec::new());
                self.total_counts = MessageCounts::default();
                self.had_escaped = false;
                self.focused_index = None;
                self.last_rendered_range = 0..0;
                return;
            }
            MessageListState::Streaming(runs) | MessageListState::Filled(runs) => runs,
        };
        let flat = flatten_message_rows(runs, self.filter, self.wrap_cols);
        self.rows = flat.rows;
        self.item_sizes = Rc::new(
            self.rows
                .iter()
                .map(|row| size(px(0.0), px(row.height_px())))
                .collect(),
        );
        self.total_counts = flat.total_counts;
        self.had_escaped = flat.had_escaped;
        self.last_rendered_range = 0..0;

        if let Some(ix) = self.focused_index {
            if self.rows.get(ix).is_some_and(MessageListRow::is_message) {
                return;
            }
            self.focused_index = self.first_message_index();
        }
    }

    fn first_message_index(&self) -> Option<usize> {
        self.rows.iter().position(MessageListRow::is_message)
    }

    fn last_message_index(&self) -> Option<usize> {
        self.rows.iter().rposition(MessageListRow::is_message)
    }

    fn step_message_index(&self, from: Option<usize>, delta: isize) -> Option<usize> {
        let Some(current) = from else {
            return if delta >= 0 {
                self.first_message_index()
            } else {
                self.last_message_index()
            };
        };
        let mut target = current;
        let steps = delta.unsigned_abs();
        for _ in 0..steps {
            let next = if delta > 0 {
                self.rows
                    .iter()
                    .enumerate()
                    .skip(target + 1)
                    .find(|(_, row)| row.is_message())
                    .map(|(ix, _)| ix)
            } else {
                self.rows
                    .iter()
                    .enumerate()
                    .take(target)
                    .rev()
                    .find(|(_, row)| row.is_message())
                    .map(|(ix, _)| ix)
            };
            match next {
                Some(ix) => target = ix,
                None => break,
            }
        }
        Some(target)
    }

    fn move_focus(&mut self, next: Option<usize>, cx: &mut Context<Self>) {
        let Some(ix) = next else {
            return;
        };
        self.focused_index = Some(ix);
        self.scroll_handle.scroll_to_item(ix, ScrollStrategy::Top);
        cx.notify();
    }

    fn activate_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(MessageListRow::Message { run_id, line, .. }) = self.rows.get(index).cloned()
        else {
            return;
        };
        self.focus_handle.focus(window, cx);
        self.focused_index = Some(index);
        if let Some(line_num) = line {
            cx.emit(MessageListEvent::OpenLine {
                run_id,
                line: line_num,
            });
        }
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.total_counts.total == 0 {
            return;
        }
        let next = match event.keystroke.key.as_str() {
            "down" => self.step_message_index(self.focused_index, 1),
            "up" => self.step_message_index(self.focused_index, -1),
            "pagedown" => {
                self.step_message_index(self.focused_index, PAGE_SCROLL_MESSAGES as isize)
            }
            "pageup" => {
                self.step_message_index(self.focused_index, -(PAGE_SCROLL_MESSAGES as isize))
            }
            "home" => self.first_message_index(),
            "end" => self.last_message_index(),
            "enter" | "space" => {
                if let Some(ix) = self.focused_index {
                    self.activate_row(ix, window, cx);
                    cx.stop_propagation();
                }
                return;
            }
            _ => return,
        };
        self.move_focus(next, cx);
        cx.stop_propagation();
    }

    /// One segmented control: the four filter buttons share a single border.
    fn render_filter_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut segments = h_flex()
            .id("messages-filter-segments")
            .test_support()
            .flex_shrink_0()
            .items_center()
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border);

        for (ix, filter) in MessageFilter::ALL.iter().enumerate() {
            let count = self.total_counts.for_filter(*filter);
            let active = self.filter == *filter;
            let focus = &self.filter_focus[ix];
            let state = FilterButtonState { count, active };
            let button = render_filter_button(*filter, state, focus, theme, cx);
            segments = segments.child(button);
        }

        h_flex()
            .id("messages-filter-bar")
            .test_support()
            .w_full()
            .h(px(CONTROL_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .px(px(SPACE_3))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(segments)
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        self.last_rendered_range = range.clone();
        let list_focused = self.focus_handle.is_focused(window);
        let theme = cx.theme().clone();
        let focused_index = self.focused_index;
        let wrap_cols = self.wrap_cols;

        range
            .filter_map(|ix| {
                let row = self.rows.get(ix)?.clone();
                if matches!(row, MessageListRow::RunHeader { .. }) {
                    return Some(render_run_header_row(ix, &row, &theme).into_any_element());
                }
                let is_focused = focused_index == Some(ix);
                let label = row.accessibility_label();
                let height = row.height_px();
                let has_line = matches!(row, MessageListRow::Message { line: Some(_), .. });
                let bg = if is_focused {
                    theme.list_active
                } else {
                    theme.background
                };
                let border_color = if is_focused && list_focused {
                    theme.ring
                } else {
                    bg
                };
                let content = render_message_row_content(ix, &row, wrap_cols, &theme);

                let mut el = div()
                    .id(ElementId::Name(format!("message-row-{ix}").into()))
                    .test_support()
                    .role(Role::ListItem)
                    .aria_label(label)
                    .w_full()
                    .h(px(height))
                    .px(px(SPACE_3))
                    .bg(bg)
                    .border_2()
                    .border_color(border_color)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate_row(ix, window, cx);
                    }))
                    .child(content);

                if has_line {
                    el = el
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.list_hover));
                }
                Some(el.into_any_element())
            })
            .collect()
    }
    fn render_list_body(
        &mut self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let item_sizes = Rc::clone(&self.item_sizes);
        let entity = cx.entity().clone();
        let focus_handle = self.focus_handle.clone();
        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("messages-list")
            .test_support()
            .role(Role::List)
            .aria_label("Engine messages")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .track_focus(&focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(
                v_virtual_list(
                    entity,
                    "messages-virtual-list",
                    item_sizes,
                    Self::render_rows,
                )
                .track_scroll(&scroll_handle)
                .size_full(),
            )
    }
}

impl Render for MessageList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let streaming = self.is_streaming();
        let streaming_bar = streaming.then(|| render_streaming_bar(&theme));

        if self.total_counts.total == 0 {
            return v_flex()
                .size_full()
                .min_h_0()
                .min_w_0()
                .children(streaming_bar)
                .child(div().flex_1().min_h_0().child(render_empty_state(cx)))
                .into_any_element();
        }

        let filter_bar = self.render_filter_bar(&theme, cx);
        let escaped_bar = self.had_escaped.then(|| {
            render_notice_bar(
                "messages-escaped-notice",
                LucideIcon::TriangleAlert,
                "Control and direction characters are escaped.",
                theme.warning,
                &theme,
            )
        });
        let body = if self.rows.is_empty() {
            div()
                .flex_1()
                .min_h_0()
                .child(render_filtered_empty(
                    self.filter,
                    self.total_counts,
                    &self.show_all_focus,
                    &theme,
                    cx,
                ))
                .into_any_element()
        } else {
            self.render_list_body(&theme, cx).into_any_element()
        };

        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(filter_bar)
            .children(streaming_bar)
            .children(escaped_bar)
            .child(body)
            .into_any_element()
    }
}
