//! Layout, spacing, typography, radius, and motion tokens from `docs/ui-tokens.md`.

use std::time::Duration;

// Spacing scale (`space-1` to `space-7`).
pub const SPACE_1: f32 = 2.0;
pub const SPACE_2: f32 = 4.0;
pub const SPACE_3: f32 = 8.0;
pub const SPACE_4: f32 = 12.0;
pub const SPACE_5: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;
pub const SPACE_7: f32 = 32.0;

// Typography sizes (px).
pub const TYPE_LABEL_SIZE: f32 = 11.0;
pub const TYPE_LABEL_LINE: f32 = 16.0;
pub const TYPE_DENSE_SIZE: f32 = 12.0;
pub const TYPE_DENSE_LINE: f32 = 16.0;
pub const TYPE_BODY_SIZE: f32 = 13.0;
pub const TYPE_BODY_LINE: f32 = 20.0;
pub const TYPE_CODE_SIZE: f32 = 13.0;
pub const TYPE_CODE_LINE: f32 = 20.0;
pub const TYPE_TITLE_SIZE: f32 = 15.0;
pub const TYPE_TITLE_LINE: f32 = 20.0;
pub const TYPE_HEAD_SIZE: f32 = 20.0;
pub const TYPE_HEAD_LINE: f32 = 28.0;

// Radii (px).
pub const RADIUS_NONE: f32 = 0.0;
pub const RADIUS_CONTROL: f32 = 6.0;
pub const RADIUS_CARD: f32 = 10.0;
pub const RADIUS_OVERLAY: f32 = 10.0;
pub const RADIUS_COMPOSER: f32 = 14.0;
/// Dialogs, approval cards and plan cards.
pub const RADIUS_DIALOG: f32 = 14.0;

// Fixed component sizes (px).
pub const ROW_HEIGHT: f32 = 26.0;
pub const CONTROL_HEIGHT: f32 = 28.0;
pub const TOOLBAR_HEIGHT: f32 = 48.0;
pub const PANEL_HEADER_HEIGHT: f32 = 36.0;
pub const TAB_HEIGHT: f32 = 30.0;
/// Height of the row that holds the document tabs.
pub const TAB_STRIP_HEIGHT: f32 = 40.0;
/// The bar under the tabs that names a document and holds its buttons.
pub const DOC_BAR_HEIGHT: f32 = 40.0;
pub const AGENT_HEADER_HEIGHT: f32 = 44.0;
pub const MESSAGES_HEADER_HEIGHT: f32 = 38.0;
/// Space between the rounded panels. The resize handles sit in it.
pub const PANEL_GAP: f32 = 8.0;
pub const STATUS_BAR_HEIGHT: f32 = 28.0;
pub const MIN_TARGET_SIZE: f32 = 24.0;

// Icon sizes (px).
pub const ICON_SMALL: f32 = 14.0;
pub const ICON_MEDIUM: f32 = 16.0;
pub const ICON_LARGE: f32 = 20.0;

// Focus ring width (px).
pub const FOCUS_RING_WIDTH: f32 = 2.0;

// Motion durations.
pub const MOTION_FAST: Duration = Duration::from_millis(100);
pub const MOTION_MEDIUM: Duration = Duration::from_millis(150);
pub const MOTION_SLOW: Duration = Duration::from_millis(200);

// Window dimensions and panel size defaults/bounds (px).
pub const WINDOW_MIN_WIDTH: f32 = 960.0;
pub const WINDOW_MIN_HEIGHT: f32 = 640.0;
pub const WINDOW_DEFAULT_WIDTH: f32 = 1280.0;
pub const WINDOW_DEFAULT_HEIGHT: f32 = 800.0;

pub const LEFT_PANEL_DEFAULT_WIDTH: f32 = 252.0;
pub const LEFT_PANEL_MIN_WIDTH: f32 = 200.0;
pub const LEFT_PANEL_MAX_WIDTH: f32 = 400.0;

pub const AGENT_PANEL_DEFAULT_WIDTH: f32 = 384.0;
pub const AGENT_PANEL_MIN_WIDTH: f32 = 320.0;
pub const AGENT_PANEL_MAX_WIDTH: f32 = 560.0;

pub const MESSAGES_PANEL_DEFAULT_HEIGHT: f32 = 214.0;
pub const MESSAGES_PANEL_MIN_HEIGHT: f32 = 120.0;
pub const MESSAGES_PANEL_MAX_HEIGHT: f32 = 480.0;

// Window tier thresholds (px).
pub const TIER_REGULAR_MIN_WIDTH: f32 = 1100.0;
pub const TIER_WIDE_MIN_WIDTH: f32 = 1600.0;

/// Layout tier derived from the window width in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowTier {
    /// Under 1100 px: one side panel at a time; agent opens over the editor.
    Compact,
    /// 1100 to 1599 px: left trees, center work, agent panel.
    Regular,
    /// 1600 px and up: regular layout plus script and plot side by side.
    Wide,
}

impl WindowTier {
    /// Maps a window width in logical pixels to its layout tier.
    pub fn from_width(width_px: f32) -> Self {
        if width_px >= TIER_WIDE_MIN_WIDTH {
            Self::Wide
        } else if width_px >= TIER_REGULAR_MIN_WIDTH {
            Self::Regular
        } else {
            Self::Compact
        }
    }

    /// Plain-English label for status display and accessibility.
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Regular => "Regular",
            Self::Wide => "Wide",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_width_maps_to_expected_tier() {
        assert_eq!(WindowTier::from_width(0.0), WindowTier::Compact);
        assert_eq!(WindowTier::from_width(-100.0), WindowTier::Compact);
        assert_eq!(WindowTier::from_width(f32::NAN), WindowTier::Compact);
        assert_eq!(WindowTier::from_width(960.0), WindowTier::Compact);
        assert_eq!(WindowTier::from_width(1099.9), WindowTier::Compact);
        assert_eq!(WindowTier::from_width(1100.0), WindowTier::Regular);
        assert_eq!(WindowTier::from_width(1280.0), WindowTier::Regular);
        assert_eq!(WindowTier::from_width(1599.9), WindowTier::Regular);
        assert_eq!(WindowTier::from_width(1600.0), WindowTier::Wide);
        assert_eq!(WindowTier::from_width(2560.0), WindowTier::Wide);
    }

    #[test]
    fn panel_defaults_sit_within_bounds() {
        const {
            assert!(LEFT_PANEL_MIN_WIDTH <= LEFT_PANEL_DEFAULT_WIDTH);
            assert!(LEFT_PANEL_DEFAULT_WIDTH <= LEFT_PANEL_MAX_WIDTH);
            assert!(AGENT_PANEL_MIN_WIDTH <= AGENT_PANEL_DEFAULT_WIDTH);
            assert!(AGENT_PANEL_DEFAULT_WIDTH <= AGENT_PANEL_MAX_WIDTH);
            assert!(MESSAGES_PANEL_MIN_HEIGHT <= MESSAGES_PANEL_DEFAULT_HEIGHT);
            assert!(MESSAGES_PANEL_DEFAULT_HEIGHT <= MESSAGES_PANEL_MAX_HEIGHT);
        }
    }
}
