//! Headless window tests for `MessageList` inside the Messages panel.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
    base::Root,
    px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use ui::{
    components::{
        EngineMessage, MESSAGE_WRAP_COLS, MessageFilter, MessageLevel, MessageListEvent,
        MessageListState, MessageRun,
    },
    tokens::{TYPE_DENSE_LINE, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

use crate::{actions, shell::MainWindow};

fn open_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });

    let mut shell: Option<Entity<MainWindow>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual_cx.simulate_resize(size(px(width), px(height)));
    settle(visual_cx);
    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

type LineEvents = Rc<RefCell<Vec<(String, usize)>>>;

fn subscribe_line_events(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
) -> (LineEvents, gpui_kit::Subscription) {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let captured = opened.clone();
    let sub = cx.update(|_, cx| {
        let list = shell.read(cx).message_list().clone();
        cx.subscribe(&list, move |_, event, _| {
            let MessageListEvent::OpenLine { run_id, line } = event;
            captured.borrow_mut().push((run_id.clone(), *line));
        })
    });
    (opened, sub)
}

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
                    text: "Targeter off by 120 km".to_owned(),
                    line: Some(40),
                    time: None,
                },
                EngineMessage {
                    level: MessageLevel::Error,
                    text: "Cannot find Sat".to_owned(),
                    line: Some(12),
                    time: None,
                },
                EngineMessage {
                    level: MessageLevel::Error,
                    text: "General error without line".to_owned(),
                    line: None,
                    time: None,
                },
            ],
        },
    ]
}

#[gpui_kit::test]
fn messages_panel_shows_no_messages_yet_initially(cx: &mut TestAppContext) {
    let (_, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        assert!(window.try_find("messages-empty").is_some());
        let empty = window.find_by_label("No messages yet");
        assert!(empty.bounds().size.width > px(0.0));
        assert_eq!(
            window.find("messages-filter-all").label(),
            Some("Filter All, 0")
        );
    });
}

#[gpui_kit::test]
fn messages_group_newest_first_in_time_order_and_emit_line_on_keyboard(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let (opened, _sub) = subscribe_line_events(&shell, cx);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Filled(sample_runs()), cx);
            let handle = this.message_list().read(cx).focus_handle().clone();
            handle.focus(window, cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        assert_eq!(
            window.find("message-row-0").label(),
            Some("Beta.script, 2026-12-22T12:00:00Z, 2 errors, 1 warning, 1 info")
        );
        assert_eq!(
            window.find("message-row-1").label(),
            Some("Info: Loaded spacecraft, line 3")
        );
        assert_eq!(
            window.find("message-row-2").label(),
            Some("Warning: Targeter off by 120 km, line 40")
        );
        assert_eq!(
            window.find("message-row-3").label(),
            Some("Error: Cannot find Sat, line 12")
        );
        assert_eq!(
            window.find("message-row-4").label(),
            Some("Error: General error without line")
        );
        assert!(window.try_find("message-line-3").is_some());
        assert!(window.try_find("message-line-4").is_none());
    });

    // First down lands on the information row with line 3; enter emits it.
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(*opened.borrow(), vec![("run-new".to_owned(), 3)]);

    // Next down lands on warning with line 40; space emits it.
    cx.simulate_keystrokes("down space");
    settle(cx);
    assert_eq!(
        *opened.borrow(),
        vec![("run-new".to_owned(), 3), ("run-new".to_owned(), 40)]
    );

    // Next down lands on error with line 12; enter emits it.
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(opened.borrow().len(), 3);

    // Next down lands on error without line; enter emits nothing.
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(opened.borrow().len(), 3);

    // Clicking a message row with a line emits it too.
    click_center(cx, "message-row-3");
    let lines: Vec<usize> = opened.borrow().iter().map(|(_, line)| *line).collect();
    assert_eq!(lines, [3, 40, 12, 12]);
    assert!(opened.borrow().iter().all(|(run, _)| run == "run-new"));
}

