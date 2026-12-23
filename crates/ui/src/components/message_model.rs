//! Plain data model, sorting, filtering, escaping, and row flattening for `MessageList`.

use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};

use crate::{
    components::safe_text::{escape_layout_text, escape_visible_text, layout_rows},
    tokens::{SPACE_1, TYPE_DENSE_LINE},
};

/// Conservative column wrap limit that fits within both 960 px compact and
/// 1280 px regular Messages panels without horizontal overflow.
pub const MESSAGE_WRAP_COLS: usize = 64;

pub(crate) const RUN_HEADER_HEIGHT: f32 = 28.0;
/// Vertical space around a message row: its 2 px focus border on the top and
/// bottom. The row has no other vertical padding, so a one-line row is 20 px.
pub(crate) const MESSAGE_ROW_VERT_PAD: f32 = SPACE_1 * 2.0;

/// Severity level for an engine message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MessageLevel {
    Error,
    Warning,
    Info,
}

impl MessageLevel {
    pub const ALL: &'static [Self] = &[Self::Error, Self::Warning, Self::Info];

    /// Sort priority inside a run: errors first, then warnings, then info.
    pub fn sort_rank(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
            Self::Info => 2,
        }
    }

    /// Plain-English label shown beside the icon.
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Info => "Info",
        }
    }

    /// Lucide icon paired with the label so meaning never relies on color alone.
    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Error => LucideIcon::CircleX,
            Self::Warning => LucideIcon::TriangleAlert,
            Self::Info => LucideIcon::Info,
        }
    }

    /// Theme color for this message level.
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Error => theme.danger,
            Self::Warning => theme.warning,
            Self::Info => theme.info,
        }
    }
}

/// Active level filter for `MessageList`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MessageFilter {
    #[default]
    All,
    Error,
    Warning,
    Info,
}

impl MessageFilter {
    pub const ALL: &'static [Self] = &[Self::All, Self::Error, Self::Warning, Self::Info];

    /// Plain-English label for the filter button.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Info => "Info",
        }
    }

    /// Optional Lucide icon shown on level-specific filter buttons.
    pub fn icon(self) -> Option<LucideIcon> {
        match self {
            Self::All => None,
            Self::Error => Some(MessageLevel::Error.icon()),
            Self::Warning => Some(MessageLevel::Warning.icon()),
            Self::Info => Some(MessageLevel::Info.icon()),
        }
    }

    /// Returns true if `level` passes this filter.
    pub fn matches(self, level: MessageLevel) -> bool {
        match self {
            Self::All => true,
            Self::Error => level == MessageLevel::Error,
            Self::Warning => level == MessageLevel::Warning,
            Self::Info => level == MessageLevel::Info,
        }
    }

    /// Empty-state title shown when a filter hides all existing messages.
    pub fn empty_title(self) -> &'static str {
        match self {
            Self::All => "No messages yet",
            Self::Error => "No error messages",
            Self::Warning => "No warning messages",
            Self::Info => "No info messages",
        }
    }
}

/// One message emitted by the engine or script loader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineMessage {
    pub level: MessageLevel,
    pub text: String,
    pub line: Option<usize>,
}

/// Group of engine messages belonging to one mission run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRun {
    pub id: String,
    pub mission_name: String,
    /// UTC start time formatted for display and descending lexicographic sort.
    pub started_at: String,
    pub messages: Vec<EngineMessage>,
}

/// Totals of messages by level across a run or the full list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MessageCounts {
    pub total: usize,
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
}

impl MessageCounts {
    pub fn record(&mut self, level: MessageLevel) {
        self.total += 1;
        match level {
            MessageLevel::Error => self.errors += 1,
            MessageLevel::Warning => self.warnings += 1,
            MessageLevel::Info => self.info += 1,
        }
    }

    pub fn for_filter(self, filter: MessageFilter) -> usize {
        match filter {
            MessageFilter::All => self.total,
            MessageFilter::Error => self.errors,
            MessageFilter::Warning => self.warnings,
            MessageFilter::Info => self.info,
        }
    }

    /// Plain-English summary for a run header.
    pub fn summary(self) -> String {
        let mut parts = Vec::new();
        if self.errors > 0 {
            let word = if self.errors == 1 { "error" } else { "errors" };
            parts.push(format!("{} {word}", self.errors));
        }
        if self.warnings > 0 {
            let word = if self.warnings == 1 {
                "warning"
            } else {
                "warnings"
            };
            parts.push(format!("{} {word}", self.warnings));
        }
        if self.info > 0 {
            parts.push(format!("{} info", self.info));
        }
        parts.join(", ")
    }
}

/// Data state displayed by `MessageList`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageListState {
    Empty,
    Streaming(Vec<MessageRun>),
    Filled(Vec<MessageRun>),
}

