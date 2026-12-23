//! The thinking effort choices shown beside the permission mode. The app maps them to
//! `providers::ThinkingEffort`, which decides what is sent.

/// How hard the model thinks. `Default` leaves the choice to the provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThinkingEffort {
    #[default]
    Default,
    Low,
    Medium,
    High,
}

impl ThinkingEffort {
    /// Every choice, in menu order.
    pub const ALL: [ThinkingEffort; 4] = [
        ThinkingEffort::Default,
        ThinkingEffort::Low,
        ThinkingEffort::Medium,
        ThinkingEffort::High,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Default => "The provider's own default. Nothing extra is sent.",
            Self::Low => "Think briefly. Faster and cheaper.",
            Self::Medium => "Balanced thinking time and cost.",
            Self::High => "Think longest. Slower and more expensive.",
        }
    }

    pub fn icon(self) -> gpui_kit::assets::IconName {
        use gpui_kit::assets::IconName as LucideIcon;
        match self {
            Self::Default => LucideIcon::CircleDashed,
            Self::Low => LucideIcon::Clock,
            Self::Medium => LucideIcon::Activity,
            Self::High => LucideIcon::Flame,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|item| *item == self).unwrap_or(0)
    }

    pub fn id_slug(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_first_and_labels_are_unique() {
        assert_eq!(ThinkingEffort::default(), ThinkingEffort::Default);
        assert_eq!(ThinkingEffort::ALL[0], ThinkingEffort::Default);
        let labels: Vec<_> = ThinkingEffort::ALL.iter().map(|e| e.label()).collect();
        assert_eq!(labels, ["Default", "Low", "Medium", "High"]);
        for (ix, effort) in ThinkingEffort::ALL.iter().enumerate() {
            assert_eq!(effort.index(), ix);
        }
    }
}
