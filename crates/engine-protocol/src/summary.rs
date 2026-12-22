//! Command summaries: the spacecraft state after each mission command, read from a finished run.
//!
//! The app sends a `summary` control payload. The host answers with one `summary`
//! part per command, then a `summary-end` part and `end`. A bad request, or a request
//! made before a run has finished, gets one `error` part and no `end`.

use serde::{Deserialize, Serialize};

/// Control payload asking for command summaries in one coordinate system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandSummaryRequest {
    /// Name of a coordinate system the run defined, for example `EarthMJ2000Eq`.
    pub coordinate_system: String,
    /// Position in the mission sequence. None asks for every command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<usize>,
}

/// Wire form of a `summary` control payload. The action name is fixed.
#[derive(Serialize)]
struct SummaryActionWire<'a> {
    action: &'static str,
    #[serde(flatten)]
    request: &'a CommandSummaryRequest,
}

impl CommandSummaryRequest {
    /// Returns the JSON control payload for this request.
    pub fn to_json(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&SummaryActionWire {
            action: "summary",
            request: self,
        })
    }
}

/// One part of a `summary` answer, tagged by `kind` on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SummaryFrame {
    /// The summary of one mission command.
    Command(CommandSummaryFrame),
    /// Last part before `end`: how many commands the sequence has and whether the list was cut.
    SummaryEnd(SummaryEndFrame),
    /// The request failed. No `end` follows; the host stays usable.
    Error(SummaryErrorFrame),
}

/// Summary text for one command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSummaryFrame {
    /// Position in the mission sequence. The first command is 0.
    pub index: usize,
    /// GMAT command type, for example `Propagate`.
    #[serde(rename = "type")]
    pub command_type: String,
    /// GMAT's own summary text for the command, in the requested coordinate system.
    pub summary: String,
    /// True when the host cut the text at its byte cap.
    pub summary_truncated: bool,
}

/// Closing part of a `summary` answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryEndFrame {
    /// Commands in the mission sequence, whether or not all were sent.
    pub commands: usize,
    /// True when the host stopped sending commands at its cap of 1,000.
    pub commands_truncated: bool,
}

/// Reason a summary request failed. The text comes from GMAT or from the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryErrorFrame {
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_without_command_is_the_plain_action() {
        let request = CommandSummaryRequest {
            coordinate_system: "EarthMJ2000Eq".to_owned(),
            command: None,
        };
        let text = String::from_utf8(request.to_json().unwrap()).unwrap();
        assert_eq!(
            text,
            "{\"action\":\"summary\",\"coordinate_system\":\"EarthMJ2000Eq\"}"
        );
    }

    #[test]
    fn request_with_command_names_the_position() {
        let request = CommandSummaryRequest {
            coordinate_system: "EarthMJ2000Eq".to_owned(),
            command: Some(3),
        };
        let text = String::from_utf8(request.to_json().unwrap()).unwrap();
        assert!(text.contains("\"command\":3"), "{text}");
        assert!(text.starts_with("{\"action\":\"summary\""), "{text}");
    }

    #[test]
    fn command_part_round_trips_with_wire_names() {
        let frame = SummaryFrame::Command(CommandSummaryFrame {
            index: 1,
            command_type: "Propagate".to_owned(),
            summary: "X  =   1.0 km".to_owned(),
            summary_truncated: false,
        });
        let text = serde_json::to_string(&frame).unwrap();
        assert!(text.starts_with("{\"kind\":\"command\""), "{text}");
        assert!(text.contains("\"type\":\"Propagate\""), "{text}");
        let back: SummaryFrame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, frame);
    }

    #[test]
    fn end_and_error_parts_use_kind_tags() {
        let end = SummaryFrame::SummaryEnd(SummaryEndFrame {
            commands: 5,
            commands_truncated: false,
        });
        let text = serde_json::to_string(&end).unwrap();
        assert!(text.starts_with("{\"kind\":\"summary-end\""), "{text}");
        let error = SummaryFrame::Error(SummaryErrorFrame {
            message: "No finished run to summarize.".to_owned(),
        });
        let text = serde_json::to_string(&error).unwrap();
        assert!(text.starts_with("{\"kind\":\"error\""), "{text}");
        let back: SummaryFrame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, error);
    }
}
