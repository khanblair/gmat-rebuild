//! Turns a plot's summary and points into the frames its view takes, and hands them over.

use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::Context;

use super::{PlotView, PlotWorkspace, display, ground};

pub(super) fn open_frame(summary: &PlotSummary) -> PlotOpenFrame {
    PlotOpenFrame {
        name: summary.name.clone(),
        kind: summary.kind,
        curves: summary.curves.clone(),
        objects: summary.objects.clone(),
        x_axis: summary.x_axis.clone(),
        y_axis: summary.y_axis.clone(),
        satellites: summary.satellites,
        max_rows: summary.max_rows,
        max_cols: summary.max_cols,
        central_body: summary.central_body.clone(),
        view: summary.view,
    }
}

pub(super) fn points_frame(summary: &PlotSummary, points: &[PlotPoint]) -> PlotPointsFrame {
    let name = summary.name.clone();
    match summary.kind {
        PlotKind::Xy => PlotPointsFrame::Xy {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Xy(value) => Some(value),
                _ => None,
            }),
        },
        PlotKind::OrbitView => PlotPointsFrame::OrbitView {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Orbit(value) => Some(value),
                _ => None,
            }),
        },
        PlotKind::GroundTrack => PlotPointsFrame::GroundTrack {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Ground(value) => Some(value),
                _ => None,
            }),
        },
        PlotKind::DataDisplay => PlotPointsFrame::DataDisplay {
            name,
            points: kept_samples(points, |sample| match sample {
                PlotSample::Display(value) => Some(value),
                _ => None,
            }),
        },
    }
}

/// The samples of one kind, cloned from the points in arrival order.
fn kept_samples<T: Clone>(
    points: &[PlotPoint],
    pick: impl Fn(&PlotSample) -> Option<&T>,
) -> Vec<T> {
    points
        .iter()
        .filter_map(|point| pick(&point.sample).cloned())
        .collect()
}

pub(super) fn append_points(
    view: &PlotView,
    frame: PlotPointsFrame,
    summary: &PlotSummary,
    cx: &mut Context<PlotWorkspace>,
) {
    match view {
        PlotView::Xy(view) => {
            if let PlotPointsFrame::Xy { .. } = frame {
                view.update(cx, |view, cx| view.append(frame, cx));
            }
        }
        PlotView::Orbit(view) => {
            if let PlotPointsFrame::OrbitView { .. } = frame {
                view.update(cx, |view, cx| view.append(frame, cx));
            }
        }
        PlotView::Ground(view) => {
            ground::append(view, frame, &summary.objects, summary.satellites, cx)
        }
        PlotView::Display(view) => display::append(view, frame, cx),
    }
}

pub(super) fn open_view(view: &PlotView, frame: PlotOpenFrame, cx: &mut Context<PlotWorkspace>) {
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.open(frame, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.open(frame, cx)),
        PlotView::Ground(view) => ground::open(view, frame, cx),
        PlotView::Display(view) => display::open(view, frame, cx),
    }
}

pub(super) fn end_view(view: &PlotView, summary: &PlotSummary, cx: &mut Context<PlotWorkspace>) {
    if !summary.ended {
        return;
    }
    // A ground track also shows the points it cut for its bounds. XY and orbit views show
    // only the host's count, as before.
    let dropped_points = match summary.kind {
        PlotKind::GroundTrack => summary.host_dropped + summary.dropped,
        _ => summary.host_dropped,
    };
    let frame = PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: summary.name.clone(),
        kind: summary.kind,
        dropped_points,
    };
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.end(frame, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.end(frame, cx)),
        PlotView::Ground(view) => ground::end(view, frame, cx),
        PlotView::Display(view) => display::end(view, frame, cx),
    }
}
