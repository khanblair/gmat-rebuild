//! Data model for one XY plot: every point that arrived, running axis ranges,
//! ticks, and the cached pixel-column lines used for drawing.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use engine_protocol::{PlotOpenFrame, XyPoint};

use crate::axis::{AxisRange, AxisTick};
use crate::decimate::{CurveLines, Decimator};

/// Share of a data span added past an edge that new data grew over.
const X_HEADROOM: f64 = 0.5;

/// Drawing state kept between paints. `sampled` counts the stored points the
/// decimator has seen, so an append only sends the points after it.
#[derive(Debug, Clone)]
struct DrawCache {
    decimator: Decimator,
    sampled: usize,
    lines: Rc<Vec<CurveLines>>,
}

/// One XY plot's data. Points are stored as they came in, so the table shows
/// exactly the engine's values.
#[derive(Debug, Clone)]
pub struct XyPlotModel {
    name: String,
    x_axis_name: String,
    y_axis_name: String,
    curves: Vec<String>,
    points: Vec<XyPoint>,
    /// Widest y list seen, so the table gets a column for every value.
    widest: usize,
    x_span: Option<(f64, f64)>,
    y_span: Option<(f64, f64)>,
    /// The highest finite value of each curve.
    peaks: Vec<Option<f64>>,
    /// The x of the last point, and whether any x was lower than the one before it.
    last_x: Option<f64>,
    went_back: bool,
    /// The x range for ticks and for drawing columns. It changes only when
    /// the data leaves it, so the drawing data stays valid between appends.
    x_range: Option<AxisRange>,
    dropped: u64,
    cache: RefCell<Option<DrawCache>>,
    /// Points the drawing code has visited, for tests of the work per append.
    visits: Cell<u64>,
}

impl XyPlotModel {
    /// Creates an empty model from the engine's plot-open frame.
    pub fn from_open(frame: &PlotOpenFrame) -> Self {
        Self {
            name: frame.name.clone(),
            x_axis_name: frame.x_axis.clone(),
            y_axis_name: frame.y_axis.clone(),
            curves: frame.curves.clone(),
            points: Vec::new(),
            widest: 0,
            x_span: None,
            y_span: None,
            peaks: Vec::new(),
            last_x: None,
            went_back: false,
            x_range: None,
            dropped: 0,
            cache: RefCell::new(None),
            visits: Cell::new(0),
        }
    }

    /// Plot name from the mission script.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// X axis name, or an empty string when the engine sent none.
    pub fn x_axis_name(&self) -> &str {
        &self.x_axis_name
    }

    /// Y axis name, or an empty string when the engine sent none.
    pub fn y_axis_name(&self) -> &str {
        &self.y_axis_name
    }

    /// Number of curves drawn: the names from the plot-open frame, or more if a point had more values.
    pub fn curve_count(&self) -> usize {
        self.curves.len().max(self.widest)
    }

    /// Number of table columns: x, then one per curve.
    pub fn column_count(&self) -> usize {
        self.curve_count() + 1
    }

    /// Table header for a column. Column 0 is x; column `n` is curve `n - 1`.
    pub fn column_name(&self, column: usize) -> String {
        if column == 0 {
            return non_empty(&self.x_axis_name, "X");
        }
        let curve = column - 1;
        match self.curves.get(curve) {
            Some(name) if !name.is_empty() => name.clone(),
            _ => format!("Curve {}", curve + 1),
        }
    }

    /// Number of points stored.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// True when no point has arrived.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Points dropped by the engine before they reached the view.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Records the dropped-point count from the plot-end frame.
    pub fn set_dropped(&mut self, dropped: u64) {
        self.dropped = dropped;
    }

    /// Points the drawing code has visited since the model was made. A repaint
    /// with no new points visits none. An append visits only its new points,
    /// unless the drawing data has to be rebuilt.
    pub fn draw_visits(&self) -> u64 {
        self.visits.get()
    }

    /// Stores new points and updates the running ranges.
    pub fn append(&mut self, points: Vec<XyPoint>) {
        for point in &points {
            if point.x.is_finite() {
                self.x_span = Some(extend(self.x_span, point.x));
            }
            for value in point.y.iter().copied().filter(|v| v.is_finite()) {
                self.y_span = Some(extend(self.y_span, value));
            }
            self.widest = self.widest.max(point.y.len());
            self.track(point);
        }
        self.points.extend(points);
        self.widen_x_range();
    }

    /// Keeps each curve's highest value, and notes an x that is lower than the one before.
    fn track(&mut self, point: &XyPoint) {
        if point.x.is_finite() {
            self.went_back |= self.last_x.is_some_and(|last| point.x < last);
            self.last_x = Some(point.x);
        }
        if self.peaks.len() < point.y.len() {
            self.peaks.resize(point.y.len(), None);
        }
        for (peak, value) in self.peaks.iter_mut().zip(&point.y) {
            if value.is_finite() {
                *peak = Some(peak.map_or(*value, |old| old.max(*value)));
            }
        }
    }

    /// The highest value of a curve.
    pub fn peak(&self, curve: usize) -> Option<f64> {
        self.peaks.get(curve).copied().flatten()
    }

