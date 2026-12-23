//! Expandable row displaying one agent tool call with escaped arguments and diff.

use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, Theme, button::Button, h_flex,
        spinner::Spinner, v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_model::{
            DiffContent, ToolCallItem, ToolCallRowEvent, ToolCallState, UndoOffer, UndoStatus,
            diff_too_large_reason,
        },
        diff_view::DiffView,
        safe_text::escape_visible_text,
    },
    tokens::{ICON_SMALL, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

struct EscapedToolFields {
    action: String,
    target: String,
    detail: Option<String>,
    arguments: Vec<(String, String)>,
    had_escaped: bool,
}

fn escape_tool_fields(item: &ToolCallItem) -> EscapedToolFields {
    let action = escape_visible_text(&item.action);
    let target = escape_visible_text(&item.target);
    let mut had_escaped = action.had_escaped || target.had_escaped;

    let detail = item.detail.as_deref().map(|raw| {
        let escaped = escape_visible_text(raw);
        had_escaped |= escaped.had_escaped;
        escaped.text
    });

    let mut arguments = Vec::with_capacity(item.arguments.len());
    for (k, v) in &item.arguments {
        let ek = escape_visible_text(k);
        let ev = escape_visible_text(v);
        had_escaped |= ek.had_escaped || ev.had_escaped;
        arguments.push((ek.text, ev.text));
    }

    EscapedToolFields {
        action: action.text,
        target: target.text,
        detail,
        arguments,
        had_escaped,
    }
}

/// Renders one action the agent ran or is running, with expandable arguments and diff.
pub struct ToolCallRow {
    item: ToolCallItem,
    escaped: EscapedToolFields,
    diff_view: Option<Entity<DiffView>>,
    focus_handle: FocusHandle,
}

impl EventEmitter<ToolCallRowEvent> for ToolCallRow {}

impl ToolCallRow {
    pub fn new(item: ToolCallItem, cx: &mut Context<Self>) -> Self {
        let escaped = escape_tool_fields(&item);
        let diff_view = build_diff_view(&item.id, &item.diff, cx);
        Self {
            item,
            escaped,
            diff_view,
            focus_handle: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn item(&self) -> &ToolCallItem {
        &self.item
    }

    pub fn is_expanded(&self) -> bool {
        self.item.expanded
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub fn diff_view(&self) -> Option<&Entity<DiffView>> {
        self.diff_view.as_ref()
    }

    pub fn set_item(&mut self, item: ToolCallItem, cx: &mut Context<Self>) {
        self.escaped = escape_tool_fields(&item);
        self.diff_view = build_diff_view(&item.id, &item.diff, cx);
        self.item = item;
        cx.notify();
    }

    pub fn toggle_expanded(&mut self, cx: &mut Context<Self>) {
        self.item.expanded = !self.item.expanded;
        cx.emit(ToolCallRowEvent::ToggleExpanded {
            id: self.item.id.clone(),
        });
        cx.notify();
    }

    fn render_header(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let id = &self.item.id;
        let state = self.item.state;
        let chevron = if self.item.expanded {
            LucideIcon::ChevronDown
        } else {
            LucideIcon::ChevronRight
        };
        let label = format!(
            "{}, {}, {}",
            self.escaped.action,
            self.escaped.target,
            state.label()
        );

        h_flex()
            .id(ElementId::Name(format!("tool-row-toggle-{id}").into()))
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .px(px(SPACE_2))
            .py(px(SPACE_2))
            .items_center()
            .gap(px(SPACE_2))
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .track_focus(&self.focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            // Enter and Space reach this header as a click from gpui, so it needs no key handler.
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_expanded(cx);
            }))
            .child(
                Icon::new(chevron)
                    .with_size(px(ICON_SMALL))
                    .text_color(theme.muted_foreground),
            )
            .child(render_header_summary(
                &self.escaped.action,
                &self.escaped.target,
                theme,
            ))
            .child(render_state_tag(state, theme))
    }

    fn render_details(&self, theme: &Theme) -> impl IntoElement {
        let mut container = v_flex()
            .id(ElementId::Name(
                format!("tool-row-details-{}", self.item.id).into(),
            ))
            .test_support()
            .w_full()
            .min_w_0()
            .px(px(SPACE_3))
            .py(px(SPACE_2))
            .gap(px(SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background);

        if self.escaped.had_escaped {
            container = container.child(render_warning_line(
                "Control and direction characters are escaped.",
                theme,
            ));
        }
        // The header cuts a long target, so the details show all of it.
        if !self.escaped.target.is_empty() {
            container = container.child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(self.escaped.target.clone()),
            );
        }
        if let Some(detail) = &self.escaped.detail {
            container = container.child(
                div()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(self.item.state.color(theme))
                    .child(detail.clone()),
            );
        }
        if !self.escaped.arguments.is_empty() {
            container = container.child(render_arguments(&self.escaped.arguments, theme));
        }
        match &self.item.diff {
            DiffContent::None => {}
            DiffContent::Text { before, after } => {
                if let Some(diff_view) = &self.diff_view {
                    container = container.child(diff_view.clone());
                } else if let Some(reason) = diff_too_large_reason(before, after) {
                    container = container.child(render_warning_line(&reason, theme));
                }
            }
            DiffContent::Unavailable { reason } => {
                let escaped_reason = escape_visible_text(reason).text;
                container = container.child(render_warning_line(
                    &format!("Diff unavailable: {escaped_reason}"),
                    theme,
                ));
            }
        }
        container
    }

    /// Emits the undo request for this row's offer. A row without an open offer emits nothing.
    fn request_undo(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self
            .item
            .undo
            .as_ref()
            .filter(|offer| offer.button_enabled())
        else {
            return;
        };
        let event = ToolCallRowEvent::UndoRequested {
            id: self.item.id.clone(),
            path: offer.path.clone(),
            after_digest: offer.after_digest.clone(),
        };
        cx.emit(event);
    }

    fn undo_button(&self, offer: &UndoOffer, cx: &mut Context<Self>) -> impl IntoElement {
        let id = &self.item.id;
        Button::new(ElementId::Name(format!("tool-undo-{id}").into()))
            .small()
            .outline()
            .label("Undo edit")
            .accessibility_label("Undo edit")
            .tab_stop(true)
            .disabled(!offer.button_enabled())
            .on_click(cx.listener(|this, _, _, cx| {
                this.request_undo(cx);
            }))
    }

    /// The undo button while the offer is open, then the result or the refusal in words.
    fn render_undo(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let offer = self.item.undo.as_ref()?;
        let show_button = offer.shows_button(self.item.state);
        let message = offer.message();
        if !show_button && message.is_none() {
            return None;
        }
        let button = show_button.then(|| self.undo_button(offer, cx));
        let text = message.map(|raw| {
            let color = match offer.status {
                UndoStatus::Refused { .. } => theme.warning,
                _ => theme.muted_foreground,
            };
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(escape_visible_text(&raw).text)
        });
        Some(
            h_flex()
                .w_full()
                .min_w_0()
                .px(px(SPACE_2))
                .pb(px(SPACE_2))
                .gap(px(SPACE_2))
                .items_center()
                .children(button)
                .children(text),
        )
    }
}

fn build_diff_view(
    id: &str,
    diff: &DiffContent,
    cx: &mut Context<ToolCallRow>,
) -> Option<Entity<DiffView>> {
    match diff {
        DiffContent::Text { before, after } => {
            if diff_too_large_reason(before, after).is_some() {
                return None;
            }
            let prefix = format!("tool-diff-{id}");
            Some(cx.new(|cx| DiffView::from_texts(prefix, before, after, cx)))
        }
        DiffContent::None | DiffContent::Unavailable { .. } => None,
    }
}

/// The action and its target on one line. A long target is cut with an ellipsis.
fn render_header_summary(action: &str, target: &str, theme: &Theme) -> impl IntoElement {
    h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_1))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(action.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(target.to_owned()),
        )
}

