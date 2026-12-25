//! Headless window tests for main window splits and compact overlay occlusion.

use gpui_kit::{
    AppContext as _, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext,
    base::Root,
    px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use ui::tokens::{
    AGENT_PANEL_DEFAULT_WIDTH, LEFT_PANEL_DEFAULT_WIDTH, MESSAGES_PANEL_DEFAULT_HEIGHT,
};

use crate::{actions, panels::work_area::WorkTab, shell::MainWindow};

/// The two 1 px border lines of a rounded panel.
const PANEL_BORDERS: f32 = 2.0;

struct LayoutMetrics {
    left_width: Pixels,
    work_width: Pixels,
    agent_width: Pixels,
    work_height: Pixels,
    messages_height: Pixels,
}

fn open_main_window(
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

fn measure_layout(cx: &mut VisualTestContext) -> LayoutMetrics {
    cx.update(|window, _| {
        let work = window.find("work-area").bounds().size;
        LayoutMetrics {
            left_width: window.find("left-panel").bounds().size.width,
            work_width: work.width,
            agent_width: window.find("agent-panel").bounds().size.width,
            work_height: work.height,
            messages_height: window.find("messages-panel").bounds().size.height,
        }
    })
}

fn assert_close(label: &str, actual: Pixels, expected: Pixels) {
    let diff = (f32::from(actual) - f32::from(expected)).abs();
    assert!(
        diff <= 1.0,
        "{label}: expected {expected:?}, got {actual:?} (diff {diff:.2} px)"
    );
}

fn check_left_panel_toggle(
    shell: &Entity<MainWindow>,
    before: &LayoutMetrics,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_left_panel(window, cx));
    });
    settle(cx);

    cx.update(|window, _| {
        assert!(
            window.try_find("left-panel").is_none(),
            "left panel should be hidden"
        );
        let work_hidden = window.find("work-area").bounds().size.width;
        let agent_hidden = window.find("agent-panel").bounds().size.width;
        assert!(
            work_hidden > before.work_width + px(200.0),
            "work area should expand when left panel hides (before {:?}, hidden {:?})",
            before.work_width,
            work_hidden
        );
        assert_close(
            "agent width while left hidden",
            agent_hidden,
            before.agent_width,
        );
    });

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_left_panel(window, cx));
    });
    settle(cx);

    let after = measure_layout(cx);
    assert_close("restored left width", after.left_width, before.left_width);
    assert_close("restored work width", after.work_width, before.work_width);
    assert_close(
        "restored agent width",
        after.agent_width,
        before.agent_width,
    );
}

fn check_messages_panel_toggle(
    shell: &Entity<MainWindow>,
    before: &LayoutMetrics,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_messages_panel(window, cx));
    });
    settle(cx);

    cx.update(|window, _| {
        assert!(
            window.try_find("messages-panel").is_none(),
            "messages panel should be hidden"
        );
        let work_hidden = window.find("work-area").bounds().size.height;
        assert!(
            work_hidden > before.work_height + px(150.0),
            "work area should expand when messages hides (before {:?}, hidden {:?})",
            before.work_height,
            work_hidden
        );
    });

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_messages_panel(window, cx));
    });
    settle(cx);

    let after = measure_layout(cx);
    assert_close(
        "restored messages height",
        after.messages_height,
        before.messages_height,
    );
    assert_close(
        "restored work height",
        after.work_height,
        before.work_height,
    );
}

#[gpui_kit::test]
fn hiding_and_showing_left_and_messages_panels_restores_sizes(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx, 1280.0, 800.0);
    let before = measure_layout(cx);

    // Each of these is the content inside a rounded panel, so its 1 px borders come off.
    assert_close(
        "initial left width",
        before.left_width,
        px(LEFT_PANEL_DEFAULT_WIDTH - PANEL_BORDERS),
    );
    assert_close(
        "initial agent width",
        before.agent_width,
        px(AGENT_PANEL_DEFAULT_WIDTH - PANEL_BORDERS),
    );
    assert_close(
        "initial messages height",
        before.messages_height,
        px(MESSAGES_PANEL_DEFAULT_HEIGHT - PANEL_BORDERS),
    );

    check_left_panel_toggle(&shell, &before, cx);
    check_messages_panel_toggle(&shell, &before, cx);
}

#[gpui_kit::test]
fn compact_agent_overlay_blocks_clicks_to_controls_underneath(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx, 960.0, 640.0);

    // The Plot tab exists once a plot is shown. Show it, then focus the script again, so the
    // Plot tab sits underneath the scrim without being the active tab.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_active_tab(WorkTab::Plot, cx);
            this.set_active_tab(WorkTab::Script, cx);
        })
    });
    settle(cx);

    let (plot_tab_center, messages_close_center) = cx.update(|window, _| {
        let plot_center = window.find_by_label("Plot").bounds().center();
        let close_center = window.find("messages-collapse").bounds().center();
        (plot_center, close_center)
    });

    // Clicking the scrim over the Plot tab must dismiss the overlay without
    // reaching the tab underneath.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx));
    });
    settle(cx);
    cx.simulate_click(plot_tab_center, Modifiers::default());
    settle(cx);

    cx.update(|_, cx| {
        let view = shell.read(cx);
        assert!(!view.agent_panel_open(), "scrim click should close overlay");
        assert_eq!(
            view.active_tab(),
            WorkTab::Script,
            "scrim click must not reach the Plot tab underneath"
        );
    });

    // Clicking the agent panel over the messages chevron must keep the overlay open
    // without folding messages underneath.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx));
    });
    settle(cx);
    cx.simulate_click(messages_close_center, Modifiers::default());
    settle(cx);

    cx.update(|_, cx| {
        let view = shell.read(cx);
        assert!(
            view.agent_panel_open(),
            "click inside agent overlay panel should keep overlay open"
        );
        assert!(
            !view.messages_collapsed(),
            "click on agent overlay panel must not reach the chevron underneath"
        );
    });
}
