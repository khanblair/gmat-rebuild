//! Headless window tests for `AgentPanel` states, composer keyboard flows, and `ModeMenu`.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext,
    VisualTestContext, base::Root, px, size, test::TestWindowExt as _,
};
use ui::components::{
    AgentConversationState, AgentPanelEvent, AgentTurnState, ConversationItem, PermissionMode,
    TurnEnd,
};

use crate::{actions, shell::MainWindow};

pub(crate) fn open_window(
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

pub(crate) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

pub(crate) fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

pub(crate) fn subscribe_events(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<AgentPanelEvent>>>, gpui_kit::Subscription) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let captured = events.clone();
    let sub = cx.update(|_, cx| {
        cx.subscribe(shell, move |_, event, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

pub(crate) fn set_conversation(
    shell: &Entity<MainWindow>,
    state: AgentConversationState,
    cx: &mut VisualTestContext,
) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_agent_conversation_state(state, cx);
        });
    });
    settle(cx);
}

#[gpui_kit::test]
fn empty_state_describes_agent_and_every_turn_state_shows_as_text(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);

    cx.update(|window, _| {
        assert!(window.try_find("agent-panel-empty").is_some());
        assert!(window.try_find("agent-entry-list").is_none());
        // Idle draws no state bar and no working line.
        assert!(window.try_find("agent-turn-state").is_none());
        assert!(window.try_find("agent-working").is_none());
        assert!(window.try_find("agent-stop").is_none());
    });

    for state in AgentTurnState::ALL {
        let mut items = Vec::new();
        if let AgentTurnState::Ended(kind @ (TurnEnd::Stopped | TurnEnd::Error)) = state {
            items.push(ConversationItem::EndLine {
                kind: *kind,
                detail: Some(format!("Turn {}", kind.label().to_lowercase())),
            });
        }
        set_conversation(
            &shell,
            AgentConversationState {
                mode: PermissionMode::Ask,
                turn_state: *state,
                items,
            },
            cx,
        );

        cx.update(|window, _| {
            assert_eq!(window.try_find("agent-stop").is_some(), state.is_running());
            // While a turn runs, the header says what the agent is doing; the words are gone
            // once the turn ends.
            let expected = match state {
                AgentTurnState::AwaitingApproval | AgentTurnState::AwaitingAnswer => {
                    "Waiting for you"
                }
                _ => "Working",
            };
            match window.try_find("agent-working") {
                Some(line) => {
                    assert!(state.is_running(), "working line shown for {state:?}");
                    assert_eq!(line.label(), Some(expected));
                }
                None => assert!(!state.is_running(), "no working line for {state:?}"),
            }
            if let AgentTurnState::Ended(kind @ (TurnEnd::Stopped | TurnEnd::Error)) = state {
                let end_line = window.find("agent-end-line-0");
                let label = end_line.label().expect("end line label");
                assert!(label.contains(kind.label()), "end line label was: {label}");
            }
        });
    }
}

#[gpui_kit::test]
fn composer_sends_with_enter_adds_newline_with_shift_enter_and_stops_when_running(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let (events, _sub) = subscribe_events(&shell, cx);

    focus_input(&shell, cx);
    press_key(cx, "enter");
    assert!(events.borrow().is_empty());

    cx.simulate_input("line one");
    settle(cx);
    press_key(cx, "shift-enter");
    cx.simulate_input("line two");
    settle(cx);
    assert!(events.borrow().is_empty());
    assert_eq!(read_input(&shell, cx), "line one\nline two");

    press_key(cx, "enter");
    assert_eq!(
        *events.borrow(),
        vec![AgentPanelEvent::SendMessage {
            text: "line one\nline two".to_owned()
        }]
    );
    assert_eq!(read_input(&shell, cx), "");

    verify_composer_while_running(&shell, &events, cx);
}

fn focus_input(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let input = shell
            .read(cx)
            .agent_panel()
            .read(cx)
            .input_state()
            .read(cx)
            .focus_handle(cx);
        input.focus(window, cx);
    });
    settle(cx);
}

fn read_input(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .agent_panel()
            .read(cx)
            .input_state()
            .read(cx)
            .value()
            .to_string()
    })
}

