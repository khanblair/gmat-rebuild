//! Mission sequence: the commands of a loaded script in mission-tree order, read without running the mission.
//!
//! The app sends the `sequence` control action (`{"action":"sequence"}`). The host
//! answers with one `sequence` part per command (in order, each branch command before
//! its children), then `sequence-end` and `end`. A bad request gets one `error` part
//! and no `end`.

use serde::{Deserialize, Serialize};

/// One part of a `sequence` answer, tagged by `kind` on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SequenceFrame {
    /// One command of the sequence.
    Command(SequenceCommandFrame),
    /// Last part before `end`: the command count and the truncation flags.
    SequenceEnd(SequenceEndFrame),
    /// The request failed. No `end` follows.
    Error(SequenceErrorFrame),
}

/// One command of the mission sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceCommandFrame {
    /// Position in the answer, counted in mission-tree order. The first command is 0.
    pub index: usize,
    /// Index of the branch command this command sits under; None at the top level.
    pub parent: Option<usize>,
    /// Branch level: 0 at the top level.
    pub depth: usize,
    /// GMAT command type, for example `Propagate` or `While`.
    #[serde(rename = "type")]
    pub command_type: String,
    /// The name GMAT's mission tree shows for the command.
    pub name: String,
    /// The command's own script text, as GMAT writes it.
    pub script: String,
    /// True when the host cut the script text at its byte cap.
    pub script_truncated: bool,
    /// True when the command has children that the host did not read (beyond the depth cap).
    pub children_truncated: bool,
    /// True when the command is a branch that has child commands.
    pub has_children: bool,
}

/// Closing part of a `sequence` answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceEndFrame {
    /// Commands the host read, sent or not. Nodes below the depth cap are not read.
    pub commands: usize,
    /// True when the host sent only the first 1,000 commands.
    pub commands_truncated: bool,
    /// True when some branch was not read because it was deeper than the cap.
    pub depth_truncated: bool,
}

/// Reason a sequence request failed. The text comes from GMAT or from the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequenceErrorFrame {
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_is_the_plain_action() {
        let text = serde_json::to_string(&crate::ControlAction::Sequence).unwrap();
        assert_eq!(text, "{\"action\":\"sequence\"}");
    }

    #[test]
    fn command_part_round_trips_with_wire_names() {
        let frame = SequenceFrame::Command(SequenceCommandFrame {
            index: 2,
            parent: Some(1),
            depth: 1,
            command_type: "Propagate".to_owned(),
            name: "Prop1".to_owned(),
            script: "Propagate Prop(Sat);".to_owned(),
            script_truncated: false,
            children_truncated: false,
            has_children: false,
        });
        let text = serde_json::to_string(&frame).unwrap();
        assert!(text.starts_with("{\"kind\":\"command\""), "{text}");
        assert!(text.contains("\"type\":\"Propagate\""), "{text}");
        assert!(text.contains("\"parent\":1"), "{text}");
        let back: SequenceFrame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, frame);
    }

    #[test]
    fn top_level_command_has_null_parent() {
        let text = "{\"kind\":\"command\",\"index\":0,\"parent\":null,\"depth\":0,\
                    \"type\":\"NoOp\",\"name\":\"\",\"script\":\"\",\
                    \"script_truncated\":false,\"has_children\":false,\"children_truncated\":false}";
        let frame: SequenceFrame = serde_json::from_str(text).unwrap();
        let SequenceFrame::Command(command) = frame else {
            panic!("not a command part");
        };
        assert_eq!(command.parent, None);
    }

    #[test]
    fn end_and_error_parts_use_kind_tags() {
        let end = SequenceFrame::SequenceEnd(SequenceEndFrame {
            commands: 4,
            commands_truncated: false,
            depth_truncated: true,
        });
        let text = serde_json::to_string(&end).unwrap();
        assert!(text.starts_with("{\"kind\":\"sequence-end\""), "{text}");
        let error = SequenceFrame::Error(SequenceErrorFrame {
            message: "Sequence request is malformed.".to_owned(),
        });
        let text = serde_json::to_string(&error).unwrap();
        assert!(text.starts_with("{\"kind\":\"error\""), "{text}");
        let back: SequenceFrame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, error);
    }
}
