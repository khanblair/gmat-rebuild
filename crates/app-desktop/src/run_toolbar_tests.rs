//! Headless window tests for `RunToolbar` and `RunOutcomeBadge`.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, base::Root, component::ActiveTheme as _, px, size, test::TestWindowExt as _,
};
use ui::{
    components::{PermissionMode, RunOutcome, RunOutcomeBadge, RunPhase, RunStatus},
    tokens::{TOOLBAR_HEIGHT, TYPE_LABEL_LINE, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

use crate::{
    actions,
    panels::{status_bar::processor_label, toolbar::mission_label},
    shell::MainWindow,
};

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

fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

fn set_status(shell: &Entity<MainWindow>, status: RunStatus, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_run_status(status, cx);
        });
    });
    settle(cx);
}

fn clear_notice(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_notice("", cx);
        });
    });
    settle(cx);
}

fn check_button(
    shell: &Entity<MainWindow>,
    id: &'static str,
    rule: ui::components::ButtonRule,
    expected_notice: Option<&'static str>,
    cx: &mut VisualTestContext,
) {
    clear_notice(shell, cx);
    let (center, label, focus) = cx.update(|window, cx| {
        let node = window.find(id);
        let focus_handles = shell.read(cx).run_toolbar_focus();
        let focus = match id {
            "tb-run" => focus_handles.run.clone(),
            "tb-pause" => focus_handles.pause.clone(),
            "tb-stop" => focus_handles.stop.clone(),
            _ => panic!("unexpected button id: {id}"),
        };
        (
            node.bounds().center(),
            node.label().map(str::to_owned),
            focus,
        )
    });

    if rule.enabled {
        assert_eq!(
            label.as_deref(),
            Some(rule.label),
            "{id} enabled label mismatch"
        );
        cx.simulate_click(center, Modifiers::default());
        settle(cx);
        cx.update(|_, cx| {
            assert_eq!(
                shell.read(cx).notice(),
                expected_notice,
                "{id} click should emit notice when enabled"
            );
        });
        return;
    }

    let reason = rule.disabled_reason.expect("disabled button has reason");
    let aria = label.expect("disabled button keeps accessibility label");
    assert!(
        aria.contains("(disabled)") && aria.contains(reason),
        "{id} label must explain why disabled, got: {aria}"
    );

    cx.simulate_click(center, Modifiers::default());
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).notice(),
            Some(""),
            "{id} click must do nothing when disabled"
        );
    });

    cx.update(|window, cx| focus.focus(window, cx));
    settle(cx);
    press_key(cx, "enter");
    press_key(cx, "space");
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).notice(),
            Some(""),
            "{id} keyboard Enter/Space must do nothing when disabled"
        );
    });
}

#[gpui_kit::test]
fn idle_run_button_keeps_not_available_yet_notice(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);

    let run_center = cx.update(|window, _| {
        assert_eq!(window.find("run-toolbar-status").label(), Some("Idle"));
        assert!(window.try_find("run-outcome-badge").is_none());
        assert!(window.try_find("run-toolbar-detail").is_none());
        window.find("tb-run").bounds().center()
    });
    cx.simulate_click(run_center, Modifiers::default());
    settle(cx);

    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).notice(),
            Some("Run mission is not available yet.")
        );
    });
}

#[gpui_kit::test]
fn every_phase_enables_only_allowed_buttons_and_blocks_disabled_keys(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);

    for &phase in RunPhase::ALL {
        let status = RunStatus::new(phase).with_duration(Duration::from_millis(2400));
        set_status(&shell, status, cx);

        cx.update(|window, _| {
            let status = window.find("run-toolbar-status");
            let status_label = status.label().expect("status label");
            assert_eq!(
                status_label,
                format!("{}, 2.4 s", phase.label()),
                "status label for {phase:?}"
            );
            if matches!(phase, RunPhase::Ended(_)) {
                assert!(
                    window.try_find("run-outcome-badge").is_some(),
                    "ended phase {phase:?} must show RunOutcomeBadge"
                );
            } else {
                assert!(
                    window.try_find("run-outcome-badge").is_none(),
                    "active/idle phase {phase:?} must not show RunOutcomeBadge"
                );
            }
        });

        let controls = phase.controls();
        // With no runner, a click shows the notice; with a runner it pauses or resumes.
        let pause_notice = if phase.is_paused() {
            Some("Resume run needs a paused run.")
        } else {
            Some("Pause run needs a live run.")
        };
        check_button(
            &shell,
            "tb-run",
            controls.run,
            Some("Run mission is not available yet."),
            cx,
        );
        check_button(
            &shell,
            "tb-pause",
            controls.pause_or_resume,
            pause_notice,
            cx,
        );
        check_button(
            &shell,
            "tb-stop",
            controls.stop,
            Some("Stop run is not available yet."),
            cx,
        );
    }
}