/// Clicks the middle of the element with `id` and waits for the window to settle.
fn click_center(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn messages_filter_buttons_and_empty_filter_reset_work(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let runs = vec![MessageRun {
        id: "r1".to_owned(),
        mission_name: "OnlyInfo.script".to_owned(),
        started_at: "2026-12-22T12:00:00Z".to_owned(),
        messages: vec![EngineMessage {
            level: MessageLevel::Info,
            text: "Ready".to_owned(),
            line: None,
            time: None,
        }],
    }];
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Streaming(runs), cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        assert!(window.try_find("messages-streaming-indicator").is_some());
        assert!(window.try_find("message-row-1").is_some());
    });

    click_center(cx, "messages-filter-error");

    cx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).message_list().read(cx).filter(),
            MessageFilter::Error
        );
        assert!(window.try_find("messages-filtered-empty").is_some());
        assert!(
            window
                .try_find_by_label("No errors in these runs.")
                .is_some()
        );
    });

    click_center(cx, "messages-show-all");

    cx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).message_list().read(cx).filter(),
            MessageFilter::All
        );
        assert!(window.try_find("message-row-1").is_some());
    });

    click_center(cx, "messages-filter-warning");
    cx.update(|window, _| {
        assert!(
            window
                .try_find_by_label("No warnings in these runs.")
                .is_some()
        );
    });

    click_center(cx, "messages-filter-info");
    cx.update(|window, _| {
        assert!(window.try_find("message-row-1").is_some());
    });
}

#[gpui_kit::test]
fn messages_escape_control_and_direction_characters(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let runs = vec![MessageRun {
        id: "r1".to_owned(),
        mission_name: "Evil\u{202E}script.gmat".to_owned(),
        started_at: "2026-12-22T12:00:00Z".to_owned(),
        messages: vec![EngineMessage {
            level: MessageLevel::Error,
            text: "Bad\u{202E}\u{200F}\n\t\x1b[31mtext".to_owned(),
            line: Some(5),
            time: None,
        }],
    }];
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Filled(runs), cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        assert!(window.try_find("messages-escaped-notice").is_some());
        let header_el = window.find("message-row-0");
        let header = header_el.label().expect("header label");
        assert!(header.contains("Evil\\u{202E}script.gmat"));
        assert!(!header.contains('\u{202E}'));

        let row_el = window.find("message-row-1");
        let row = row_el.label().expect("row label");
        assert!(row.contains("Bad\\u{202E}\\u{200F}\n    \\u{001B}[31mtext"));
        assert!(row.contains("control characters escaped"));
        assert!(!row.contains('\u{202E}'));
        assert!(!row.contains('\x1b'));
    });
}

#[gpui_kit::test]
fn message_ending_in_line_feed_shows_no_escape_notice(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let runs = vec![MessageRun {
        id: "r1".to_owned(),
        mission_name: "Done.script".to_owned(),
        started_at: "2026-12-22T12:00:00Z".to_owned(),
        messages: vec![EngineMessage {
            level: MessageLevel::Info,
            text: "Mission completed\n".to_owned(),
            line: None,
            time: None,
        }],
    }];
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Filled(runs), cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        assert!(window.try_find("messages-escaped-notice").is_none());
        let row_el = window.find("message-row-1");
        let row = row_el.label().expect("row label");
        assert_eq!(row, "Info: Mission completed");
    });
}

