//! Drawing data after appends. The work for an append follows its new points,
//! a full rebuild happens only when the width or the x range changes, and the
//! drawing data always equals a fresh build over the same points.

use engine_protocol::{PlotKind, PlotOpenFrame, XyPoint};
use viz::XyPlotModel;
use viz::decimate::decimate;

fn model(curves: usize) -> XyPlotModel {
    XyPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Append plot".to_owned(),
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

/// Points with x = `from`, `from + 1`, ... `to - 1`, two curves each.
fn ramp(from: usize, to: usize) -> Vec<XyPoint> {
    (from..to)
        .map(|i| {
            let t = i as f64;
            point(t, &[(t * 0.01).sin() * 100.0, (t * 0.003).cos()])
        })
        .collect()
}

/// Two points at x = -1 and x = 1e6. They make the first x range wide, so
/// later appends with x between them stay inside it.
fn anchors() -> Vec<XyPoint> {
    vec![point(-1.0, &[0.0, 0.0]), point(1.0e6, &[0.0, 0.0])]
}

/// Mixed input: x out of order, x of NaN and infinity, y of NaN and infinity,
/// and rows with only one y value.
fn messy(start: usize, count: usize) -> Vec<XyPoint> {
    (start..start + count)
        .map(|i| {
            let x = match i % 97 {
                0 => f64::NAN,
                1 => f64::INFINITY,
                2 => f64::NEG_INFINITY,
                _ => {
                    let base = (((i * 7919) % 4001) as f64) * 0.37;
                    if i % 1000 == 999 {
                        base + 5_000.0
                    } else {
                        base
                    }
                }
            };
            let y0 = match i % 53 {
                0 => f64::NAN,
                1 => f64::INFINITY,
                2 => f64::NEG_INFINITY,
                _ => (i as f64 * 0.02).sin() * 50.0,
            };
            if i % 13 == 5 {
                point(x, &[y0])
            } else {
                point(x, &[y0, (i as f64 * 0.1).cos()])
            }
        })
        .collect()
}

/// Drawing data for `width` must equal a fresh build over every stored point,
/// at the x range the model is using now.
fn assert_matches_fresh(plot: &XyPlotModel, stored: &[XyPoint], width: usize) {
    let x = plot.x_axis().expect("x range");
    let fresh = decimate(stored, plot.curve_count(), x, width);
    let drawn = plot.lines(width);
    assert_eq!(*drawn, fresh, "drawing data at width {width}");
}

#[test]
fn an_append_visits_only_its_new_points() {
    for stored in [1_000usize, 100_000] {
        let mut plot = model(2);
        let mut first = anchors();
        first.extend(ramp(0, stored));
        plot.append(first);
        let _ = plot.lines(900);
        for new in [1usize, 100] {
            let before = plot.draw_visits();
            plot.append(ramp(stored, stored + new));
            let _ = plot.lines(900);
            assert_eq!(
                plot.draw_visits() - before,
                new as u64,
                "{new} new points with {stored} stored"
            );
        }
    }
}

#[test]
fn a_repaint_with_no_new_points_visits_nothing() {
    let mut plot = model(2);
    plot.append(anchors());
    plot.append(ramp(0, 1_000));
    let _ = plot.lines(900);
    let before = plot.draw_visits();
    let _ = plot.lines(900);
    assert_eq!(plot.draw_visits(), before);
}

#[test]
fn a_width_change_rebuilds_from_the_first_point() {
    let mut plot = model(2);
    let mut first = anchors();
    first.extend(ramp(0, 1_000));
    plot.append(first);
    let _ = plot.lines(900);
    let total = plot.len() as u64;
    let before = plot.draw_visits();
    let _ = plot.lines(450);
    assert_eq!(plot.draw_visits() - before, total, "width change rebuilds");
    plot.append(ramp(1_000, 1_010));
    let before = plot.draw_visits();
    let _ = plot.lines(450);
    assert_eq!(
        plot.draw_visits() - before,
        10,
        "same width, new points only"
    );
}

#[test]
fn growing_past_the_x_range_rebuilds_and_leaves_headroom() {
    let mut plot = model(2);
    let mut first = anchors();
    first.extend(ramp(0, 1_000));
    plot.append(first);
    let _ = plot.lines(900);

    let before = plot.draw_visits();
    plot.append(vec![point(2.0e6, &[1.0, 1.0])]);
    let _ = plot.lines(900);
    let total = plot.len() as u64;
    assert_eq!(plot.draw_visits() - before, total, "growth rebuilds");
    let x = plot.x_axis().expect("x range");
    assert!(x.hi() > 2.0e6, "headroom past the new point");

    let before = plot.draw_visits();
    plot.append(
        (0..50)
            .map(|k| point(2.0e6 + 1.0 + k as f64, &[2.0, 2.0]))
            .collect(),
    );
    let _ = plot.lines(900);
    assert_eq!(
        plot.draw_visits() - before,
        50,
        "inside the headroom: no rebuild"
    );
}

#[test]
fn a_time_series_rebuilds_only_a_few_times() {
    let mut plot = model(1);
    plot.append(
        (0..1_000)
            .map(|i| point(i as f64, &[(i as f64 * 0.05).sin()]))
            .collect(),
    );
    let _ = plot.lines(600);
    let mut rebuilds = 0;
    for frame in 0..2_000 {
        let start = 1_000 + frame * 100;
        let before = plot.draw_visits();
        plot.append(
            (start..start + 100)
                .map(|i| point(i as f64, &[(i as f64 * 0.05).sin()]))
                .collect(),
        );
        let _ = plot.lines(600);
        let visited = plot.draw_visits() - before;
        if visited == plot.len() as u64 {
            rebuilds += 1;
        } else {
            assert_eq!(visited, 100, "frame {frame} visits its new points only");
        }
    }
    assert!(rebuilds >= 1, "the range grew at least once");
    assert!(rebuilds <= 16, "{rebuilds} rebuilds over 2000 frames");
}

#[test]
fn in_order_appends_match_a_fresh_build() {
    let mut plot = model(2);
    let mut stored = Vec::new();
    let sizes = [1usize, 7, 250, 3, 1_000, 1, 40, 500];
    let widths = [300usize, 300, 300, 77, 77, 300, 300, 40];
    let mut next = 0;
    for (size, width) in sizes.iter().zip(widths) {
        let batch = ramp(next, next + size);
        next += size;
        stored.extend(batch.iter().cloned());
        plot.append(batch);
        assert_matches_fresh(&plot, &stored, width);
        assert_matches_fresh(&plot, &stored, width);
    }
}

#[test]
fn out_of_order_nan_and_infinite_input_matches_a_fresh_build() {
    let mut plot = model(2);
    let mut stored = Vec::new();
    let sizes = [5usize, 120, 1, 400, 33, 600, 2, 250];
    let widths = [200usize, 200, 200, 90, 90, 200, 200, 90];
    let mut start = 0;
    for (size, width) in sizes.iter().zip(widths) {
        let batch = messy(start, *size);
        start += size;
        stored.extend(batch.iter().cloned());
        plot.append(batch);
        assert_matches_fresh(&plot, &stored, width);
    }
    for (row, point) in stored.iter().enumerate() {
        assert_eq!(plot.cell(row, 0).expect("x").to_bits(), point.x.to_bits());
        for curve in 0..2 {
            let want = point.y.get(curve).copied().unwrap_or(f64::NAN);
            let shown = plot.cell(row, curve + 1).expect("y");
            assert_eq!(shown.to_bits(), want.to_bits(), "row {row} curve {curve}");
        }
    }
}

#[test]
fn a_single_point_batch_after_a_big_batch_matches_a_fresh_build() {
    let mut plot = model(2);
    let mut stored = ramp(0, 5_000);
    plot.append(stored.clone());
    assert_matches_fresh(&plot, &stored, 333);
    for i in 0..20 {
        let next = point(5_000.0 + i as f64, &[i as f64, -(i as f64)]);
        stored.push(next.clone());
        plot.append(vec![next]);
        assert_matches_fresh(&plot, &stored, 333);
    }
}
