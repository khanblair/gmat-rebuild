//! Window tests for the mouse on `XyPlotView`: the Plot and Table buttons, and
//! the hover and click on the plot canvas. The XY plot has no hover readout,
//! zoom, pan, reset or legend toggle, so the canvas must ignore the mouse.

use engine_protocol::{PlotKind, PlotOpenFrame, PlotPointsFrame, XyPoint};
use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, base::Root, px, size, test::TestWindowExt as _,
};
use viz::{ViewMode, XyPlotView};

fn open_frame() -> PlotOpenFrame {
    PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit altitude".to_owned(),
        kind: PlotKind::Xy,
        curves: vec!["Sat1".to_owned(), "Sat2".to_owned()],
        objects: Vec::new(),
        x_axis: "Time".to_owned(),
        y_axis: "Altitude".to_owned(),
    }
}

fn points(from: usize, to: usize) -> PlotPointsFrame {
    PlotPointsFrame::Xy {
        name: "Orbit altitude".to_owned(),
        points: (from..to)
            .map(|i| XyPoint {
                x: i as f64,
                y: vec![i as f64 * 2.0, (i as f64).sqrt()],
            })
            .collect(),
    }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn open_view(cx: &mut TestAppContext) -> (Entity<XyPlotView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut view: Option<Entity<XyPlotView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(XyPlotView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    (view.expect("view created"), visual_cx)
}

fn update_view(
    cx: &mut VisualTestContext,
    view: &Entity<XyPlotView>,
    change: impl FnOnce(&mut XyPlotView, &mut gpui_kit::Context<XyPlotView>),
) {
    cx.update(|_, app| view.update(app, change));
    settle(cx);
}

fn has_element(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

/// The centre of a named element, in window pixels.
fn centre_of(cx: &mut VisualTestContext, id: &'static str) -> Point<Pixels> {
    cx.update(|window, _| window.find(id).bounds().center())
}

/// A left click at the centre of a named element.
fn click_element(cx: &mut VisualTestContext, id: &'static str) {
    let at = centre_of(cx, id);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    settle(cx);
}

fn mode(cx: &mut VisualTestContext, view: &Entity<XyPlotView>) -> ViewMode {
    cx.update(|_, app| view.read(app).mode())
}

fn status_line(cx: &mut VisualTestContext, view: &Entity<XyPlotView>) -> String {
    cx.update(|_, app| view.read(app).state().status_line())
}

/// A view with 30 points open on the plot.
fn open_plot(cx: &mut TestAppContext) -> (Entity<XyPlotView>, &mut VisualTestContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    (view, cx)
}

/// Clicking the Table button shows the table; clicking the Plot button shows the plot again.
#[gpui_kit::test]
fn clicking_the_table_and_plot_buttons_switches_views(cx: &mut TestAppContext) {
    let (view, cx) = open_plot(cx);
    assert_eq!(mode(cx, &view), ViewMode::Plot);

    click_element(cx, "xy-plot-mode-table");
    assert_eq!(mode(cx, &view), ViewMode::Table);
    assert!(has_element(cx, "xy-plot-table"));
    assert!(!has_element(cx, "xy-plot-canvas"));

    click_element(cx, "xy-plot-mode-plot");
    assert_eq!(mode(cx, &view), ViewMode::Plot);
    assert!(has_element(cx, "xy-plot-canvas"));
    assert!(!has_element(cx, "xy-plot-table"));
}

/// Clicking a mode button keeps every point: switching views changes no data.
#[gpui_kit::test]
fn switching_views_with_the_mouse_keeps_every_point(cx: &mut TestAppContext) {
    let (view, cx) = open_plot(cx);
    let before = status_line(cx, &view);
    assert_eq!(before, "Streaming: 30 points");

    click_element(cx, "xy-plot-mode-table");
    click_element(cx, "xy-plot-mode-plot");
    assert_eq!(status_line(cx, &view), before);
}

/// Hovering over the plot canvas changes nothing: the XY plot has no hover readout.
#[gpui_kit::test]
fn hovering_the_plot_canvas_changes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open_plot(cx);
    let before = status_line(cx, &view);
    let at = centre_of(cx, "xy-plot-canvas");
    cx.simulate_mouse_move(at, Option::<MouseButton>::None, Modifiers::default());
    settle(cx);

    assert_eq!(mode(cx, &view), ViewMode::Plot);
    assert_eq!(status_line(cx, &view), before);
    assert!(has_element(cx, "xy-plot-canvas"));
}

/// A click on the plot canvas, in its middle and at its edge, changes nothing.
/// The canvas has no zoom, pan or legend toggle to trigger.
#[gpui_kit::test]
fn clicking_the_plot_canvas_changes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open_plot(cx);
    let before = status_line(cx, &view);
    let centre = centre_of(cx, "xy-plot-canvas");
    let edge = Point {
        x: centre.x + px(200.0),
        y: centre.y + px(100.0),
    };
    for at in [centre, edge] {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        settle(cx);
    }

    assert_eq!(mode(cx, &view), ViewMode::Plot);
    assert_eq!(status_line(cx, &view), before);
    assert!(has_element(cx, "xy-plot-canvas"));
}
