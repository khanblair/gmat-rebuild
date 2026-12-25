//! How an [`ApprovalCard`] is drawn: the head, the sections under it and the button row.

use gpui_kit::{
    Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_model::{ApprovalDecision, ApprovalState, DiffContent, RiskClass},
        approval_card::ApprovalCard,
        approval_kind,
        approval_parts::{render_arguments, render_file_list, render_notice},
    },
    kit::{btn, text_button},
    tokens::{
        SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_BODY_SIZE, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Side padding of the card's sections.
const CARD_PAD_X: f32 = 14.0;

impl ApprovalCard {
    /// The caption, title, action name, summary and files.
    pub(super) fn render_head(&self, theme: &Theme) -> impl IntoElement + use<> {
        let id = &self.request.id;
        let title = approval_kind::title(
            &self.request.action,
            self.escaped.files.first().map(String::as_str),
        );
        // The action name carries the test id, whether it is the title or the line under it.
        let action = div()
            .id(ElementId::Name(format!("approval-action-{id}").into()))
            .test_support()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .child(self.escaped.action.clone());
        let strong = |text: gpui_kit::AnyElement| {
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(TYPE_BODY_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(text)
        };
        let heading = match title {
            Some(title) => v_flex()
                .w_full()
                .min_w_0()
                .gap(px(SPACE_1))
                .child(self.title_row(strong(title.into_any_element()), theme))
                .child(
                    action
                        .font_family(theme.mono_font_family.clone())
                        .text_size(px(TYPE_LABEL_SIZE))
                        .text_color(theme.muted_foreground),
                ),
            None => self.title_row(strong(action.into_any_element()), theme),
        };
        v_flex()
            .w_full()
            .min_w_0()
            .px(px(CARD_PAD_X))
            .pt(px(SPACE_4))
            .pb(px(SPACE_3))
            .gap(px(SPACE_2))
            .child(self.render_caption(theme))
            .child(heading)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(approval_kind::summary(&self.request)),
            )
            .child(render_file_list(id, &self.escaped.files, theme))
    }

    /// The title, with "Pending approval" at its right while the card waits.
    fn title_row(&self, title: Div, theme: &Theme) -> Div {
        let pending = self.request.state == ApprovalState::Pending;
        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(SPACE_3))
            .child(title)
            .children(pending.then(|| {
                div()
                    .flex_shrink_0()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.warning)
                    .child(self.request.state.label())
            }))
    }

    /// The risk in words.
    fn render_caption(&self, theme: &Theme) -> impl IntoElement + use<> {
        let (glyph, words) = approval_kind::caption(&self.request);
        let color = match self.request.risk {
            RiskClass::External => theme.warning,
            RiskClass::Forbidden => theme.danger,
            RiskClass::Read | RiskClass::Edit => theme.muted_foreground,
        };
        h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_LABEL_SIZE))
            .font_weight(FontWeight::SEMIBOLD)
            .child(glyph.icon(12.0).text_color(color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_color(color)
                    .child(words.to_uppercase()),
            )
    }

    /// Arguments, warnings, the diff and the no-change line, each under its own rule.
    pub(super) fn render_sections(&self, theme: &Theme) -> Vec<Div> {
        let id = &self.request.id;
        let section = || {
            v_flex()
                .w_full()
                .min_w_0()
                .px(px(CARD_PAD_X))
                .py(px(SPACE_3))
                .gap(px(SPACE_3))
                .border_t_1()
                .border_color(theme.border)
        };
        let mut sections = Vec::new();
        if !self.escaped.arguments.is_empty() {
            sections.push(section().child(render_arguments(id, &self.escaped.arguments, theme)));
        }
        let notices = self.render_notices(theme);
        if !notices.is_empty() {
            sections.push(section().children(notices));
        }
        if let Some(diff_view) = &self.diff_view {
            sections.push(section().px(px(SPACE_3)).child(diff_view.clone()));
        } else if !self.request.changes_files
            && self.request.diff == DiffContent::None
            && self.escaped.unshowable_reason.is_none()
        {
            let line = div()
                .id(ElementId::Name(format!("approval-no-diff-{id}").into()))
                .test_support()
                .aria_label("No file changes.")
                .w_full()
                .min_w_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("No file changes.");
            sections.push(section().child(line));
        }
        sections
    }

    fn render_notices(&self, theme: &Theme) -> Vec<gpui_kit::AnyElement> {
        let mut notices = Vec::new();
        if self.escaped.had_escaped {
            notices.push(
                render_notice(
                    LucideIcon::TriangleAlert,
                    "Control and direction characters are escaped.",
                    theme.warning,
                )
                .into_any_element(),
            );
        }
        if self.request.risk == RiskClass::Forbidden {
            notices.push(
                render_notice(
                    LucideIcon::CircleX,
                    "Forbidden actions cannot be allowed.",
                    theme.danger,
                )
                .into_any_element(),
            );
        }
        if let Some(reason) = &self.escaped.unshowable_reason {
            let text = format!("Cannot show full content. Allowing is disabled. {reason}");
            notices
                .push(render_notice(LucideIcon::CircleX, &text, theme.danger).into_any_element());
        }
        notices
    }

    /// The buttons while the card waits, then what was decided.
    pub(super) fn render_footer(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let footer = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_3))
            .px(px(CARD_PAD_X))
            .pt(px(SPACE_3))
            .pb(px(SPACE_4))
            .border_t_1()
            .border_color(theme.border)
            // The buttons are ordered among themselves, so Deny comes before Allow by Tab.
            .tab_group();
        if self.request.state == ApprovalState::Pending {
            return footer
                .child(self.allow_button(cx))
                .child(self.deny_button(cx))
                .children(self.session_button(cx));
        }
        let color = self.request.state.color(theme);
        footer
            .child(
                div()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .child(self.request.state.label()),
            )
            .children(self.undo_button(cx))
    }

    fn deny_button(&self, cx: &mut Context<Self>) -> Button {
        let id = &self.request.id;
        let generation = self.request_generation;
        btn(
            ElementId::Name(format!("approval-refuse-{id}").into()),
            "Deny",
        )
        .outline()
        .track_focus(&self.refuse_focus)
        .tab_stop(true)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.emit_decision(generation, ApprovalDecision::Refuse, cx);
        }))
    }

    /// An external action is allowed once; the warning color marks it.
    fn allow_button(&self, cx: &mut Context<Self>) -> Button {
        let id = &self.request.id;
        let generation = self.request_generation;
        let external = self.request.risk == RiskClass::External;
        let label = if external { "Allow once" } else { "Allow" };
        let button = btn(
            ElementId::Name(format!("approval-allow-{id}").into()),
            label,
        )
        .track_focus(&self.allow_focus)
        .tab_stop(true)
        .disabled(!self.request.allow_enabled())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.emit_decision(generation, ApprovalDecision::Allow, cx);
        }));
        if external {
            button.warning().outline()
        } else {
            button.primary()
        }
    }

    fn session_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        if !self.request.shows_session_button() {
            return None;
        }
        let id = &self.request.id;
        let generation = self.request_generation;
        let button = text_button(
            ElementId::Name(format!("approval-session-{id}").into()),
            "Allow edits for this session".into(),
            TYPE_BODY_SIZE,
            crate::tokens::CONTROL_HEIGHT,
        )
        .link()
        .track_focus(&self.session_focus)
        .tab_stop(true)
        .disabled(!self.request.session_allow_enabled())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.emit_decision(generation, ApprovalDecision::AllowEditsForSession, cx);
        }));
        Some(button)
    }

    fn undo_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let (_, offer) = self.undo.as_ref()?;
        if !self.request.state.is_allowed() {
            return None;
        }
        let id = &self.request.id;
        let button = text_button(
            ElementId::Name(format!("approval-undo-{id}").into()),
            "Undo edit".into(),
            TYPE_DENSE_SIZE,
            crate::tokens::MIN_TARGET_SIZE,
        )
        .link()
        .tab_stop(true)
        .disabled(!offer.button_enabled())
        .on_click(cx.listener(|this, _, _, cx| this.request_undo(cx)));
        Some(button)
    }
}
