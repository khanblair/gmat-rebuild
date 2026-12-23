//! Window tests for odd XY plot data: one point, equal values, extreme ranges,
//! and NaN or infinite values. Each must paint without a panic and show a
//! clear state.

use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame, XyPoint};
use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root, px, size,
    test::TestWindowExt as _,
};
use viz::XyPlotView;

fn open_frame() -> PlotOpenFrame {
    PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Edge plot".to_owned(),
        kind: PlotKind::Xy,
        curves: vec!["A".to_owned(), "B".to_owned()],
        objects: Vec::new(),
        x_axis: "Time".to_owned(),
        y_axis: "Value".to_owned(),
    }
}

fn frame(points: Vec<(f64, f64, f64)>) -> PlotPointsFrame {
    PlotPointsFrame::Xy {
        name: "Edge plot".to_owned(),
        points: points
            .into_iter()
            .map(|(x, a, b)| XyPoint { x, y: vec![a, b] })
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

/// Opens the plot, adds the points, ends it, and renders. Returns the view.
fn plot_with(
    cx: &mut TestAppContext,
    points: Vec<(f64, f64, f64)>,
) -> (Entity<XyPlotView>, &mut VisualTestContext) {
    let (view, cx) = open_view(cx);
    cx.update(|_, app| view.update(app, |v, cx| v.open(open_frame(), cx)));
    settle(cx);
    cx.update(|_, app| view.update(app, |v, cx| v.append(frame(points), cx)));
    settle(cx);
    let end = PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: "Edge plot".to_owned(),
        kind: PlotKind::Xy,
        dropped_points: 0,
    };
    cx.update(|_, app| view.update(app, |v, cx| v.end(end, cx)));
    settle(cx);
    (view, cx)
}

fn has_element(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn status_line(cx: &mut VisualTestContext, view: &Entity<XyPlotView>) -> String {
    cx.update(|_, app| view.read(app).state().status_line())
}

#[gpui_kit::test]
fn one_point_paints_a_plot(cx: &mut TestAppContext) {
    let (view, cx) = plot_with(cx, vec![(4.0, 2.0, 1.0)]);
    assert!(has_element(cx, "xy-plot-canvas"));
    assert_eq!(status_line(cx, &view), "1 point");
}

#[gpui_kit::test]
fn equal_x_and_equal_y_paint_a_plot(cx: &mut TestAppContext) {
    let same_x: Vec<_> = (0..50).map(|_| (1.0, 3.0, 3.0)).collect();
    let (view, cx) = plot_with(cx, same_x);
    assert!(has_element(cx, "xy-plot-canvas"), "equal x");
    assert_eq!(status_line(cx, &view), "50 points");
}

#[gpui_kit::test]
fn extreme_and_tiny_ranges_paint_a_plot(cx: &mut TestAppContext) {
    let (_view, cx) = plot_with(
        cx,
        vec![
            (-f64::MAX, f64::MIN_POSITIVE, 1e-300),
            (f64::MAX, -f64::MAX, 1e300),
            (0.0, 0.0, 0.0),
        ],
    );
    assert!(has_element(cx, "xy-plot-canvas"));
}

#[gpui_kit::test]
fn nan_and_infinite_values_paint_a_plot(cx: &mut TestAppContext) {
    let (view, cx) = plot_with(
        cx,
        vec![
            (0.0, 1.0, f64::NAN),
            (1.0, f64::INFINITY, 2.0),
            (f64::NAN, 3.0, 3.0),
            (f64::INFINITY, 4.0, f64::NEG_INFINITY),
            (4.0, 5.0, 5.0),
        ],
    );
    assert!(has_element(cx, "xy-plot-canvas"));
    assert!(!has_element(cx, "xy-plot-error"));
    assert_eq!(status_line(cx, &view), "5 points");
}

#[gpui_kit::test]
fn only_non_finite_x_paints_an_empty_plot(cx: &mut TestAppContext) {
    let (view, cx) = plot_with(cx, vec![(f64::NAN, 1.0, 2.0), (f64::INFINITY, 3.0, 4.0)]);
    assert!(has_element(cx, "xy-plot-canvas"), "no panic, plot stays");
    assert_eq!(status_line(cx, &view), "2 points");
}

#[gpui_kit::test]
fn a_plot_with_no_values_paints_a_plot(cx: &mut TestAppContext) {
    let (_view, cx) = plot_with(cx, Vec::new());
    assert!(has_element(cx, "xy-plot-canvas"));
}
