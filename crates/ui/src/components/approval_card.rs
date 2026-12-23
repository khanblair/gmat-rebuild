//! Permission approval card showing exact files, escaped text, diff, and risk class.

use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_model::{
            ApprovalCardEvent, ApprovalDecision, ApprovalRequest, ApprovalState, DiffContent,
            RiskClass, diff_too_large_reason,
        },
        approval_parts::{
            EscapedApprovalFields, escape_approval_fields, render_arguments, render_file_list,
            render_notice,
        },
        diff_view::DiffView,
    },
    tokens::{
        ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Renders one permission request and emits [`ApprovalCardEvent`] decisions.
///
/// The card never mutates its own approval state and never auto-focuses Allow.
pub struct ApprovalCard {
    request: ApprovalRequest,
    escaped: EscapedApprovalFields,
    diff_view: Option<Entity<DiffView>>,
    card_focus: FocusHandle,
    refuse_focus: FocusHandle,
    allow_focus: FocusHandle,
    session_focus: FocusHandle,
    stale_focus: Vec<FocusHandle>,
    request_generation: u64,
}

impl EventEmitter<ApprovalCardEvent> for ApprovalCard {}

impl ApprovalCard {
    pub fn new(request: ApprovalRequest, cx: &mut Context<Self>) -> Self {
        let escaped = escape_approval_fields(&request);
        let diff_view = build_diff_view(&request, cx);
        Self {
            request,
            escaped,
            diff_view,
            // A handle passed to `track_focus` keeps its own tab-stop flag, so the
            // flag is set on each handle here.
            card_focus: cx.focus_handle().tab_stop(true),
            refuse_focus: cx.focus_handle().tab_stop(true),
            allow_focus: cx.focus_handle().tab_stop(true),
            session_focus: cx.focus_handle().tab_stop(true),
            stale_focus: Vec::new(),
            request_generation: 0,
        }
    }

    pub fn request(&self) -> &ApprovalRequest {
        &self.request
    }

    pub fn card_focus(&self) -> &FocusHandle {
        &self.card_focus
    }

    pub fn refuse_focus(&self) -> &FocusHandle {
        &self.refuse_focus
    }

    pub fn allow_focus(&self) -> &FocusHandle {
        &self.allow_focus
    }

    pub fn session_focus(&self) -> &FocusHandle {
        &self.session_focus
    }

    pub fn diff_view(&self) -> Option<&Entity<DiffView>> {
        self.diff_view.as_ref()
    }

    pub fn set_request(&mut self, request: ApprovalRequest, cx: &mut Context<Self>) {
        if request != self.request {
            self.request_generation = self.request_generation.wrapping_add(1);
            let old_allow =
                std::mem::replace(&mut self.allow_focus, cx.focus_handle().tab_stop(true));
            let old_session =
                std::mem::replace(&mut self.session_focus, cx.focus_handle().tab_stop(true));
            self.stale_focus.push(old_allow);
            self.stale_focus.push(old_session);
        }
        self.escaped = escape_approval_fields(&request);
        self.diff_view = build_diff_view(&request, cx);
        self.request = request;
        cx.notify();
    }

    fn emit_decision(
        &mut self,
        generation: u64,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        if generation != self.request_generation {
            return;
        }
        let allowed = match decision {
            ApprovalDecision::Refuse => self.request.state == ApprovalState::Pending,
            ApprovalDecision::Allow => self.request.allow_enabled(),
            ApprovalDecision::AllowEditsForSession => self.request.session_allow_enabled(),
        };
        if !allowed {
            return;
        }
        cx.emit(ApprovalCardEvent::Decision {
            id: self.request.id.clone(),
            decision,
        });
    }

    fn on_card_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Never allow Enter or Space on the card container to approve an action.
        if self.card_focus.is_focused(window)
            && matches!(event.keystroke.key.as_str(), "enter" | "space")
        {
            cx.stop_propagation();
        }
    }

    fn render_header(&self, theme: &Theme) -> impl IntoElement {
        let risk = self.request.risk;
        let state = self.request.state;
        let risk_color = risk.color(theme);
        let state_color = state.color(theme);

        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(SPACE_2))
            .px(px(SPACE_3))
            .py(px(SPACE_2))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .items_center()
                    .gap(px(SPACE_1))
                    .child(
                        Icon::new(risk.icon())
                            .with_size(px(ICON_SMALL))
                            .text_color(risk_color),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(risk_color)
                            .child(format!("{} risk", risk.label())),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(SPACE_1))
                    .child(
                        Icon::new(state.icon())
                            .with_size(px(ICON_SMALL))
                            .text_color(state_color),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .text_color(state_color)
                            .child(state.label()),
                    ),
            )
    }

    fn render_body(&self, theme: &Theme) -> impl IntoElement {
        let id = &self.request.id;
        let mut body = v_flex()
            .w_full()
            .min_w_0()
            .px(px(SPACE_3))
            .py(px(SPACE_2))
            .gap(px(SPACE_2))
            .child(
                div()
                    .id(ElementId::Name(format!("approval-action-{id}").into()))
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(self.escaped.action.clone()),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(self.request.risk.description()),
            )
            .child(render_file_list(id, &self.escaped.files, theme));

        if !self.escaped.arguments.is_empty() {
            body = body.child(render_arguments(id, &self.escaped.arguments, theme));
        }
        body = self.append_body_notices(body, theme);
        if let Some(diff_view) = &self.diff_view {
            body = body.child(diff_view.clone());
        } else if !self.request.changes_files
            && self.request.diff == DiffContent::None
            && self.escaped.unshowable_reason.is_none()
        {
            body = body.child(
                div()
                    .id(ElementId::Name(format!("approval-no-diff-{id}").into()))
                    .test_support()
                    .aria_label("No file changes.")
                    .w_full()
                    .min_w_0()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child("No file changes."),
            );
        }
        body
    }

    fn append_body_notices(&self, mut body: gpui_kit::Div, theme: &Theme) -> gpui_kit::Div {
        if self.escaped.had_escaped {
            body = body.child(render_notice(
                LucideIcon::TriangleAlert,
                "Control and direction characters are escaped.",
                theme.warning,
            ));
        }
        if self.request.risk == RiskClass::Forbidden {
            body = body.child(render_notice(
                LucideIcon::CircleX,
                "Forbidden actions cannot be allowed.",
                theme.danger,
            ));
        }
        if let Some(reason) = &self.escaped.unshowable_reason {
            body = body.child(render_notice(
                LucideIcon::CircleX,
                &format!("Cannot show full content. Allowing is disabled. {reason}"),
                theme.danger,
            ));
        }
        body
    }

    fn render_actions(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let id = &self.request.id;
        let generation = self.request_generation;
        let allow_enabled = self.request.allow_enabled();
        let session_enabled = self.request.session_allow_enabled();
        let show_session = self.request.shows_session_button();

        // Refuse comes before Allow in tab order so moving focus never lands on Allow first.
        let refuse_btn = Button::new(ElementId::Name(format!("approval-refuse-{id}").into()))
            .small()
            .outline()
            .label("Refuse")
            .accessibility_label("Refuse")
            .track_focus(&self.refuse_focus)
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.emit_decision(generation, ApprovalDecision::Refuse, cx);
            }));

        // An external action is allowed once; the warning color marks it.
        let external = self.request.risk == RiskClass::External;
        let allow_label = if external { "Allow once" } else { "Allow" };
        let allow_base = Button::new(ElementId::Name(format!("approval-allow-{id}").into()))
            .small()
            .label(allow_label)
            .accessibility_label(allow_label)
            .track_focus(&self.allow_focus)
            .tab_stop(true)
            .disabled(!allow_enabled)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.emit_decision(generation, ApprovalDecision::Allow, cx);
            }));
        let allow_btn = if external {
            allow_base.warning()
        } else {
            allow_base.primary()
        };

        let session_btn = show_session.then(|| {
            Button::new(ElementId::Name(format!("approval-session-{id}").into()))
                .small()
                .link()
                .label("Allow edits for this session")
                .accessibility_label("Allow edits for this session")
                .track_focus(&self.session_focus)
                .tab_stop(true)
                .disabled(!session_enabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.emit_decision(generation, ApprovalDecision::AllowEditsForSession, cx);
                }))
        });

        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_2))
            .px(px(SPACE_3))
            .py(px(SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(refuse_btn)
            .child(allow_btn)
            .children(session_btn)
    }
}

