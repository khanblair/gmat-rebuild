//! The header of the Messages panel: its title, the level filter with counts and an optional
//! control at the end. Also the plain data that names a run group.

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _,
    component::{ActiveTheme as _, h_flex},
    div, px,
};

use crate::{
    components::{
        message_list::MessageList,
        message_model::MessageFilter,
        message_rows::{FilterButtonState, render_filter_button},
        output_model::RunOutcome,
    },
    tokens::MESSAGES_HEADER_HEIGHT,
};

/// What a run group header says about its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunGroup {
    /// Counting from 1 for the oldest run of the mission.
    pub number: usize,
    /// `None` while the run has not ended.
    pub outcome: Option<RunOutcome>,
    /// The run has not ended and is paused.
    pub paused: bool,
}

impl MessageList {
    /// The title, the filter and `end`, the control at the right edge.
    pub fn header(&mut self, end: Option<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let filter = self.render_filter(cx);
        let theme = cx.theme();
        h_flex()
            .id("messages-filter-bar")
            .test_support()
            .w_full()
            .h(px(MESSAGES_HEADER_HEIGHT))
            .flex_shrink_0()
            .items_center()
            .gap(px(10.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child("Messages"),
            )
            .child(filter)
            .child(div().flex_1())
            .children(end)
            .into_any_element()
    }

    /// One segmented control of the level filters.
    fn render_filter(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let counts = self.total_counts();
        let mut segments = h_flex()
            .id("messages-filter-segments")
            .test_support()
            .flex_shrink_0()
            .items_center()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(8.0))
            .bg(theme.muted);
        for filter in MessageFilter::ALL {
            let state = FilterButtonState {
                count: counts.for_filter(*filter),
                active: self.filter() == *filter,
            };
            let focus = self.filter_focus(*filter);
            segments = segments.child(render_filter_button(*filter, state, focus, &theme, cx));
        }
        segments
    }
}
