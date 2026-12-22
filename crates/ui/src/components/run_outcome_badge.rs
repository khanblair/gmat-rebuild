//! Outcome badge pairing a Lucide icon, plain-English word, and optional detail.

use std::time::Duration;

use gpui_kit::{
    ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};

use crate::{
    components::{
        output_model::RunOutcome, run_state::format_duration, safe_text::escape_visible_text,
    },
    tokens::{ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, TYPE_LABEL_SIZE},
};

/// Displays a run outcome with an icon and word so meaning never relies on color alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcomeBadge {
    id: ElementId,
    outcome: RunOutcome,
    detail: Option<String>,
    duration: Option<Duration>,
}

impl RunOutcomeBadge {
    /// Creates a badge for `outcome`. Only [`RunOutcome::Completed`] uses success styling.
    pub fn new(outcome: RunOutcome) -> Self {
        Self {
            id: ElementId::Name("run-outcome-badge".into()),
            outcome,
            detail: None,
            duration: None,
        }
    }

    /// Sets the element ID used for testing and inspection.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Attaches an optional detail line rendered below the badge with wrapping.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        let trimmed = detail.into();
        let cleaned = trimmed.trim();
        self.detail = (!cleaned.is_empty()).then(|| escape_visible_text(cleaned).text);
        self
    }

    /// Attaches an optional run duration shown beside the outcome word.
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Returns the icon paired with this outcome.
    pub fn icon(&self) -> gpui_kit::assets::IconName {
        self.outcome.icon()
    }

    /// Returns the plain-English word for this outcome.
    pub fn label(&self) -> &'static str {
        self.outcome.label()
    }

    /// Returns the full accessible description including duration and detail when set.
    pub fn accessibility_label(&self) -> String {
        let mut parts = vec![self.outcome.label().to_owned()];
        if let Some(dur) = self.duration {
            parts.push(format_duration(dur));
        }
        if let Some(detail) = &self.detail {
            parts.push(detail.clone());
        }
        parts.join(", ")
    }

    /// Renders the badge using tokens from `theme`.
    pub fn render(self, theme: &Theme) -> impl IntoElement {
        let color = self.outcome.color(theme);
        let aria = self.accessibility_label();
        let pill = self.render_pill(color, theme);

        if let Some(detail) = self.detail {
            v_flex()
                .id(self.id)
                .test_support()
                .role(Role::Status)
                .aria_label(aria)
                .w_full()
                .min_w_0()
                .items_start()
                .gap(px(SPACE_1))
                .child(pill)
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(TYPE_LABEL_SIZE))
                        .text_color(color)
                        .child(detail),
                )
                .into_any_element()
        } else {
            div()
                .id(self.id)
                .test_support()
                .role(Role::Status)
                .aria_label(aria)
                .flex_shrink_0()
                .child(pill)
                .into_any_element()
        }
    }

    fn render_pill(&self, color: gpui_kit::Hsla, theme: &Theme) -> impl IntoElement + use<> {
        let pill = h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(SPACE_1))
            .px(px(SPACE_2))
            .py(px(SPACE_1))
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(color)
            .bg(theme.background)
            .child(
                Icon::new(self.outcome.icon())
                    .with_size(px(ICON_SMALL))
                    .text_color(color),
            )
            .child(
                div()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .child(self.outcome.label()),
            );

        if let Some(dur) = self.duration {
            pill.child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(format_duration(dur)),
            )
        } else {
            pill
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::assets::IconName as LucideIcon;

    use super::*;

    #[test]
    fn badge_pairs_unique_non_success_icons_and_words_for_every_outcome() {
        let expected = [
            (RunOutcome::Completed, "Completed", LucideIcon::CircleCheck),
            (
                RunOutcome::Unverified,
                "Unverified",
                LucideIcon::CircleQuestionMark,
            ),
            (
                RunOutcome::NotConverged,
                "Not converged",
                LucideIcon::TriangleAlert,
            ),
            (RunOutcome::LoadError, "Load error", LucideIcon::CircleX),
            (RunOutcome::RunError, "Run error", LucideIcon::CircleX),
            (RunOutcome::Stopped, "Stopped", LucideIcon::Square),
        ];

        for (outcome, word, icon) in expected {
            let badge = RunOutcomeBadge::new(outcome);
            assert_eq!(badge.label(), word);
            assert_eq!(badge.icon(), icon);
            assert_eq!(badge.accessibility_label(), word);
            if outcome != RunOutcome::Completed {
                assert!(!outcome.is_success());
                assert_ne!(badge.icon(), LucideIcon::CircleCheck);
            }
        }
    }

    #[test]
    fn badge_includes_duration_and_escaped_detail_in_accessibility_label() {
        let badge = RunOutcomeBadge::new(RunOutcome::NotConverged)
            .duration(Duration::from_millis(4200))
            .detail("DC1 off by 120 km\u{202E}");
        assert_eq!(
            badge.accessibility_label(),
            "Not converged, 4.2 s, DC1 off by 120 km\\u{202E}"
        );
    }

    #[test]
    fn badge_drops_blank_detail() {
        let badge = RunOutcomeBadge::new(RunOutcome::Stopped).detail("   ");
        assert_eq!(badge.detail, None);
        assert_eq!(badge.accessibility_label(), "Stopped");
    }
}
