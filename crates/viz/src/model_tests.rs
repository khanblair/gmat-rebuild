//! Unit tests for the XY plot data model.

use std::rc::Rc;

use engine_protocol::{PlotKind, PlotOpenFrame, XyPoint};

use super::{XyPlotModel, format_value};

fn model(curves: usize) -> XyPlotModel {
    XyPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Plot1".to_owned(),
        kind: PlotKind::Xy,
        curves: (0..curves).map(|i| format!("c{i}")).collect(),
        objects: Vec::new(),
        x_axis: "Time".to_owned(),
        y_axis: "Value".to_owned(),
    })
}

fn point(x: f64, y: &[f64]) -> XyPoint {
    XyPoint { x, y: y.to_vec() }
}

#[test]
fn empty_model_has_no_ranges_ticks_or_lines() {
    let plot = model(2);
    assert!(plot.is_empty());
    assert!(plot.x_axis().is_none());
    assert!(plot.y_axis().is_none());
    assert!(plot.x_ticks().is_empty());
    assert!(plot.y_ticks().is_empty());
    assert!(plot.lines(100).is_empty());
    assert_eq!(plot.cell(0, 0), None);
}

#[test]
fn one_point_gets_a_usable_range() {
    let mut plot = model(1);
    plot.append(vec![point(4.0, &[2.0])]);
    let x = plot.x_axis().expect("x range");
    let y = plot.y_axis().expect("y range");
    assert!(x.lo() < 4.0 && x.hi() > 4.0);
    assert!(y.lo() < 2.0 && y.hi() > 2.0);
    assert!(!plot.x_ticks().is_empty());
    let lines = plot.lines(50);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].runs.len(), 1);
}

#[test]
fn equal_values_do_not_panic_or_collapse() {
    let mut plot = model(1);
    plot.append((0..10).map(|_| point(1.0, &[5.0])).collect());
    let y = plot.y_axis().expect("y range");
    assert!(y.hi() > y.lo());
    assert!(plot.lines(20)[0].runs[0].iter().all(|v| v.value == 5.0));
}

#[test]
fn very_large_and_very_small_values_keep_finite_ranges() {
    let mut plot = model(1);
    plot.append(vec![
        point(-f64::MAX, &[f64::MIN_POSITIVE]),
        point(f64::MAX, &[1e-300]),
    ]);
    let x = plot.x_axis().expect("x range");
    assert!(x.lo().is_finite() && x.hi().is_finite());
    assert!(plot.x_ticks().iter().all(|t| t.fraction.is_finite()));
    assert!(
        plot.lines(200)[0].runs[0]
            .iter()
            .all(|v| v.value.is_finite())
    );
}

#[test]
fn nan_y_splits_the_line_and_no_segment_crosses_the_gap() {
    let mut plot = model(1);
    let points: Vec<XyPoint> = (0..11)
        .map(|i| {
            let y = if i == 5 { f64::NAN } else { i as f64 };
            point(i as f64, &[y])
        })
        .collect();
    plot.append(points);
    let lines = plot.lines(11);
    assert_eq!(lines[0].runs.len(), 2);
    let before = &lines[0].runs[0];
    let after = &lines[0].runs[1];
    assert!(before.iter().all(|v| v.column <= 4));
    assert!(after.iter().all(|v| v.column >= 6));
}

#[test]
fn nan_x_breaks_every_curve() {
    let mut plot = model(2);
    plot.append(vec![
        point(0.0, &[1.0, 1.0]),
        point(1.0, &[2.0, 2.0]),
        point(f64::NAN, &[3.0, 3.0]),
        point(3.0, &[4.0, 4.0]),
        point(4.0, &[5.0, 5.0]),
    ]);
    for curve in plot.lines(5).iter() {
        assert_eq!(curve.runs.len(), 2, "curve {}", curve.curve);
    }
}

#[test]
fn missing_curve_value_is_a_gap_for_that_curve_only() {
    let mut plot = model(2);
    plot.append(vec![
        point(0.0, &[1.0, 1.0]),
        point(1.0, &[2.0]),
        point(2.0, &[3.0, 3.0]),
    ]);
    let lines = plot.lines(3);
    assert_eq!(lines[0].runs.len(), 1, "curve 0 has a value at every x");
    assert_eq!(lines[1].runs.len(), 2, "curve 1 is missing at x = 1");
}

