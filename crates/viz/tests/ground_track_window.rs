//! Window tests for `GroundTrackView`: each state, the mode switch, Tab order,
//! the table keys, the stations and the map image.

use std::path::PathBuf;

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, px, size, test::TestWindowExt as _,
};
use viz::{GroundMode, GroundPoint, GroundStation, GroundTrackView};

fn objects() -> Vec<String> {
    vec!["Sat".to_owned()]
}

fn points(from: usize, to: usize) -> Vec<GroundPoint> {
    (from..to)
        .map(|i| GroundPoint {
            object: "Sat".to_owned(),
            epoch: format!("{i}"),
            latitude_deg: 40.0 * (i as f64 * 0.05).sin(),
            longitude_deg: -180.0 + (i as f64 * 0.7) % 360.0,
        })
        .collect()
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn open_view(cx: &mut TestAppContext) -> (Entity<GroundTrackView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut view: Option<Entity<GroundTrackView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(GroundTrackView::new);
        view = Some(entity.clone());
        gpui_kit::base::Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    (view.expect("view created"), visual_cx)
}

fn update_view(
    cx: &mut VisualTestContext,
    view: &Entity<GroundTrackView>,
    change: impl FnOnce(&mut GroundTrackView, &mut gpui_kit::Context<GroundTrackView>),
) {
    cx.update(|_, app| view.update(app, change));
    settle(cx);
}

fn has_element(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn focus_mode(cx: &mut VisualTestContext, view: &Entity<GroundTrackView>, mode: GroundMode) {
    cx.update(|window, app| {
        view.update(app, |v, cx| v.focus_mode_button(mode, window, cx));
    });
    settle(cx);
}

fn focused_id(cx: &mut VisualTestContext) -> Option<gpui_kit::FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

fn open_with_points(cx: &mut VisualTestContext, view: &Entity<GroundTrackView>, count: usize) {
    update_view(cx, view, |v, cx| v.open("Track", &objects(), cx));
    update_view(cx, view, |v, cx| v.append(points(0, count), cx));
}

#[gpui_kit::test]
fn empty_state_asks_for_a_mission_run(cx: &mut TestAppContext) {
    let (_view, cx) = open_view(cx);
    assert!(has_element(cx, "ground-track-empty"));
    assert!(!has_element(cx, "ground-track"));
}

#[gpui_kit::test]
fn streaming_state_shows_the_map_before_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 50);
    assert!(has_element(cx, "ground-track"));
    assert!(has_element(cx, "ground-track-map"));
    assert!(!has_element(cx, "ground-track-empty"));
    assert!(!has_element(cx, "ground-track-error"));
}

#[gpui_kit::test]
fn filled_state_keeps_the_map_after_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 500);
    update_view(cx, &view, |v, cx| v.end("Track", 3, cx));
    assert!(has_element(cx, "ground-track-map"));
    let status = cx.update(|_, app| view.read(app).state().status_line());
    assert_eq!(status, "500 points, 3 points dropped");
}

#[gpui_kit::test]
fn error_state_replaces_the_map(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.fail("Engine stopped.".to_owned(), cx));
    assert!(has_element(cx, "ground-track-error"));
    assert!(!has_element(cx, "ground-track-map"));
}

/// Tab and Shift+Tab move between the Map and Table buttons through the Root wrapper.
#[gpui_kit::test]
fn tab_and_shift_tab_move_between_the_mode_buttons(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 30);
    focus_mode(cx, &view, GroundMode::Map);
    let map = focused_id(cx);

    cx.simulate_keystrokes("tab");
    settle(cx);
    let table = focused_id(cx);
    assert!(map.is_some() && table.is_some());
    assert_ne!(
        map, table,
        "Tab moves from the Map button to the Table button"
    );

    cx.simulate_keystrokes("shift-tab");
    settle(cx);
    assert_eq!(
        focused_id(cx),
        map,
        "Shift+Tab moves back to the Map button"
    );
}

/// Enter on the focused Table button switches to the table.
#[gpui_kit::test]
fn enter_on_the_table_button_switches_to_the_table(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 30);
    assert!(has_element(cx, "ground-track-map"));

    focus_mode(cx, &view, GroundMode::Table);
    cx.update(|window, app| window.press("enter", app));
    settle(cx);

    let mode = cx.update(|_, app| view.read(app).mode());
    assert_eq!(mode, GroundMode::Table);
    assert!(has_element(cx, "ground-track-table"));
    assert!(!has_element(cx, "ground-track-map"));
}

/// Arrow, Page, Home and End keys move the table cursor when the table has focus.
#[gpui_kit::test]
fn table_keys_move_the_row_cursor(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 100);
    focus_mode(cx, &view, GroundMode::Table);
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    cx.update(|window, app| {
        view.update(app, |v, cx| v.focus_table(window, cx));
    });
    settle(cx);

    let row = |cx: &mut VisualTestContext| cx.update(|_, app| view.read(app).selected_row());
    assert_eq!(row(cx), 0);
    for (key, expected) in [
        ("down", 1),
        ("down", 2),
        ("up", 1),
        ("pagedown", 21),
        ("pageup", 1),
        ("end", 99),
        ("down", 99),
        ("home", 0),
        ("up", 0),
    ] {
        cx.simulate_keystrokes(key);
        settle(cx);
        assert_eq!(row(cx), expected, "after {key}");
    }
}

/// A station longitude outside the range is wrapped when the stations are set.
#[gpui_kit::test]
fn stations_are_stored_with_their_longitude_wrapped(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| {
        v.set_stations(
            vec![GroundStation {
                name: "Kampala".to_owned(),
                latitude_deg: 0.3,
                longitude_deg: 220.0,
            }],
            cx,
        );
    });
    let stations = cx.update(|_, app| view.read(app).stations().to_vec());
    assert_eq!(stations.len(), 1);
    assert_eq!(stations[0].name, "Kampala");
    assert_eq!(stations[0].longitude_deg, -140.0);
}

/// A map image path that is not an image leaves the grid alone: the map still draws.
#[gpui_kit::test]
fn a_map_image_that_cannot_be_decoded_leaves_the_grid_alone(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 30);
    let path: PathBuf = std::env::temp_dir().join("viz-ground-track-not-an-image.jpg");
    std::fs::write(&path, b"this is not a jpeg").expect("test file written");
    update_view(cx, &view, |v, cx| v.set_map_image(Some(path.clone()), cx));
    cx.run_until_parked();
    settle(cx);
    let loaded = cx.update(|_, app| view.read(app).map_image_loaded());
    assert!(!loaded, "a file that is not an image is not loaded");
    assert!(has_element(cx, "ground-track-map"));
}

/// A missing map image file leaves the grid alone too.
#[gpui_kit::test]
fn a_missing_map_image_leaves_the_grid_alone(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    open_with_points(cx, &view, 30);
    let path = std::env::temp_dir().join("viz-ground-track-missing-file.png");
    update_view(cx, &view, |v, cx| v.set_map_image(Some(path.clone()), cx));
    cx.run_until_parked();
    settle(cx);
    let loaded = cx.update(|_, app| view.read(app).map_image_loaded());
    assert!(!loaded);
    assert!(has_element(cx, "ground-track-map"));
}
