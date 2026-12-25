//! Plan card: the agent's plan, with "Approve plan" and "Keep planning" buttons.
//!
//! The card never approves on its own. "Keep planning" comes first in tab order, so focus
//! reaches it before "Approve plan", and nothing takes focus when the card appears. Enter and
//! Space act through the buttons only, once.

use gpui_kit::{
    Context, ElementId, EventEmitter, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    Window,
    component::{
        ActiveTheme as _, Disableable as _, Theme, button::ButtonVariants as _, h_flex, v_flex,
    },
    div, px,
};

use crate::{
    components::plan_model::{PlanCardEvent, PlanRequest},
    kit::btn,
    tokens::{
        RADIUS_CONTROL, RADIUS_DIALOG, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_BODY_SIZE,
        TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Side padding of the card.
const CARD_PAD_X: f32 = 14.0;
/// Order of the buttons by Tab, inside the button row: keeping comes before approving.
const KEEP_ORDER: isize = 1;
const APPROVE_ORDER: isize = 2;

/// Renders one plan and emits [`PlanCardEvent`] when the user picks a button.
pub struct PlanCard {
    request: PlanRequest,
    card_focus: FocusHandle,
    keep_focus: FocusHandle,
    approve_focus: FocusHandle,
}

impl EventEmitter<PlanCardEvent> for PlanCard {}

impl PlanCard {
    pub fn new(request: PlanRequest, cx: &mut Context<Self>) -> Self {
        Self {
            request,
            // A handle passed to `track_focus` keeps its own tab-stop flag and order, so both
            // are set on each handle here.
            card_focus: cx.focus_handle().tab_stop(true),
            keep_focus: cx.focus_handle().tab_index(KEEP_ORDER).tab_stop(true),
            approve_focus: cx.focus_handle().tab_index(APPROVE_ORDER).tab_stop(true),
        }
    }

    pub fn request(&self) -> &PlanRequest {
        &self.request
    }

    pub fn card_focus(&self) -> &FocusHandle {
        &self.card_focus
    }

    pub fn keep_focus(&self) -> &FocusHandle {
        &self.keep_focus
    }

    pub fn approve_focus(&self) -> &FocusHandle {
        &self.approve_focus
    }

    /// Emits the user's choice, but only while the card is open.
    fn answer(&mut self, approve: bool, cx: &mut Context<Self>) {
        if !self.request.status.is_open() {
            return;
        }
        let id = self.request.id.clone();
        let event = if approve {
            PlanCardEvent::Approve { id }
        } else {
            PlanCardEvent::KeepPlanning { id }
        };
        cx.emit(event);
    }

    /// What approving does, then the two buttons.
    fn render_actions(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = self.request.id.clone();
        let open = self.request.status.is_open();
        let approve = btn(
            ElementId::Name(format!("plan-approve-{id}").into()),
            "Approve plan",
        )
        .primary()
        .track_focus(&self.approve_focus)
        .tab_stop(true)
        .disabled(!open)
        .on_click(cx.listener(|this, _, _, cx| this.answer(true, cx)));
        let keep = btn(
            ElementId::Name(format!("plan-keep-{id}").into()),
            "Keep planning",
        )
        .outline()
        .track_focus(&self.keep_focus)
        .tab_stop(true)
        .disabled(!open)
        .on_click(cx.listener(|this, _, _, cx| this.answer(false, cx)));

        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_3))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(
                        "Nothing changes until you approve. Approving switches the mode to Ask.",
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SPACE_3))
                    .tab_group()
                    .child(approve)
                    .child(keep),
            )
    }

    /// "Plan" and where the card stands.
    fn render_heading(&self, theme: &Theme) -> impl IntoElement + use<> {
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_3))
            .child(
                div()
                    .text_size(px(TYPE_BODY_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Plan"),
            )
            .child(
                div()
                    .px(px(SPACE_2 + SPACE_1))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(theme.border)
                    .text_size(px(TYPE_LABEL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(self.request.status.label()),
            )
    }

    /// The plan is plain text. Each non-empty line is one numbered step.
    fn render_steps(&self, theme: &Theme) -> impl IntoElement + use<> {
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_BODY_SIZE))
            .children(
                self.request
                    .text
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                    .scan(0, |step, line| {
                        // A line that brings its own marker is shown as written.
                        let number = (!has_own_marker(line)).then(|| {
                            *step += 1;
                            *step
                        });
                        Some(plan_step(number, line, theme))
                    }),
            )
    }
}

/// Whether a plan line starts with its own list marker: `1.`, `1)`, `-` or `*`.
fn has_own_marker(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with("- ") || line.starts_with("* ") {
        return true;
    }
    let rest = line.trim_start_matches(|ch: char| ch.is_ascii_digit());
    rest.len() < line.len() && (rest.starts_with(". ") || rest.starts_with(") "))
}

/// One step of the plan: its number in a fixed column, then the text, which wraps.
fn plan_step(number: Option<usize>, text: &str, theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_2))
        .children(number.map(|number| {
            div()
                .flex_shrink_0()
                .text_color(theme.muted_foreground)
                .child(format!("{number}."))
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .child(text.to_owned()),
        )
}

impl Render for PlanCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let id = self.request.id.clone();
        let actions = self
            .request
            .status
            .is_open()
            .then(|| self.render_actions(&theme, cx));
        let border = if self.request.status.is_open() {
            theme.input
        } else {
            theme.border
        };

        v_flex()
            .id(ElementId::Name(format!("plan-card-{id}").into()))
            .test_support()
            .role(Role::Group)
            .aria_label(format!("Plan, {}", self.request.status.label()))
            .w_full()
            .min_w_0()
            .px(px(CARD_PAD_X))
            .py(px(SPACE_4))
            .gap(px(SPACE_3))
            .rounded(px(RADIUS_DIALOG))
            .border_1()
            .border_color(border)
            .bg(theme.background)
            .overflow_hidden()
            .track_focus(&self.card_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .child(self.render_heading(&theme))
            .child(self.render_steps(&theme))
            .children(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::has_own_marker;

    #[test]
    fn a_line_with_its_own_marker_is_not_numbered_again() {
        for line in ["1. Raise apogee", " 12) Burn", "- Check", "* Run"] {
            assert!(has_own_marker(line), "{line}");
        }
        for line in [
            "Raise apogee",
            "2 burns are needed",
            "-0.5 km/s",
            "1.5 orbits",
        ] {
            assert!(!has_own_marker(line), "{line}");
        }
    }
}