#[test]
fn table_cells_hold_exactly_the_values_that_came_in() {
    let values = [
        0.1,
        1.0 / 3.0,
        1e-300,
        -2.5e-7,
        f64::MAX,
        -f64::MIN_POSITIVE,
        123456789.123456,
    ];
    let mut plot = model(1);
    plot.append(
        values
            .iter()
            .map(|v| point(*v, &[*v * 2.0]))
            .collect::<Vec<_>>(),
    );
    for (row, value) in values.iter().enumerate() {
        assert_eq!(plot.cell(row, 0), Some(*value));
        assert_eq!(plot.cell(row, 1), Some(*value * 2.0));
        let shown = format_value(plot.cell(row, 0).expect("cell"));
        let parsed: f64 = shown.parse().expect("shown value parses");
        assert_eq!(parsed, *value, "row {row} shows {shown}");
    }
}

#[test]
fn missing_table_value_is_shown_as_no_value() {
    let mut plot = model(2);
    plot.append(vec![point(1.0, &[4.0])]);
    assert!(plot.cell(0, 2).expect("cell").is_nan());
    assert_eq!(format_value(f64::NAN), "no value");
}

#[test]
fn infinite_values_are_shown_as_inf_not_as_missing() {
    assert_eq!(format_value(f64::INFINITY), "inf");
    assert_eq!(format_value(f64::NEG_INFINITY), "-inf");
    let mut plot = model(1);
    plot.append(vec![point(f64::INFINITY, &[f64::NEG_INFINITY])]);
    assert_eq!(format_value(plot.cell(0, 0).expect("cell")), "inf");
    assert_eq!(format_value(plot.cell(0, 1).expect("cell")), "-inf");
}

#[test]
fn column_names_fall_back_when_missing() {
    let mut plot = XyPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "P".to_owned(),
        kind: PlotKind::Xy,
        curves: vec![String::new()],
        objects: Vec::new(),
        x_axis: String::new(),
        y_axis: String::new(),
    });
    plot.append(vec![point(1.0, &[1.0, 2.0])]);
    assert_eq!(plot.column_name(0), "X");
    assert_eq!(plot.column_name(1), "Curve 1");
    assert_eq!(plot.column_name(2), "Curve 2");
    assert_eq!(plot.column_count(), 3);
}

#[test]
fn lines_are_cached_until_points_or_width_change() {
    let mut plot = model(1);
    plot.append(vec![point(0.0, &[0.0]), point(1.0, &[1.0])]);
    let first = plot.lines(40);
    assert!(Rc::ptr_eq(&first, &plot.lines(40)));
    assert!(!Rc::ptr_eq(&first, &plot.lines(41)));
    plot.append(vec![point(2.0, &[2.0])]);
    assert!(!Rc::ptr_eq(&first, &plot.lines(41)));
}

#[test]
fn drawn_vertices_stay_bounded_for_one_hundred_thousand_points() {
    let width = 600;
    let mut plot = model(2);
    let points: Vec<XyPoint> = (0..100_000)
        .map(|i| {
            let x = i as f64;
            point(x, &[(x * 0.01).sin(), (x * 0.003).cos()])
        })
        .collect();
    plot.append(points);
    let lines = plot.lines(width);
    assert_eq!(lines.len(), 2);
    for curve in lines.iter() {
        assert_eq!(curve.runs.len(), 1);
        assert!(curve.runs[0].len() <= 4 * width);
    }
}

#[test]
fn every_column_keeps_its_lowest_and_highest_value() {
    let width = 100;
    let mut plot = model(1);
    let points: Vec<XyPoint> = (0..50_000)
        .map(|i| {
            let x = i as f64;
            let y = if i == 25_000 {
                1000.0
            } else if i == 25_001 {
                -1000.0
            } else {
                (x * 0.001).sin()
            };
            point(x, &[y])
        })
        .collect();
    plot.append(points);
    let lines = plot.lines(width);
    let vertices = &lines[0].runs[0];
    let spike_column = vertices
        .iter()
        .find(|v| v.value == 1000.0)
        .map(|v| v.column)
        .expect("spike kept");
    let low = vertices
        .iter()
        .find(|v| v.value == -1000.0)
        .expect("trough kept");
    assert_eq!(low.column, spike_column);
    let max = vertices
        .iter()
        .filter(|v| v.column == spike_column)
        .map(|v| v.value)
        .fold(f64::MIN, f64::max);
    assert_eq!(max, 1000.0);
}

#[test]
fn width_of_one_pixel_draws_a_single_column() {
    let mut plot = model(1);
    plot.append(vec![point(0.0, &[1.0]), point(9.0, &[2.0])]);
    let lines = plot.lines(1);
    assert!(lines[0].runs[0].iter().all(|v| v.column == 0));
}

#[test]
fn format_value_round_trips_and_uses_exponents_for_extremes() {
    assert_eq!(format_value(0.0), "0");
    assert_eq!(format_value(2.5), "2.5");
    assert_eq!(format_value(1e-300), "1e-300");
    let text = format_value(1.0 / 3.0);
    assert_eq!(text.parse::<f64>().expect("parses"), 1.0 / 3.0);
}
