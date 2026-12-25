//! Expandable row displaying one agent tool call with escaped arguments and diff.

use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, Theme, button::ButtonVariants as _,
        h_flex, spinner::Spinner, v_flex,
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
        tool_words::{state_word, verb},
    },
    icons::Glyph,
    kit::text_button,
    tokens::{
        ICON_SMALL, MIN_TARGET_SIZE, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Side padding of a row inside its group card.
const ROW_PAD_X: f32 = 10.0;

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

    /// The row's one line: a state icon, what was done and to what. Clicking it opens the
    /// arguments, the result and the diff.
    fn render_header(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = &self.item.id;
        let state = self.item.state;
        let words = verb(&self.escaped.action);
        let label = format!("{words}, {}, {}", self.escaped.target, state.label());

        h_flex()
            .id(ElementId::Name(format!("tool-row-toggle-{id}").into()))
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .flex_1()
            .min_w_0()
            .min_h(px(MIN_TARGET_SIZE))
            .px(px(ROW_PAD_X))
            .py(px(SPACE_1))
            .items_center()
            .gap(px(SPACE_3))
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .track_focus(&self.focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            // Enter and Space reach this header as a click from gpui, so it needs no key handler.
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_expanded(cx);
            }))
            .child(render_state_icon(state, theme))
            .child(render_summary(
                words,
                &self.escaped.target,
                state_word(state),
                theme,
            ))
    }

    fn render_details(&self, theme: &Theme) -> impl IntoElement + use<> {
        let mut container = v_flex()
            .id(ElementId::Name(
                format!("tool-row-details-{}", self.item.id).into(),
            ))
            .test_support()
            .w_full()
            .min_w_0()
            .px(px(ROW_PAD_X))
            .py(px(SPACE_3))
            .gap(px(SPACE_3));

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
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(detail.clone()),
            );
        }
        if !self.escaped.arguments.is_empty() {
            container = container.child(render_arguments(&self.escaped.arguments, theme));
        }
        container.children(self.render_diff(theme))
    }

    /// The diff, or why it cannot be shown.
    fn render_diff(&self, theme: &Theme) -> Option<gpui_kit::AnyElement> {
        match &self.item.diff {
            DiffContent::None => None,
            DiffContent::Text { before, after } => match &self.diff_view {
                Some(diff_view) => Some(diff_view.clone().into_any_element()),
                None => diff_too_large_reason(before, after)
                    .map(|reason| render_warning_line(&reason, theme).into_any_element()),
            },
            DiffContent::Unavailable { reason } => {
                let escaped_reason = escape_visible_text(reason).text;
                let text = format!("Diff unavailable: {escaped_reason}");
                Some(render_warning_line(&text, theme).into_any_element())
            }
        }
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

    /// "Undo edit" at the end of the row, while the offer is open or its undo is running.
    fn undo_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let offer: &UndoOffer = self.item.undo.as_ref()?;
        if !offer.shows_button(self.item.state) {
            return None;
        }
        let button = text_button(
            ElementId::Name(format!("tool-undo-{}", self.item.id).into()),
            "Undo edit".into(),
            TYPE_DENSE_SIZE,
            MIN_TARGET_SIZE,
        )
        .link()
        .tab_stop(true)
        .disabled(!offer.button_enabled())
        .on_click(cx.listener(|this, _, _, cx| {
            this.request_undo(cx);
        }));
        Some(div().flex_shrink_0().child(button))
    }

    /// The result of an undo, or why it was refused, in words.
    fn render_undo_message(&self, theme: &Theme) -> Option<impl IntoElement + use<>> {
        let offer = self.item.undo.as_ref()?;
        let raw = offer.message()?;
        let color = match offer.status {
            UndoStatus::Refused { .. } => theme.warning,
            _ => theme.muted_foreground,
        };
        Some(
            div()
                .w_full()
                .min_w_0()
                .px(px(ROW_PAD_X))
                .pb(px(SPACE_2))
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(escape_visible_text(&raw).text),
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

/// The words, the target and, when the call did not succeed, how it ended. A long line is cut
/// with an ellipsis; the opened row shows the whole target.
fn render_summary(
    words: &str,
    target: &str,
    ended: Option<&'static str>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let line = if target.is_empty() {
        words.to_owned()
    } else {
        format!("{words} {target}")
    };
    h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_3))
        .text_size(px(TYPE_DENSE_SIZE))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.foreground)
                .child(line),
        )
        .children(ended.map(|word| {
            div()
                .flex_shrink_0()
                .text_color(theme.muted_foreground)
                .child(word)
        }))
}

fn render_state_icon(state: ToolCallState, theme: &Theme) -> gpui_kit::AnyElement {
    let color = state.color(theme);
    let glyph = match state {
        ToolCallState::Running => {
            return Spinner::new().xsmall().color(color).into_any_element();
        }
        ToolCallState::Done => Glyph::Ok,
        ToolCallState::Failed => Glyph::Warn,
        ToolCallState::Refused => Glyph::Slash,
        ToolCallState::Stopped => Glyph::Stop,
    };
    glyph
        .icon(ICON_SMALL)
        .flex_shrink_0()
        .text_color(color)
        .into_any_element()
}

fn render_arguments(args: &[(String, String)], theme: &Theme) -> impl IntoElement + use<> {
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

fn render_warning_line(text: &str, theme: &Theme) -> impl IntoElement + use<> {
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
        let header = h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .child(self.render_header(&theme, cx))
            .children(self.undo_button(cx));

        // The frame around the row comes from the list it sits in (`agent_panel_rows`).
        v_flex()
            .id(ElementId::Name(format!("tool-row-{}", self.item.id).into()))
            .test_support()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(header)
            .children(self.render_undo_message(&theme))
            .children(details)
    }
}