/// Events emitted by `MessageList`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageListEvent {
    OpenLine { run_id: String, line: usize },
}

/// One flattened row rendered by `MessageList`'s virtual list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageListRow {
    RunHeader {
        run_id: String,
        mission_name: String,
        started_at: String,
        counts: MessageCounts,
        had_escaped: bool,
    },
    Message {
        run_id: String,
        level: MessageLevel,
        text: String,
        line: Option<usize>,
        line_count: usize,
        had_escaped: bool,
    },
}

impl MessageListRow {
    pub fn is_message(&self) -> bool {
        matches!(self, Self::Message { .. })
    }

    pub fn height_px(&self) -> f32 {
        match self {
            Self::RunHeader { .. } => RUN_HEADER_HEIGHT,
            Self::Message { line_count, .. } => {
                let lines = (*line_count).max(1) as f32;
                lines * TYPE_DENSE_LINE + MESSAGE_ROW_VERT_PAD
            }
        }
    }

    pub fn accessibility_label(&self) -> String {
        match self {
            Self::RunHeader {
                mission_name,
                started_at,
                counts,
                ..
            } => format!("{mission_name}, {started_at}, {}", counts.summary()),
            Self::Message {
                level,
                text,
                line,
                had_escaped,
                ..
            } => {
                let mut label = format!("{}: {text}", level.label());
                if let Some(num) = line {
                    label.push_str(&format!(", line {num}"));
                }
                if *had_escaped {
                    label.push_str(", control characters escaped");
                }
                label
            }
        }
    }
}

/// Result of flattening runs for display under a level filter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlattenedMessages {
    pub rows: Vec<MessageListRow>,
    pub total_counts: MessageCounts,
    pub had_escaped: bool,
}

/// Counts how many visual lines `escaped_text` takes at `max_cols`, using the same rows
/// that the message row draws.
pub fn wrapped_line_count(escaped_text: &str, max_cols: usize) -> usize {
    layout_rows(escaped_text, max_cols).len()
}

