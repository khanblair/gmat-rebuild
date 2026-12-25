//! Window tests for Tab and Shift+Tab through the playback controls, in both the
//! orbit view and the ground track. Each test checks that focus moves onto a control
//! and that Enter on it starts playback, so the control is the play button.

use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    AppContext as _, Entity, FocusHandle, TestAppContext, VisualTestContext, base::Root, px, size,
    test::TestWindowExt as _,
};
use viz::{GroundMode, GroundPoint, GroundTrackView, OrbitMode, OrbitPlotView};

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

fn has(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
}

// ---- Orbit view -----------------------------------------------------------

fn orbit_frame() -> PlotOpenFrame {
    PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: Vec::new(),
        objects: vec!["Sat".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
    }
}

fn orbit_points() -> PlotPointsFrame {
    PlotPointsFrame::OrbitView {
        name: "Orbit".to_owned(),
        points: (0..30)
            .map(|i| OrbitPoint {
                epoch: i as f64,
                object: "Sat".to_owned(),
                position: [7000.0, i as f64, 0.0],
                velocity: [0.0; 3],
                reference: None,
            })
            .collect(),
    }
}

/// An orbit view with 30 points, and its Table button focused.
fn open_orbit(cx: &mut TestAppContext) -> (Entity<OrbitPlotView>, &mut VisualTestContext) {
    init(cx);
    let mut view: Option<Entity<OrbitPlotView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(OrbitPlotView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    let view = view.expect("view created");
    visual_cx.update(|_, app| view.update(app, |v, cx| v.open(orbit_frame(), cx)));
    settle(visual_cx);
    visual_cx.update(|_, app| view.update(app, |v, cx| v.append(orbit_points(), cx)));
    settle(visual_cx);
    visual_cx.update(|window, app| {
        view.update(app, |v, cx| {
            v.focus_mode_button(OrbitMode::Table, window, cx)
        })
    });
    settle(visual_cx);
    (view, visual_cx)
}

#[gpui_kit::test]
fn orbit_tab_and_shift_tab_reach_the_playback_controls(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let table = focused(cx);
    assert!(table.is_some());
    // The playback row shows once the cursor is set: step to the first epoch.
    press(cx, ".");

    // Data table -> Play.
    press(cx, "tab");
    assert_ne!(focused(cx), table, "Tab moves on to the playback row");
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    let playing = cx.update(|_, app| view.read(app).playback().is_playing());
    assert!(
        playing,
        "Enter on the first playback control starts playback"
    );

    // Back again: Play -> Data table -> Reset view -> Replay.
    press(cx, "shift-tab");
    assert_eq!(focused(cx), table, "Shift+Tab returns to Data table");
    press(cx, "shift-tab");
    let reset = focused(cx);
    assert_ne!(reset, table, "Shift+Tab moves on to Reset view");
    press(cx, "shift-tab");
    assert_ne!(focused(cx), reset, "Shift+Tab moves on to Replay");
}

/// Replay starts playback from the keyboard, and Stop takes the row away and leaves the
/// focus on Replay.
#[gpui_kit::test]
fn replay_shows_the_playback_row_and_stop_returns_to_it(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    assert!(!has(cx, "playback-play"), "no playback row before a replay");
    press(cx, "shift-tab");
    press(cx, "shift-tab");
    let replay = focused(cx);
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    assert!(cx.update(|_, app| view.read(app).playback().is_playing()));
    assert!(has(cx, "playback-play"), "the row shows while replaying");

    // Replay -> Reset view -> Data table -> Play -> Stop.
    for _ in 0..4 {
        press(cx, "tab");
    }
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    assert_eq!(cx.update(|_, app| view.read(app).playback().cursor()), None);
    assert!(!has(cx, "playback-play"), "Stop takes the row away");
    assert_eq!(focused(cx), replay, "focus goes back to Replay");
}

// ---- Ground track ---------------------------------------------------------

fn ground_points(from: usize, to: usize) -> Vec<GroundPoint> {
    (from..to)
        .map(|i| GroundPoint {
            object: "Sat".to_owned(),
            epoch: format!("t{i}"),
            latitude_deg: 0.0,
            longitude_deg: -90.0 + i as f64 * 0.5,
        })
        .collect()
}

/// A ground track with 30 points, and its Table button focused. The Table button is the
/// last one before the playback bar in tab order.
fn open_ground(cx: &mut TestAppContext) -> (Entity<GroundTrackView>, &mut VisualTestContext) {
    init(cx);
    let mut view: Option<Entity<GroundTrackView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(GroundTrackView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    let view = view.expect("view created");
    let names = vec!["Sat".to_owned()];
    visual_cx.update(|_, app| view.update(app, |v, cx| v.open("Track", &names, cx)));
    settle(visual_cx);
    visual_cx.update(|_, app| view.update(app, |v, cx| v.append(ground_points(0, 30), cx)));
    settle(visual_cx);
    visual_cx.update(|window, app| {
        view.update(app, |v, cx| {
            v.focus_mode_button(GroundMode::Table, window, cx)
        })
    });
    settle(visual_cx);
    (view, visual_cx)
}

#[gpui_kit::test]
fn ground_tab_and_shift_tab_reach_the_playback_controls(cx: &mut TestAppContext) {
    let (view, cx) = open_ground(cx);
    let table_button = focused(cx);
    assert!(table_button.is_some());

    // The playback row shows once the cursor is set: step to the first epoch.
    press(cx, ".");

    // Table button -> Play.
    press(cx, "tab");
    assert_ne!(focused(cx), table_button, "Tab leaves the Table button");
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    let playing = cx.update(|_, app| view.read(app).playback().is_playing());
    assert!(
        playing,
        "Enter on the first playback control starts playback"
    );

    // Play -> Table button.
    press(cx, "shift-tab");
    assert_eq!(
        focused(cx),
        table_button,
        "Shift+Tab returns to the Table button"
    );
}
