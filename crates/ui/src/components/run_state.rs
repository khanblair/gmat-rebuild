//! Plain run lifecycle state, button rules, and duration formatting for `RunToolbar`.

use std::time::Duration;

use gpui_kit::{Hsla, component::Theme};

use crate::components::output_model::RunOutcome;

/// Lifecycle phase of a mission run, independent of `app-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunPhase {
    Idle,
    Queued,
    Loading,
    Running,
    Paused,
    Stopping,
    Ended(RunOutcome),
}

impl RunPhase {
    /// Every distinct run phase, including each ended outcome.
    pub const ALL: &'static [Self] = &[
        Self::Idle,
        Self::Queued,
        Self::Loading,
        Self::Running,
        Self::Paused,
        Self::Stopping,
        Self::Ended(RunOutcome::Completed),
        Self::Ended(RunOutcome::Unverified),
        Self::Ended(RunOutcome::NotConverged),
        Self::Ended(RunOutcome::LoadError),
        Self::Ended(RunOutcome::RunError),
        Self::Ended(RunOutcome::Stopped),
    ];

    /// Plain-English label describing this phase.
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Queued => "Queued",
            Self::Loading => "Loading",
            Self::Running => "Running",
            Self::Paused => "Paused",
            Self::Stopping => "Stopping",
            Self::Ended(outcome) => outcome.label(),
        }
    }

    /// Theme color representing this phase. Only `Ended(Completed)` uses `success`.
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Idle | Self::Stopping => theme.muted_foreground,
            Self::Queued | Self::Loading | Self::Running | Self::Paused => theme.primary,
            Self::Ended(outcome) => outcome.color(theme),
        }
    }

    /// Returns true while a run is queued, loading, running, paused, or stopping.
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle | Self::Ended(_))
    }

    /// Returns true when the status indicator shows a spinner.
    pub fn shows_spinner(self) -> bool {
        matches!(self, Self::Loading | Self::Running | Self::Stopping)
    }

    /// Returns true when the pause/resume control acts as Resume.
    pub fn is_paused(self) -> bool {
        matches!(self, Self::Paused)
    }

    /// Button enablement rules and disabled reasons for this phase.
    pub fn controls(self) -> RunControls {
        match self {
            Self::Idle => RunControls {
                run: ButtonRule::enabled("Run"),
                pause_or_resume: ButtonRule::disabled("Pause", "No run is active."),
                stop: ButtonRule::disabled("Stop", "No run is active."),
            },
            Self::Queued => RunControls {
                run: ButtonRule::disabled("Run", "A run is already queued."),
                pause_or_resume: ButtonRule::disabled("Pause", "Wait until the run starts."),
                stop: ButtonRule::enabled("Stop"),
            },
            Self::Loading => RunControls {
                run: ButtonRule::disabled("Run", "A run is currently loading."),
                pause_or_resume: ButtonRule::disabled("Pause", "Wait until loading finishes."),
                stop: ButtonRule::enabled("Stop"),
            },
            Self::Running => RunControls {
                run: ButtonRule::disabled("Run", "Wait for the current run to finish."),
                pause_or_resume: ButtonRule::enabled("Pause"),
                stop: ButtonRule::enabled("Stop"),
            },
            Self::Paused => RunControls {
                run: ButtonRule::disabled("Run", "Resume or stop the paused run first."),
                pause_or_resume: ButtonRule::enabled("Resume"),
                stop: ButtonRule::enabled("Stop"),
            },
            Self::Stopping => RunControls {
                run: ButtonRule::disabled("Run", "Wait until the run stops."),
                pause_or_resume: ButtonRule::disabled("Pause", "The run is stopping."),
                stop: ButtonRule::disabled("Stop", "The run is already stopping."),
            },
            Self::Ended(_) => RunControls {
                run: ButtonRule::enabled("Run"),
                pause_or_resume: ButtonRule::disabled("Pause", "The run has ended."),
                stop: ButtonRule::disabled("Stop", "The run has ended."),
            },
        }
    }
}

/// Enablement, label, and optional disabled reason for one toolbar button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonRule {
    pub enabled: bool,
    pub label: &'static str,
    pub disabled_reason: Option<&'static str>,
}

impl ButtonRule {
    const fn enabled(label: &'static str) -> Self {
        Self {
            enabled: true,
            label,
            disabled_reason: None,
        }
    }

    const fn disabled(label: &'static str, reason: &'static str) -> Self {
        Self {
            enabled: false,
            label,
            disabled_reason: Some(reason),
        }
    }

    /// Tooltip explaining either the action or why it is disabled.
    pub fn tooltip(self, enabled_tooltip: &'static str) -> &'static str {
        if self.enabled {
            enabled_tooltip
        } else {
            self.disabled_reason.unwrap_or(enabled_tooltip)
        }
    }

    /// Accessibility label including the disabled reason when unavailable.
    pub fn accessibility_label(self) -> String {
        match (self.enabled, self.disabled_reason) {
            (true, _) => self.label.to_owned(),
            (false, Some(reason)) => format!("{} (disabled): {reason}", self.label),
            (false, None) => format!("{} (disabled)", self.label),
        }
    }
}

/// Combined button rules for a run phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunControls {
    pub run: ButtonRule,
    pub pause_or_resume: ButtonRule,
    pub stop: ButtonRule,
}