    /// The value of a curve at the newest point.
    pub fn last_value(&self, curve: usize) -> Option<f64> {
        let value = *self.points.last()?.y.get(curve)?;
        value.is_finite().then_some(value)
    }

    /// True when the x value went back at some point, as it does when the engine plots
    /// more than one pass over the same time.
    pub fn x_goes_back(&self) -> bool {
        self.went_back
    }

    /// Every stored point, in arrival order.
    pub fn points(&self) -> &[XyPoint] {
        &self.points
    }

    /// Moves the x range only when the data has left it.
    fn widen_x_range(&mut self) {
        let Some((lo, hi)) = self.x_span else {
            return;
        };
        let inside = self
            .x_range
            .is_some_and(|range| range.lo() <= lo && hi <= range.hi());
        if !inside {
            self.x_range = Some(grown_x_range(self.x_range, lo, hi));
        }
    }

    /// The point at `row`, in arrival order.
    pub fn point(&self, row: usize) -> Option<&XyPoint> {
        self.points.get(row)
    }

    /// The value in a table cell: column 0 is x, column `n` is curve `n - 1`.
    /// Returns NaN for a missing value.
    pub fn cell(&self, row: usize, column: usize) -> Option<f64> {
        let point = self.points.get(row)?;
        if column == 0 {
            return Some(point.x);
        }
        Some(point.y.get(column - 1).copied().unwrap_or(f64::NAN))
    }

    /// X axis range, or None when no finite x has arrived. It may be wider
    /// than the data: once data grows past it, the range gets headroom.
    pub fn x_axis(&self) -> Option<AxisRange> {
        self.x_range
    }

    /// Y axis range, or None when no finite y has arrived.
    pub fn y_axis(&self) -> Option<AxisRange> {
        self.y_span.map(|(lo, hi)| AxisRange::around(lo, hi))
    }

    /// Labelled x ticks, empty when there is no x range.
    pub fn x_ticks(&self) -> Vec<AxisTick> {
        self.x_axis().map(|range| range.ticks()).unwrap_or_default()
    }

    /// Labelled y ticks, empty when there is no y range.
    pub fn y_ticks(&self) -> Vec<AxisTick> {
        self.y_axis().map(|range| range.ticks()).unwrap_or_default()
    }

    /// Drawn lines for a plot `width` pixels wide.
    ///
    /// The result is cached. New points are sampled into the cached columns
    /// as they arrive. The cache is rebuilt from the first point only when the
    /// width or the x range changes.
    /// Each curve has at most four vertices per pixel column in each run.
    pub fn lines(&self, width: usize) -> Rc<Vec<CurveLines>> {
        let Some(x) = self.x_range else {
            return Rc::new(Vec::new());
        };
        let mut cache = self.cache.borrow_mut();
        let mut state = match cache.take() {
            Some(state) if state.decimator.width() == width && state.decimator.x_range() == x => {
                state
            }
            _ => DrawCache {
                decimator: Decimator::new(x, width),
                sampled: 0,
                lines: Rc::new(Vec::new()),
            },
        };
        if state.sampled < self.points.len() {
            state.decimator.ensure_curves(self.curve_count());
            let visited = state.decimator.push(&self.points[state.sampled..]);
            self.visits.set(self.visits.get() + visited as u64);
            state.sampled = self.points.len();
            state.lines = Rc::new(state.decimator.lines());
        }
        let lines = Rc::clone(&state.lines);
        *cache = Some(state);
        lines
    }
}

/// The x range after data grew to reach `lo` and `hi`. The first range is
/// exact. A later one adds headroom past each edge the data grew over, so a
/// live plot rebuilds its drawing data only now and then.
fn grown_x_range(current: Option<AxisRange>, lo: f64, hi: f64) -> AxisRange {
    let Some(old) = current else {
        return AxisRange::around(lo, hi);
    };
    let span = hi - lo;
    if !span.is_finite() {
        return AxisRange::around(lo, hi);
    }
    let pad = span * X_HEADROOM;
    let new_lo = if lo < old.lo() {
        (lo - pad).max(-f64::MAX)
    } else {
        old.lo()
    };
    let new_hi = if hi > old.hi() {
        (hi + pad).min(f64::MAX)
    } else {
        old.hi()
    };
    AxisRange::around(new_lo, new_hi)
}

/// Text for a table value. Finite values print with enough digits to read back
/// as the same number. Infinities print as "inf" or "-inf". A missing value
/// (NaN) prints as "no value".
pub fn format_value(value: f64) -> String {
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    if !value.is_finite() {
        return "no value".to_owned();
    }
    let magnitude = value.abs();
    if value != 0.0 && !(1e-4..1e15).contains(&magnitude) {
        format!("{value:e}")
    } else {
        format!("{value}")
    }
}

fn extend(span: Option<(f64, f64)>, value: f64) -> (f64, f64) {
    match span {
        Some((lo, hi)) => (lo.min(value), hi.max(value)),
        None => (value, value),
    }
}

fn non_empty(text: &str, fallback: &str) -> String {
    if text.is_empty() {
        fallback.to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