/// Returns references to `runs` sorted newest first by `started_at`.
pub fn sorted_message_runs_newest_first(runs: &[MessageRun]) -> Vec<&MessageRun> {
    let mut sorted: Vec<&MessageRun> = runs.iter().collect();
    sorted.sort_by(|a, b| {
        b.started_at
            .cmp(&a.started_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    sorted
}

/// Groups runs newest first, sorts messages inside each run errors-first,
/// applies `filter`, escapes control and direction characters, and skips runs
/// with no matching messages.
pub fn flatten_message_rows(
    runs: &[MessageRun],
    filter: MessageFilter,
    wrap_cols: usize,
) -> FlattenedMessages {
    let mut result = FlattenedMessages::default();

    for run in sorted_message_runs_newest_first(runs) {
        let mut run_counts = MessageCounts::default();
        let mut matching: Vec<&EngineMessage> = Vec::new();
        for msg in &run.messages {
            run_counts.record(msg.level);
            result.total_counts.record(msg.level);
            if filter.matches(msg.level) {
                matching.push(msg);
            }
        }
        if matching.is_empty() {
            continue;
        }
        matching.sort_by_key(|msg| msg.level.sort_rank());

        let mission = escape_visible_text(&run.mission_name);
        let started = escape_visible_text(&run.started_at);
        let header_escaped = mission.had_escaped || started.had_escaped;
        result.had_escaped |= header_escaped;
        result.rows.push(MessageListRow::RunHeader {
            run_id: run.id.clone(),
            mission_name: mission.text,
            started_at: started.text,
            counts: run_counts,
            had_escaped: header_escaped,
        });

        for msg in matching {
            let escaped = escape_layout_text(&msg.text);
            let line_count = wrapped_line_count(&escaped.text, wrap_cols);
            result.had_escaped |= escaped.had_escaped;
            result.rows.push(MessageListRow::Message {
                run_id: run.id.clone(),
                level: msg.level,
                text: escaped.text,
                line: msg.line,
                line_count,
                had_escaped: escaped.had_escaped,
            });
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_runs() -> Vec<MessageRun> {
        vec![
            MessageRun {
                id: "run-old".to_owned(),
                mission_name: "Alpha.script".to_owned(),
                started_at: "2026-12-22T09:00:00Z".to_owned(),
                messages: vec![EngineMessage {
                    level: MessageLevel::Info,
                    text: "Mission completed".to_owned(),
                    line: None,
                }],
            },
            MessageRun {
                id: "run-new".to_owned(),
                mission_name: "Beta.script".to_owned(),
                started_at: "2026-12-22T12:00:00Z".to_owned(),
                messages: vec![
                    EngineMessage {
                        level: MessageLevel::Info,
                        text: "Loaded spacecraft".to_owned(),
                        line: Some(3),
                    },
                    EngineMessage {
                        level: MessageLevel::Warning,
                        text: "Targeter slow to converge".to_owned(),
                        line: Some(40),
                    },
                    EngineMessage {
                        level: MessageLevel::Error,
                        text: "First error".to_owned(),
                        line: Some(12),
                    },
                    EngineMessage {
                        level: MessageLevel::Error,
                        text: "Second error".to_owned(),
                        line: Some(19),
                    },
                ],
            },
        ]
    }

    #[test]
    fn groups_newest_run_first_and_errors_first_within_run() {
        let flat = flatten_message_rows(&sample_runs(), MessageFilter::All, MESSAGE_WRAP_COLS);
        assert_eq!(flat.total_counts.total, 5);
        assert_eq!(flat.total_counts.errors, 2);
        assert_eq!(flat.total_counts.warnings, 1);
        assert_eq!(flat.total_counts.info, 2);

        let keys: Vec<String> = flat
            .rows
            .iter()
            .map(|row| match row {
                MessageListRow::RunHeader { run_id, counts, .. } => {
                    format!("run:{run_id}:{}", counts.summary())
                }
                MessageListRow::Message {
                    level, text, line, ..
                } => format!("{}:{text}:{line:?}", level.label()),
            })
            .collect();
        assert_eq!(
            keys,
            vec![
                "run:run-new:2 errors, 1 warning, 1 info",
                "Error:First error:Some(12)",
                "Error:Second error:Some(19)",
                "Warning:Targeter slow to converge:Some(40)",
                "Info:Loaded spacecraft:Some(3)",
                "run:run-old:1 info",
                "Info:Mission completed:None",
            ]
        );
    }

    #[test]
    fn filters_by_each_level_and_omits_empty_runs() {
        let runs = sample_runs();

        let errors = flatten_message_rows(&runs, MessageFilter::Error, MESSAGE_WRAP_COLS);
        assert_eq!(errors.rows.len(), 3);
        assert!(matches!(
            &errors.rows[0],
            MessageListRow::RunHeader { run_id, .. } if run_id == "run-new"
        ));
        assert_eq!(errors.total_counts.total, 5);

        let warnings = flatten_message_rows(&runs, MessageFilter::Warning, MESSAGE_WRAP_COLS);
        assert_eq!(warnings.rows.len(), 2);
        assert!(matches!(
            &warnings.rows[1],
            MessageListRow::Message {
                level: MessageLevel::Warning,
                ..
            }
        ));

        let info = flatten_message_rows(&runs, MessageFilter::Info, MESSAGE_WRAP_COLS);
        assert_eq!(info.rows.len(), 4);
    }

    #[test]
    fn escapes_control_and_direction_chars_in_runs_and_messages() {
        let runs = vec![MessageRun {
            id: "r1".to_owned(),
            mission_name: "Bad\u{202E}name.script".to_owned(),
            started_at: "2026-12-22T12:00:00Z".to_owned(),
            messages: vec![EngineMessage {
                level: MessageLevel::Error,
                text: "line1\nline2\t\x1b[31mred\u{200F}".to_owned(),
                line: Some(7),
            }],
        }];
        let flat = flatten_message_rows(&runs, MessageFilter::All, MESSAGE_WRAP_COLS);
        assert!(flat.had_escaped);
        assert!(matches!(
            &flat.rows[0],
            MessageListRow::RunHeader { mission_name, had_escaped: true, .. }
                if mission_name == "Bad\\u{202E}name.script"
        ));
        assert!(matches!(
            &flat.rows[1],
            MessageListRow::Message { text, had_escaped: true, .. }
                if text == "line1\nline2    \\u{001B}[31mred\\u{200F}"
        ));
    }

    #[test]
    fn each_level_has_distinct_icon_and_word() {
        assert_eq!(MessageLevel::Error.label(), "Error");
        assert_eq!(MessageLevel::Error.icon(), LucideIcon::CircleX);
        assert_eq!(MessageLevel::Warning.label(), "Warning");
        assert_eq!(MessageLevel::Warning.icon(), LucideIcon::TriangleAlert);
        assert_eq!(MessageLevel::Info.label(), "Info");
        assert_eq!(MessageLevel::Info.icon(), LucideIcon::Info);
    }

    #[test]
    fn wrapped_line_count_grows_for_long_messages() {
        assert_eq!(wrapped_line_count("Short error", MESSAGE_WRAP_COLS), 1);
        let long = "A".repeat(MESSAGE_WRAP_COLS * 3 + 5);
        assert_eq!(wrapped_line_count(&long, MESSAGE_WRAP_COLS), 4);
    }
}