/// Full run status displayed in `RunToolbar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunStatus {
    pub phase: RunPhase,
    pub detail: Option<String>,
    pub duration: Option<Duration>,
    /// Optional reason why starting a new run is currently blocked (for example,
    /// no mission open or missing engine setting). Overrides the Run button rule.
    pub run_blocked_reason: Option<String>,
}

impl Default for RunStatus {
    fn default() -> Self {
        Self::idle()
    }
}

impl RunStatus {
    pub fn idle() -> Self {
        Self::new(RunPhase::Idle)
    }

    pub fn new(phase: RunPhase) -> Self {
        Self {
            phase,
            detail: None,
            duration: None,
            run_blocked_reason: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn with_duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    pub fn with_run_blocked(mut self, reason: impl Into<String>) -> Self {
        self.run_blocked_reason = Some(reason.into());
        self
    }

    /// Returns trimmed block reason when Run must stay disabled, or `None`.
    pub fn cleaned_run_blocked_reason(&self) -> Option<&str> {
        self.run_blocked_reason
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }

    /// Returns trimmed detail text, or `None` when absent or blank.
    pub fn cleaned_detail(&self) -> Option<&str> {
        self.detail
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }

    /// Returns the formatted duration with units, when present.
    pub fn formatted_duration(&self) -> Option<String> {
        self.duration.map(format_duration)
    }

    /// Plain-English status summary for assistive tools.
    pub fn status_accessibility_label(&self) -> String {
        match self.formatted_duration() {
            Some(dur) => format!("{}, {dur}", self.phase.label()),
            None => self.phase.label().to_owned(),
        }
    }
}

/// Formats a run duration with explicit units using integer math.
pub fn format_duration(duration: Duration) -> String {
    let total_secs = duration.as_secs();
    if total_secs < 60 {
        let tenths = duration.subsec_millis() / 100;
        format!("{total_secs}.{tenths} s")
    } else if total_secs < 3600 {
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        format!("{mins} m {secs:02} s")
    } else {
        let hours = total_secs / 3600;
        let mins = (total_secs % 3600) / 60;
        let secs = total_secs % 60;
        format!("{hours} h {mins:02} m {secs:02} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected_controls(phase: RunPhase) -> (bool, bool, &'static str, bool) {
        match phase {
            RunPhase::Idle | RunPhase::Ended(_) => (true, false, "Pause", false),
            RunPhase::Queued | RunPhase::Loading => (false, false, "Pause", true),
            RunPhase::Running => (false, true, "Pause", true),
            RunPhase::Paused => (false, true, "Resume", true),
            RunPhase::Stopping => (false, false, "Pause", false),
        }
    }

    fn assert_rule_reason(phase: RunPhase, rule: ButtonRule) {
        if rule.enabled {
            assert!(
                rule.disabled_reason.is_none(),
                "enabled button must not carry disabled reason for {phase:?}"
            );
            assert_eq!(rule.accessibility_label(), rule.label);
            return;
        }
        let reason = rule
            .disabled_reason
            .expect("disabled button must explain why");
        assert!(!reason.trim().is_empty());
        assert!(rule.accessibility_label().contains(reason));
        assert_eq!(rule.tooltip("fallback"), reason);
    }

    #[test]
    fn every_phase_has_exact_button_rules_and_reasons() {
        for &phase in RunPhase::ALL {
            let (run_on, pause_on, pause_label, stop_on) = expected_controls(phase);
            let controls = phase.controls();

            assert!(!phase.label().is_empty(), "{phase:?} must have a label");
            assert_eq!(controls.run.enabled, run_on, "run for {phase:?}");
            assert_eq!(
                controls.pause_or_resume.enabled, pause_on,
                "pause/resume for {phase:?}"
            );
            assert_eq!(
                controls.pause_or_resume.label, pause_label,
                "pause/resume label for {phase:?}"
            );
            assert_eq!(controls.stop.enabled, stop_on, "stop for {phase:?}");

            for rule in [controls.run, controls.pause_or_resume, controls.stop] {
                assert_rule_reason(phase, rule);
            }
        }
    }

    #[test]
    fn ended_phase_matches_outcome_label_and_success_flag() {
        for &outcome in RunOutcome::ALL {
            let phase = RunPhase::Ended(outcome);
            assert_eq!(phase.label(), outcome.label());
            assert!(!phase.is_active());
            assert!(!phase.shows_spinner());
            if outcome == RunOutcome::Completed {
                assert!(outcome.is_success());
            } else {
                assert!(!outcome.is_success());
            }
        }
    }

    #[test]
    fn format_duration_includes_units_at_all_scales() {
        assert_eq!(format_duration(Duration::from_millis(0)), "0.0 s");
        assert_eq!(format_duration(Duration::from_millis(450)), "0.4 s");
        assert_eq!(format_duration(Duration::from_millis(59_999)), "59.9 s");
        assert_eq!(format_duration(Duration::from_secs(60)), "1 m 00 s");
        assert_eq!(format_duration(Duration::from_secs(125)), "2 m 05 s");
        assert_eq!(format_duration(Duration::from_secs(3661)), "1 h 01 m 01 s");
    }

    #[test]
    fn cleaned_detail_trims_and_drops_blank_text() {
        let blank = RunStatus::new(RunPhase::Running).with_detail("   \n ");
        assert_eq!(blank.cleaned_detail(), None);

        let present = RunStatus::new(RunPhase::Ended(RunOutcome::NotConverged))
            .with_detail("  DC1 off by 120 km  ");
        assert_eq!(present.cleaned_detail(), Some("DC1 off by 120 km"));
    }
}