#[gpui_kit::test]
fn outcome_badges_show_non_success_styling_for_unverified_and_not_converged(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let theme = cx.update(|_, cx| cx.theme().clone());

    for &outcome in RunOutcome::ALL {
        let badge = RunOutcomeBadge::new(outcome).duration(Duration::from_millis(1200));
        assert_eq!(badge.label(), outcome.label());
        assert_eq!(badge.icon(), outcome.glyph());
        if outcome == RunOutcome::Completed {
            assert!(outcome.is_success());
            assert_eq!(outcome.color(&theme), theme.success);
        } else {
            assert!(!outcome.is_success());
            assert_ne!(outcome.color(&theme), theme.success);
        }

        set_status(
            &shell,
            RunStatus::new(RunPhase::Ended(outcome)).with_duration(Duration::from_millis(1200)),
            cx,
        );
        cx.update(|window, _| {
            let badge = window.find("run-outcome-badge");
            let label = badge.label().expect("outcome badge label");
            assert_eq!(label, format!("{}, 1.2 s", outcome.label()));
        });
    }
}

#[gpui_kit::test]
fn long_detail_text_wraps_at_minimum_window_width(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);

    cx.update(|window, _| {
        let bar = window.find("run-toolbar").bounds();
        assert!(
            (f32::from(bar.size.height) - TOOLBAR_HEIGHT).abs() <= 1.0,
            "toolbar without detail should stay at {TOOLBAR_HEIGHT} px, got {:?}",
            bar.size.height
        );
    });

    let long_sentence = "Targeter DC1 did not converge after 50 iterations: apogee altitude missed by 120.4 km and inclination missed by 0.85 deg. Inspect the mission sequence and initial guess before running again.";
    set_status(
        &shell,
        RunStatus::new(RunPhase::Ended(RunOutcome::NotConverged))
            .with_duration(Duration::from_secs(14))
            .with_detail(long_sentence),
        cx,
    );

    cx.update(|window, _| {
        let toolbar = window.find("run-toolbar").bounds();
        let detail = window.find("run-toolbar-detail");
        let bounds = detail.bounds();
        assert_eq!(detail.label(), Some(long_sentence));
        assert!(
            bounds.right() <= toolbar.right() + px(1.0),
            "detail overflowed minimum window width: {:?} > {:?}",
            bounds.right(),
            toolbar.right()
        );
        assert!(
            bounds.size.height > px(TYPE_LABEL_LINE + 1.0),
            "long detail did not wrap at {WINDOW_MIN_WIDTH} px: height {:?}",
            bounds.size.height
        );
        assert!(
            window.find("tb-toggle-agent").bounds().right() <= toolbar.right() + px(1.0),
            "panel toggles clipped at minimum window width"
        );
    });

    let unbroken = format!("E{}\u{202E}", "x".repeat(220));
    set_status(
        &shell,
        RunStatus::new(RunPhase::Ended(RunOutcome::RunError)).with_detail(unbroken),
        cx,
    );

    cx.update(|window, _| {
        let toolbar = window.find("run-toolbar").bounds();
        let detail = window.find("run-toolbar-detail");
        let label = detail.label().expect("detail label");
        assert!(label.contains("\\u{202E}"));
        assert!(!label.contains('\u{202E}'));
        assert!(detail.bounds().right() <= toolbar.right() + px(1.0));
        assert!(detail.bounds().size.height > px(TYPE_LABEL_LINE + 1.0));
    });
}