fn build_diff_view(
    request: &ApprovalRequest,
    cx: &mut Context<ApprovalCard>,
) -> Option<Entity<DiffView>> {
    match &request.diff {
        DiffContent::Text { before, after } => {
            if diff_too_large_reason(before, after).is_some() {
                return None;
            }
            let prefix = format!("approval-diff-{}", request.id);
            Some(cx.new(|cx| DiffView::from_texts(prefix, before, after, cx)))
        }
        DiffContent::None | DiffContent::Unavailable { .. } => None,
    }
}

impl Render for ApprovalCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self
            .stale_focus
            .drain(..)
            .any(|handle| handle.is_focused(window))
        {
            self.card_focus.focus(window, cx);
        }
        let theme = cx.theme().clone();
        let border_color = match (self.request.state, self.request.risk) {
            (ApprovalState::Pending, RiskClass::Forbidden) => theme.danger,
            (ApprovalState::Pending, RiskClass::External) => theme.warning,
            _ => theme.border,
        };
        let on_card_key_down = cx.listener(Self::on_card_key_down);
        let actions =
            (self.request.state == ApprovalState::Pending).then(|| self.render_actions(&theme, cx));
        let label = format!(
            "{} approval, {}, {}",
            self.request.risk.label(),
            self.request.state.label(),
            self.escaped.action
        );

        v_flex()
            .id(ElementId::Name(
                format!("approval-card-{}", self.request.id).into(),
            ))
            .test_support()
            .role(Role::Group)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(border_color)
            .bg(theme.background)
            .overflow_hidden()
            .track_focus(&self.card_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(on_card_key_down)
            .child(self.render_header(&theme))
            .child(self.render_body(&theme))
            .children(actions)
    }
}
