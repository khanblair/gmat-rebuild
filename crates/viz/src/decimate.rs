//! Reduces XY samples to pixel columns for drawing.
//!
//! Each curve keeps, for every pixel column, the first, lowest, highest and
//! last value that landed in it. Drawing those four values per column keeps
//! the visible peaks and troughs, and the vertex count depends on the width
//! of the plot, not on the number of points.
//!
//! A [`Decimator`] keeps its columns between calls, so points added later only
//! cost work for those points.

use engine_protocol::XyPoint;

use crate::axis::AxisRange;

/// One drawn vertex: a pixel column and a data value for one curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// Pixel column, 0 at the left edge of the plot.
    pub column: usize,
    /// Data value on the y axis.
    pub value: f64,
}

/// The drawn line for one curve, split at gaps.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveLines {
    /// Index of the curve (its y value position in each point).
    pub curve: usize,
    /// Lines with no gap inside them. A gap starts a new run.
    pub runs: Vec<Vec<Vertex>>,
}

/// Values of one pixel column while samples are being added.
#[derive(Debug, Clone, Copy)]
struct Column {
    column: usize,
    first: f64,
    min: f64,
    max: f64,
    last: f64,
}

/// Builds the runs of one curve. `runs` holds the finished runs; `columns`
/// holds the run that is still open.
#[derive(Debug, Clone, Default)]
struct Builder {
    columns: Vec<Column>,
    runs: Vec<Vec<Vertex>>,
}

impl Builder {
    /// Adds a sample. Columns stay sorted, so samples out of x order still
    /// merge into the right column.
    fn sample(&mut self, column: usize, value: f64) {
        match self.columns.binary_search_by_key(&column, |c| c.column) {
            Ok(index) => {
                let entry = &mut self.columns[index];
                entry.min = entry.min.min(value);
                entry.max = entry.max.max(value);
                entry.last = value;
            }
            Err(index) => self.columns.insert(
                index,
                Column {
                    column,
                    first: value,
                    min: value,
                    max: value,
                    last: value,
                },
            ),
        }
    }

    /// Ends the current run, if it has any columns.
    fn gap(&mut self) {
        if self.columns.is_empty() {
            return;
        }
        let run = vertices(&self.columns);
        self.columns.clear();
        self.runs.push(run);
    }

    /// All runs so far, including the open one. Does not change the builder.
    fn runs(&self) -> Vec<Vec<Vertex>> {
        let mut runs = self.runs.clone();
        if !self.columns.is_empty() {
            runs.push(vertices(&self.columns));
        }
        runs
    }
}

/// Four vertices per column, in column order.
fn vertices(columns: &[Column]) -> Vec<Vertex> {
    let mut run = Vec::with_capacity(columns.len() * 4);
    for entry in columns {
        for value in [entry.first, entry.min, entry.max, entry.last] {
            run.push(Vertex {
                column: entry.column,
                value,
            });
        }
    }
    run
}

/// Drawing state for one x range and one plot width. Points are added in
/// arrival order; each call to [`Decimator::push`] visits only the points it
/// is given.
#[derive(Debug, Clone)]
pub struct Decimator {
    x: AxisRange,
    width: usize,
    builders: Vec<Builder>,
}

impl Decimator {
    /// An empty decimator for a plot `width` pixels wide over the range `x`.
    pub fn new(x: AxisRange, width: usize) -> Self {
        Self {
            x,
            width,
            builders: Vec::new(),
        }
    }

    /// The x range the columns were made for.
    pub fn x_range(&self) -> AxisRange {
        self.x
    }

    /// The plot width the columns were made for, in pixels.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Makes sure there is a builder for each of `curves` curves. A new
    /// builder starts empty, which matches points that came before it had no
    /// value for that curve.
    pub fn ensure_curves(&mut self, curves: usize) {
        while self.builders.len() < curves {
            self.builders.push(Builder::default());
        }
    }

    /// Adds points in arrival order. Returns the number of points visited,
    /// which is `points.len()`.
    pub fn push(&mut self, points: &[XyPoint]) -> usize {
        let last_column = self.width.saturating_sub(1) as f64;
        for point in points {
            let fraction = self.x.fraction(point.x);
            if !(point.x.is_finite() && fraction.is_finite()) {
                self.builders.iter_mut().for_each(Builder::gap);
                continue;
            }
            let column = (fraction * last_column).round().clamp(0.0, last_column) as usize;
            for (curve, builder) in self.builders.iter_mut().enumerate() {
                match point.y.get(curve).copied() {
                    Some(value) if value.is_finite() => builder.sample(column, value),
                    _ => builder.gap(),
                }
            }
        }
        points.len()
    }

    /// The drawn lines for everything pushed so far. Each curve is returned,
    /// even one with no drawn values.
    pub fn lines(&self) -> Vec<CurveLines> {
        self.builders
            .iter()
            .enumerate()
            .map(|(curve, builder)| CurveLines {
                curve,
                runs: builder.runs(),
            })
            .collect()
    }
}

/// Reduces `points` to drawn lines for `curves` curves on a plot `width` pixels wide.
///
/// A point with a non-finite x starts a new run on every curve. A point whose
/// y for a curve is missing or non-finite starts a new run on that curve.
pub fn decimate(points: &[XyPoint], curves: usize, x: AxisRange, width: usize) -> Vec<CurveLines> {
    let mut decimator = Decimator::new(x, width);
    decimator.ensure_curves(curves);
    decimator.push(points);
    decimator.lines()
}
