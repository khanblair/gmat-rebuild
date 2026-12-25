//! Permission approval card showing exact files, escaped text, diff, and risk class.
//! `approval_view` draws it.

use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    component::{ActiveTheme as _, v_flex},
    px,
};

use crate::{
    components::{
        agent_model::{
            ApprovalCardEvent, ApprovalDecision, ApprovalRequest, ApprovalState, DiffContent,
            RiskClass, UndoOffer, diff_too_large_reason,
        },
        approval_parts::{EscapedApprovalFields, escape_approval_fields},
        diff_view::DiffView,
    },
    tokens::RADIUS_DIALOG,
};

/// Renders one permission request and emits [`ApprovalCardEvent`] decisions.
///
/// The card never mutates its own approval state and never auto-focuses Allow.
pub struct ApprovalCard {
    pub(super) request: ApprovalRequest,
    pub(super) escaped: EscapedApprovalFields,
    pub(super) diff_view: Option<Entity<DiffView>>,
    card_focus: FocusHandle,
    pub(super) refuse_focus: FocusHandle,
    pub(super) allow_focus: FocusHandle,
    pub(super) session_focus: FocusHandle,
    stale_focus: Vec<FocusHandle>,
    pub(super) request_generation: u64,
    /// The undo offer of the edit this card allowed, with the id of its tool row.
    pub(super) undo: Option<(String, UndoOffer)>,
}

impl EventEmitter<ApprovalCardEvent> for ApprovalCard {}

/// Order of the buttons by Tab, inside the button row: Deny always comes before Allow.
const DENY_ORDER: isize = 1;
const ALLOW_ORDER: isize = 2;
const SESSION_ORDER: isize = 3;

/// A Tab stop at `order`. A handle passed to `track_focus` keeps its own tab-stop flag and
/// order, so both are set on the handle.
fn stop_at(order: isize, cx: &mut Context<ApprovalCard>) -> FocusHandle {
    cx.focus_handle().tab_index(order).tab_stop(true)
}

impl ApprovalCard {
    pub fn new(request: ApprovalRequest, cx: &mut Context<Self>) -> Self {
        let escaped = escape_approval_fields(&request);
        let diff_view = build_diff_view(&request, cx);
        Self {
            request,
            escaped,
            diff_view,
            card_focus: cx.focus_handle().tab_stop(true),
            refuse_focus: stop_at(DENY_ORDER, cx),
            allow_focus: stop_at(ALLOW_ORDER, cx),
            session_focus: stop_at(SESSION_ORDER, cx),
            stale_focus: Vec::new(),
            request_generation: 0,
            undo: None,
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
            let fresh_allow = stop_at(ALLOW_ORDER, cx);
            let fresh_session = stop_at(SESSION_ORDER, cx);
            self.stale_focus
                .push(std::mem::replace(&mut self.allow_focus, fresh_allow));
            self.stale_focus
                .push(std::mem::replace(&mut self.session_focus, fresh_session));
        }
        self.escaped = escape_approval_fields(&request);
        // The same change keeps its view, so the whole file stays open while the card redraws.
        if request.id != self.request.id || request.diff != self.request.diff {
            self.diff_view = build_diff_view(&request, cx);
        }
        self.request = request;
        cx.notify();
    }

    /// Offers "Undo edit" on an allowed card. `row_id` is the id of the edit's tool row.
    pub(super) fn set_undo(&mut self, undo: Option<(String, UndoOffer)>, cx: &mut Context<Self>) {
        self.undo = undo;
        cx.notify();
    }

    pub(super) fn emit_decision(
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

    /// Emits the undo request, only while the offer is still open.
    pub(super) fn request_undo(&mut self, cx: &mut Context<Self>) {
        let Some((row_id, offer)) = self.undo.as_ref() else {
            return;
        };
        if !offer.button_enabled() {
            return;
        }
        let event = ApprovalCardEvent::Undo {
            id: row_id.clone(),
            path: offer.path.clone(),
            after_digest: offer.after_digest.clone(),
        };
        cx.emit(event);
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
            Some(cx.new(|cx| {
                let mut view = DiffView::from_texts(prefix, before, after, cx);
                view.for_approval();
                view
            }))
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
        // A waiting card stands out from a decided one; external and forbidden say why.
        let border_color = match (self.request.state, self.request.risk) {
            (ApprovalState::Pending, RiskClass::Forbidden) => theme.danger,
            (ApprovalState::Pending, RiskClass::External) => theme.warning,
            (ApprovalState::Pending, _) => theme.input,
            _ => theme.border,
        };
        let on_card_key_down = cx.listener(Self::on_card_key_down);
        let label = format!(
            "{} approval, {}, {}",
            self.request.risk.label(),
            self.request.state.label(),
            self.escaped.action
        );
        let head = self.render_head(&theme);
        let sections = self.render_sections(&theme);
        let footer = self.render_footer(&theme, cx);

        v_flex()
            .id(ElementId::Name(
                format!("approval-card-{}", self.request.id).into(),
            ))
            .test_support()
            .role(Role::Group)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .rounded(px(RADIUS_DIALOG))
            .border_1()
            .border_color(border_color)
            .bg(theme.background)
            .overflow_hidden()
            .track_focus(&self.card_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(on_card_key_down)
            .child(head)
            .children(sections)
            .child(footer)
    }
}
