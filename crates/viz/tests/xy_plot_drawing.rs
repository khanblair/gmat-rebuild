//! Drawing data for XY plots: values read out after decimation equal the values
//! the caller gave, the drawn vertices stay bounded by the pixel width, and the
//! cost of building the drawing data is measured for 100,000 points.

use std::collections::HashSet;
use std::time::Instant;

use engine_protocol::{PlotKind, PlotOpenFrame, XyPoint};
use viz::{XyPlotModel, format_value};

const WIDTH: usize = 900;
const POINTS: usize = 100_000;

fn model(curves: usize) -> XyPlotModel {
    XyPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Big plot".to_owned(),
        kind: PlotKind::Xy,
        curves: (0..curves).map(|i| format!("c{i}")).collect(),
        objects: Vec::new(),
        x_axis: "Time".to_owned(),
        y_axis: "Value".to_owned(),
    })
}

/// Deterministic values with spikes, so decimation has peaks to keep.
fn value(i: usize, curve: usize) -> f64 {
    let t = i as f64;
    let base = (t * 0.013 + curve as f64).sin() * 1000.0;
    let spike = if i.is_multiple_of(997) {
        1e6 * (curve as f64 + 1.0)
    } else {
        0.0
    };
    base + spike + (i % 13) as f64 * 0.1 + 1.0 / 3.0
}

fn big_points(from: usize, to: usize) -> Vec<XyPoint> {
    (from..to)
        .map(|i| XyPoint {
            x: i as f64 * 0.5,
            y: vec![value(i, 0), value(i, 1)],
        })
        .collect()
}

#[test]
fn every_stored_value_reads_back_exactly() {
    let mut plot = model(2);
    let points = big_points(0, POINTS);
    plot.append(points.clone());
    for (row, point) in points.iter().enumerate().step_by(97) {
        assert_eq!(
            plot.point(row).expect("point").x.to_bits(),
            point.x.to_bits()
        );
        for (curve, given) in point.y.iter().enumerate() {
            let shown = plot.cell(row, curve + 1).expect("cell");
            assert_eq!(shown.to_bits(), given.to_bits(), "row {row}");
            let text = format_value(shown);
            let parsed: f64 = text.parse().expect("text parses");
            assert_eq!(parsed.to_bits(), given.to_bits(), "row {row} shows {text}");
        }
    }
}

#[test]
fn decimation_changes_the_drawing_never_the_readout() {
    let mut plot = model(2);
    let points = big_points(0, POINTS);
    plot.append(points.clone());
    let lines = plot.lines(WIDTH);
    for curve in lines.iter() {
        let input: HashSet<u64> = points.iter().map(|p| p.y[curve.curve].to_bits()).collect();
        let drawn = curve.runs.iter().flatten();
        for vertex in drawn.clone() {
            assert!(
                input.contains(&vertex.value.to_bits()),
                "drawn value {} is not one the caller gave",
                vertex.value
            );
        }
        let input_max = points
            .iter()
            .map(|p| p.y[curve.curve])
            .fold(f64::MIN, f64::max);
        let input_min = points
            .iter()
            .map(|p| p.y[curve.curve])
            .fold(f64::MAX, f64::min);
        let drawn_max = drawn.clone().map(|v| v.value).fold(f64::MIN, f64::max);
        let drawn_min = drawn.map(|v| v.value).fold(f64::MAX, f64::min);
        assert_eq!(drawn_max, input_max, "peak kept for curve {}", curve.curve);
        assert_eq!(
            drawn_min, input_min,
            "trough kept for curve {}",
            curve.curve
        );
    }
    // Every stored value is still there, unchanged, after drawing.
    assert_eq!(plot.len(), POINTS);
    assert_eq!(plot.cell(POINTS - 1, 1), Some(value(POINTS - 1, 0)));
}

#[test]
fn drawn_vertices_stay_bounded_by_the_pixel_width() {
    let mut plot = model(2);
    plot.append(big_points(0, POINTS));
    for curve in plot.lines(WIDTH).iter() {
        for run in &curve.runs {
            assert!(run.len() <= 4 * WIDTH, "run has {} vertices", run.len());
            let columns: Vec<usize> = run.iter().map(|v| v.column).collect();
            assert!(columns.windows(2).all(|w| w[0] <= w[1]), "columns in order");
            assert!(
                columns.iter().all(|c| *c < WIDTH),
                "columns inside the plot"
            );
        }
    }
}

#[test]
fn drawing_data_is_cached_until_points_or_width_change() {
    let mut plot = model(1);
    plot.append(big_points(0, 1000));
    let first = plot.lines(WIDTH);
    let again = plot.lines(WIDTH);
    assert!(
        std::rc::Rc::ptr_eq(&first, &again),
        "same width, no new points"
    );
    let narrower = plot.lines(WIDTH / 2);
    assert!(
        !std::rc::Rc::ptr_eq(&first, &narrower),
        "new width rebuilds"
    );
    plot.append(big_points(1000, 1001));
    let after = plot.lines(WIDTH / 2);
    assert!(
        !std::rc::Rc::ptr_eq(&narrower, &after),
        "new points rebuild"
    );
}

/// Paint cost: the time to build the drawing data for 100,000 points. The test
/// asserts on the size of the data, never on wall-clock time, so it cannot
/// fail on a slow machine. The timings are printed; run with `--nocapture`.
#[test]
fn paint_data_for_100000_points_is_bounded_and_timed() {
    let mut plot = model(2);
    let build = Instant::now();
    plot.append(big_points(0, POINTS));
    let append_ms = build.elapsed().as_secs_f64() * 1000.0;

    let first = Instant::now();
    let lines = plot.lines(WIDTH);
    let first_ms = first.elapsed().as_secs_f64() * 1000.0;
    let vertices: usize = lines.iter().flat_map(|c| c.runs.iter()).map(Vec::len).sum();
    assert!(
        vertices <= 2 * 4 * WIDTH,
        "{vertices} vertices for two curves"
    );

    // Frames that add one batch of points, then build the drawing data again.
    let frames = 60;
    let frame_start = Instant::now();
    for frame in 0..frames {
        plot.append(big_points(POINTS + frame * 100, POINTS + frame * 100 + 100));
        let drawn = plot.lines(WIDTH);
        assert!(
            drawn
                .iter()
                .all(|c| c.runs.iter().all(|r| r.len() <= 4 * WIDTH))
        );
    }
    let per_frame_ms = frame_start.elapsed().as_secs_f64() * 1000.0 / frames as f64;

    // Frames that repaint with no new points: the cache answers.
    let cached_start = Instant::now();
    for _ in 0..1000 {
        let _ = plot.lines(WIDTH);
    }
    let cached_us = cached_start.elapsed().as_secs_f64() * 1e6 / 1000.0;

    println!(
        "XY paint data, {POINTS} points, width {WIDTH}: append {append_ms:.2} ms, \
         first build {first_ms:.2} ms, {per_frame_ms:.2} ms per frame with 100 new points, \
         {cached_us:.2} us per cached repaint"
    );
}