fn overlaps(a: gpui_kit::Bounds<gpui_kit::Pixels>, b: gpui_kit::Bounds<gpui_kit::Pixels>) -> bool {
    a.left() < b.right() && b.left() < a.right()
}

#[gpui_kit::test]
fn toolbar_is_toolbar_height_with_square_icon_buttons(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        let bar = window.find("run-toolbar").bounds();
        assert!(
            (f32::from(bar.size.height) - TOOLBAR_HEIGHT).abs() <= 1.0,
            "toolbar should stay at {TOOLBAR_HEIGHT} px, got {:?}",
            bar.size.height
        );
        for id in ["tb-toggle-left", "tb-pause", "tb-stop", "tb-toggle-agent"] {
            let size = window.find(id).bounds().size;
            assert!(
                (f32::from(size.width) - f32::from(size.height)).abs() <= 1.0,
                "{id} should be square, got {size:?}"
            );
        }
    });
}

#[gpui_kit::test]
fn run_status_sits_near_the_middle_at_1280(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        let bar = window.find("run-toolbar").bounds();
        let status = window.find("run-toolbar-status").bounds();
        let offset = (f32::from(status.center().x) - f32::from(bar.center().x)).abs();
        assert!(
            offset <= 60.0,
            "run status is {offset} px off the middle of the bar"
        );
    });
}

#[gpui_kit::test]
fn the_file_menu_hides_the_messages_panel(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let trigger = cx.update(|window, _| window.find("tb-file").bounds().center());
    cx.simulate_click(trigger, Modifiers::default());
    settle(cx);
    // Up from no choice lands on the last item, the Messages switch.
    press_key(cx, "up");
    press_key(cx, "enter");
    settle(cx);
    cx.update(|_, cx| assert!(!shell.read(cx).messages_visible()));
}

#[gpui_kit::test]
fn mission_name_overlaps_no_button_at_960(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
    cx.update(|window, _| {
        let name = window.find("toolbar-mission-name").bounds();
        let ids = [
            "tb-run",
            "tb-pause",
            "tb-stop",
            "run-toolbar-status",
            "tb-toggle-left",
            "tb-settings",
            "tb-toggle-agent",
        ];
        for id in ids {
            if let Some(node) = window.try_find(id) {
                let other = node.bounds();
                assert!(!overlaps(name, other), "{id} overlaps the mission name");
            }
        }
    });
}

#[test]
fn mission_label_keeps_direction_characters_escaped() {
    let label = mission_label(Some("Alpha\u{202E}gnp.script"), Some("Missions"));
    assert!(label.contains("\\u{202E}"), "got: {label}");
    assert!(!label.contains('\u{202E}'), "got: {label}");
    assert_eq!(mission_label(None, None), "No mission open");
}

#[gpui_kit::test]
fn status_bar_shows_no_sync_state_without_a_mission(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        assert!(
            window.try_find("sb-sync").is_none(),
            "there is nothing to be in sync with"
        );
    });
}

#[gpui_kit::test]
fn status_bar_shows_the_mode_outside_bypass(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        assert_eq!(
            window.find("sb-permission-mode").label(),
            Some("Permission mode: Ask")
        );
    });
}

#[gpui_kit::test]
fn status_bar_shows_bypass_mode(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|_, cx| {
        shell.update(cx, |this, _| {
            *this.desired_agent_mode.lock().expect("mode lock") = PermissionMode::Bypass;
        });
    });
    settle(cx);
    cx.update(|window, _| {
        let mode = window.find("sb-permission-mode");
        assert_eq!(mode.label(), Some("Permission mode: Bypass"));
    });
}

#[gpui_kit::test]
fn status_bar_engine_label_starts_with_gmat(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        assert_eq!(
            window.find("sb-engine-version").label(),
            Some("GMAT R2026a")
        );
    });
}

#[test]
fn processor_label_names_apple_silicon_as_arm64() {
    assert_eq!(processor_label("aarch64"), "arm64");
    assert_eq!(processor_label("x86_64"), "x86_64");
}

#[gpui_kit::test]
fn status_bar_shows_the_processor_type(cx: &mut TestAppContext) {
    let (_shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, _| {
        assert_eq!(
            window.find("sb-processor").label(),
            Some(processor_label(std::env::consts::ARCH))
        );
    });
}