#[gpui_kit::test]
fn long_message_wraps_cleanly_at_minimum_window_width(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
    let long_text = "A".repeat(MESSAGE_WRAP_COLS * 3 + 12);
    let runs = vec![MessageRun {
        id: "r1".to_owned(),
        mission_name: "Long.script".to_owned(),
        started_at: "2026-12-22T12:00:00Z".to_owned(),
        messages: vec![EngineMessage {
            level: MessageLevel::Warning,
            text: long_text,
            line: Some(99),
            time: None,
        }],
    }];
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Filled(runs), cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        let panel = window.find("messages-panel").bounds();
        let row = window.find("message-row-1").bounds();
        assert!(
            row.right() <= panel.right(),
            "long message row overflowed panel: {:?} > {:?}",
            row.right(),
            panel.right()
        );
        assert!(
            row.size.height >= px(TYPE_DENSE_LINE * 4.0),
            "long message did not wrap to 4 lines: {:?}",
            row.size.height
        );
        let line_badge = window.find("message-line-1").bounds();
        assert!(
            line_badge.right() <= panel.right(),
            "line badge clipped at minimum width: {:?} > {:?}",
            line_badge.right(),
            panel.right()
        );
    });
}

#[gpui_kit::test]
fn messages_header_shows_counts_and_the_chevron_folds_the_panel(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Filled(sample_runs()), cx);
            let handle = this.message_list().read(cx).focus_handle().clone();
            handle.focus(window, cx);
        });
    });
    settle(cx);
    let chevron = cx.update(|window, _| {
        assert_eq!(
            window.find("messages-filter-error").label(),
            Some("Filter Error, 2")
        );
        assert_eq!(
            window.find("messages-filter-warning").label(),
            Some("Filter Warning, 1")
        );
        let panel = window.find("messages-panel").bounds();
        let chevron = window.find("messages-collapse").bounds().center();
        assert!(chevron.x <= panel.right() && chevron.x >= panel.origin.x);
        assert!(chevron.y >= panel.top() && chevron.y <= panel.bottom());
        chevron
    });
    cx.simulate_click(chevron, gpui_kit::Modifiers::default());
    settle(cx);
    cx.update(|window, cx| {
        assert!(shell.read(cx).messages_collapsed());
        // The list is gone, so the panel keeps the keyboard's place.
        assert!(shell.read(cx).messages_focus().is_focused(window));
        assert!(window.try_find("message-row-0").is_none());
        assert!(window.try_find("messages-filter-all").is_some());
    });
}

fn build_large_run(count: usize) -> Vec<MessageRun> {
    let messages: Vec<EngineMessage> = (0..count)
        .map(|i| EngineMessage {
            level: if i % 10 == 0 {
                MessageLevel::Error
            } else if i % 5 == 0 {
                MessageLevel::Warning
            } else {
                MessageLevel::Info
            },
            text: format!("Engine step message {i}"),
            line: Some(i + 1),
            time: None,
        })
        .collect();
    vec![MessageRun {
        id: "big-run".to_owned(),
        mission_name: "LargeMission.script".to_owned(),
        started_at: "2026-12-22T12:00:00Z".to_owned(),
        messages,
    }]
}

#[gpui_kit::test]
fn ten_thousand_messages_renders_only_visible_rows(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let runs = build_large_run(10_000);

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_messages_state(MessageListState::Filled(runs), cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        let list = shell.read(cx).message_list().read(cx);
        assert_eq!(list.rows().len(), 10_001);
        let range = list.last_rendered_range();
        assert!(!range.is_empty(), "visible range should not be empty");
        assert!(
            range.len() < 50,
            "expected only visible rows rendered, got {} ({range:?})",
            range.len()
        );
        assert!(window.try_find("message-row-0").is_some());
        assert!(window.try_find("message-row-5000").is_none());
        assert!(window.try_find("message-row-9999").is_none());
    });

    cx.update(|_, cx| {
        let list = shell.read(cx).message_list().clone();
        list.update(cx, |list, cx| {
            list.scroll_to_row(5_000, cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        let list = shell.read(cx).message_list().read(cx);
        let range = list.last_rendered_range();
        assert!(
            range.contains(&5_000),
            "expected scrolled range to include row 5000, got {range:?}"
        );
        assert!(
            range.len() < 50,
            "expected only visible rows after scroll, got {} ({range:?})",
            range.len()
        );
        assert!(window.try_find("message-row-5000").is_some());
        assert!(window.try_find("message-row-0").is_none());
    });
}
