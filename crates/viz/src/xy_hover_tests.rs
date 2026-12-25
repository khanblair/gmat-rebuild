use engine_protocol::{PlotKind, PlotOpenFrame, XyPoint};
use gpui_kit::{Bounds, point, px, size};

use super::{Hover, nearest, pointer_share};
use crate::{axis::AxisRange, model::XyPlotModel};

/// Two passes over x from 0 to 10: a low one, then a high one.
fn two_passes() -> XyPlotModel {
    let mut model = XyPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Plot1".to_owned(),
        kind: PlotKind::Xy,
        curves: vec!["y".to_owned()],
        objects: Vec::new(),
        x_axis: "x".to_owned(),
        y_axis: "y".to_owned(),
    });
    let at = |x: f64, y: f64| XyPoint { x, y: vec![y] };
    model.append(vec![
        at(0.0, 0.0),
        at(10.0, 0.0),
        at(0.0, 10.0),
        at(10.0, 10.0),
    ]);
    model
}

#[test]
fn the_point_under_the_pointer_wins_over_an_earlier_pass() {
    let model = two_passes();
    let range = AxisRange::around(0.0, 10.0);
    let size = (100.0, 100.0);
    let mark = |pointer| nearest(&model, pointer, size, range);
    assert_eq!(mark((1.0, 0.1)), Some(Hover { row: 1, curve: 0 }));
    assert_eq!(mark((1.0, 0.9)), Some(Hover { row: 3, curve: 0 }));
    assert_eq!(mark((0.3, 0.9)), Some(Hover { row: 2, curve: 0 }));
}

#[test]
fn a_pointer_outside_the_area_marks_nothing() {
    let area = Bounds::new(point(px(10.0), px(10.0)), size(px(100.0), px(50.0)));
    assert_eq!(pointer_share(point(px(0.0), px(0.0)), area), None);
    let (x, y) = pointer_share(point(px(60.0), px(20.0)), area).expect("inside");
    assert!((x - 0.5).abs() < 1e-6 && (y - 0.8).abs() < 1e-6);
}
