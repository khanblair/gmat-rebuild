//! Fake command summaries for the summary panel window tests.

use engine_protocol::CommandSummaryFrame;

use crate::run_test_support::FakePlan;

/// The start entry, then the two propagations listed by the summary tests.
pub(crate) fn summary_frames_for(plan: FakePlan) -> Option<Vec<CommandSummaryFrame>> {
    if !matches!(plan, FakePlan::Summarized | FakePlan::SummarizedSecond) {
        return None;
    }
    let frame = |index, command_type: &str, summary: &str| CommandSummaryFrame {
        index,
        command_type: command_type.to_owned(),
        summary: summary.to_owned(),
        summary_truncated: false,
    };
    let first = if matches!(plan, FakePlan::SummarizedSecond) {
        "Sat.EarthMJ2000Eq.X = 7000 km"
    } else {
        "Sat.EarthMJ2000Eq.X = 6000 km"
    };
    Some(vec![
        frame(0, "BeginMissionSequence", "Mission start"),
        frame(1, "Propagate", first),
        frame(2, "Propagate", "Sat.EarthMJ2000Eq.X = 6100 km"),
    ])
}