fn render_state_tag(state: ToolCallState, theme: &Theme) -> impl IntoElement {
    let color = state.color(theme);
    let icon = if state == ToolCallState::Running {
        Spinner::new().xsmall().color(color).into_any_element()
    } else {
        Icon::new(state.icon())
            .with_size(px(ICON_SMALL))
            .text_color(color)
            .into_any_element()
    };

    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_1))
        .child(icon)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(state.label()),
        )
}

fn render_arguments(args: &[(String, String)], theme: &Theme) -> impl IntoElement {
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Arguments"),
        )
        .children(args.iter().map(|(key, value)| {
            v_flex()
                .w_full()
                .min_w_0()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_color(theme.muted_foreground)
                        .child(format!("{key}:")),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .pl(px(SPACE_2))
                        .text_color(theme.foreground)
                        .child(value.clone()),
                )
        }))
}

fn render_warning_line(text: &str, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_center()
        .gap(px(SPACE_2))
        .child(
            Icon::new(LucideIcon::TriangleAlert)
                .with_size(px(ICON_SMALL))
                .text_color(theme.warning),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.warning)
                .child(text.to_owned()),
        )
}

impl Render for ToolCallRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let details = self.item.expanded.then(|| self.render_details(&theme));

        // The frame around the row comes from the list it sits in (`agent_panel_rows`).
        v_flex()
            .id(ElementId::Name(format!("tool-row-{}", self.item.id).into()))
            .test_support()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(self.render_header(&theme, cx))
            .children(self.render_undo(&theme, cx))
            .children(details)
    }
}
