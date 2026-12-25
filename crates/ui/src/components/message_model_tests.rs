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
                time: None,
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
                    time: None,
                },
                EngineMessage {
                    level: MessageLevel::Warning,
                    text: "Targeter slow to converge".to_owned(),
                    line: Some(40),
                    time: None,
                },
                EngineMessage {
                    level: MessageLevel::Error,
                    text: "First error".to_owned(),
                    line: Some(12),
                    time: None,
                },
                EngineMessage {
                    level: MessageLevel::Error,
                    text: "Second error".to_owned(),
                    line: Some(19),
                    time: None,
                },
            ],
        },
    ]
}

#[test]
fn groups_newest_run_first_and_keeps_time_order_within_run() {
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
            "Info:Loaded spacecraft:Some(3)",
            "Warning:Targeter slow to converge:Some(40)",
            "Error:First error:Some(12)",
            "Error:Second error:Some(19)",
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
            time: None,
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