fn verify_composer_while_running(
    shell: &Entity<MainWindow>,
    events: &Rc<RefCell<Vec<AgentPanelEvent>>>,
    cx: &mut VisualTestContext,
) {
    set_conversation(
        shell,
        AgentConversationState {
            mode: PermissionMode::Ask,
            turn_state: AgentTurnState::Streaming,
            items: Vec::new(),
        },
        cx,
    );
    focus_input(shell, cx);
    cx.simulate_input("draft while running");
    settle(cx);
    press_key(cx, "enter");
    assert_eq!(events.borrow().len(), 1);
    assert_eq!(read_input(shell, cx), "draft while running");

    cx.update(|window, cx| {
        let stop_focus = shell.read(cx).agent_panel().read(cx).stop_focus().clone();
        stop_focus.focus(window, cx);
    });
    settle(cx);
    press_key(cx, "enter");
    assert_eq!(
        *events.borrow(),
        vec![
            AgentPanelEvent::SendMessage {
                text: "line one\nline two".to_owned()
            },
            AgentPanelEvent::StopTurn,
        ]
    );
}

#[gpui_kit::test]
fn mode_menu_changes_mode_and_cancels_by_keyboard(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let (events, _sub) = subscribe_events(&shell, cx);

    cx.update(|window, cx| {
        let menu = shell.read(cx).agent_panel().read(cx).mode_menu().read(cx);
        assert_eq!(menu.mode(), PermissionMode::Ask);
        menu.trigger_focus().clone().focus(window, cx);
    });
    settle(cx);

    press_key(cx, "enter");
    assert_mode_options_open(&shell, cx);

    // The menu lists Plan first, so one step up from Ask is Read-only, the second row.
    press_key(cx, "up");
    cx.update(|_, cx| {
        let menu = shell.read(cx).agent_panel().read(cx).mode_menu().read(cx);
        assert_eq!(menu.active_index(), 1);
    });
    press_key(cx, "enter");
    assert_mode_closed_with(&shell, PermissionMode::ReadOnly, cx);

    press_key(cx, "enter");
    press_key(cx, "down");
    press_key(cx, "down");
    press_key(cx, "enter");

    press_key(cx, "enter");
    assert_mode_options_open(&shell, cx);
    press_key(cx, "escape");
    assert_mode_closed_with(&shell, PermissionMode::Auto, cx);

    assert_eq!(
        *events.borrow(),
        vec![
            AgentPanelEvent::ModeChanged {
                mode: PermissionMode::ReadOnly
            },
            AgentPanelEvent::ModeChanged {
                mode: PermissionMode::Auto
            },
        ]
    );
}

fn assert_mode_options_open(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        assert!(window.try_find("mode-menu-popover").is_some());
        let menu = shell.read(cx).agent_panel().read(cx).mode_menu().read(cx);
        assert!(menu.menu_focus().is_focused(window));
        for (id, mode) in [
            ("mode-menu-option-read-only", PermissionMode::ReadOnly),
            ("mode-menu-option-ask", PermissionMode::Ask),
            ("mode-menu-option-auto", PermissionMode::Auto),
            ("mode-menu-option-plan", PermissionMode::Plan),
        ] {
            let opt = window.find(id);
            let label = opt.label().expect("mode option label");
            assert!(label.contains(mode.description()), "label was: {label}");
        }
    });
}

fn assert_mode_closed_with(
    shell: &Entity<MainWindow>,
    expected: PermissionMode,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        assert!(window.try_find("mode-menu-popover").is_none());
        let menu = shell.read(cx).agent_panel().read(cx).mode_menu().read(cx);
        assert_eq!(menu.mode(), expected);
        assert!(menu.trigger_focus().is_focused(window));
    });
}

fn assert_close_button_tooltip(
    shell: &Entity<MainWindow>,
    expected: &str,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).agent_panel().read(cx).close_tooltip(),
            expected
        );
        let close = window.find("agent-close");
        assert_eq!(close.label(), Some("Close agent panel"));
        assert_eq!(close.description(), Some(expected));
    });
}

#[gpui_kit::test]
fn close_button_tooltip_matches_docked_and_compact_overlay_modes(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    assert_close_button_tooltip(&shell, "Hide agent panel (Cmd+Shift+A)", cx);

    // Resize to compact tier and open the overlay; tooltip switches to overlay shortcut.
    cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx));
    });
    settle(cx);
    assert_close_button_tooltip(&shell, "Close agent overlay (Esc)", cx);

    // Resize back to regular tier (docked again); tooltip restores docked shortcut.
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    assert_close_button_tooltip(&shell, "Hide agent panel (Cmd+Shift+A)", cx);
}
