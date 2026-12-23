//! Plot data of one run: the plots the engine opens and the points it sends.
//!
//! Like [`crate::run_log`], the store is bounded and drops the oldest data
//! first, and it counts what it drops. Points are numbered from 1 for each
//! plot, and numbers are never reused, so a view can ask only for new points.
//! The data is held with the run in memory and is not saved in the record.

use std::collections::VecDeque;

use engine_protocol::{
    DisplaySnapshot, GroundTrackPoint, OrbitPoint, PlotEndFrame, PlotKind, PlotOpenFrame,
    PlotPointsFrame, ViewOptions, XyPoint,
};

use crate::run_plots_grid::{
    GridShape, bound_display, bound_ground, display_values, grid_shape, ground_values,
};
use crate::runs::{MAX_NAME_CHARS, truncate_chars};

/// Most plots opened in one run. Later opens are refused and counted.
pub const MAX_PLOTS: usize = 64;
/// Most points kept for one run, over all its plots together.
pub const MAX_PLOT_POINTS: usize = 100_000;
/// Most curve values kept for one run, over all its plots together. An XY
/// point counts its x value and each of its y values. An orbit point counts
/// its epoch, position, velocity and optional reference vectors.
pub const MAX_PLOT_VALUES: usize = 1_000_000;
/// Most curve or object names kept for one plot. Later names are counted.
pub const MAX_PLOT_NAMES: usize = 64;

/// Values in one orbit point before optional reference vectors.
const ORBIT_POINT_VALUES: usize = 7;

/// One kept sample of a plot.
#[derive(Debug, Clone, PartialEq)]
pub enum PlotSample {
    Xy(XyPoint),
    Orbit(OrbitPoint),
    Ground(GroundTrackPoint),
    Display(DisplaySnapshot),
}

/// A kept point with its number. Numbers start at 1 for each plot.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotPoint {
    pub number: u64,
    pub sample: PlotSample,
}

/// What a view needs to know about one plot.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotSummary {
    /// Identifies the plot within its run. Ids start at 1 and are never reused.
    pub id: u64,
    pub name: String,
    pub kind: PlotKind,
    pub curves: Vec<String>,
    pub objects: Vec<String>,
    pub x_axis: String,
    pub y_axis: String,
    /// True once the engine has ended the plot.
    pub ended: bool,
    /// Points dropped for a bound, or sent after the plot ended.
    pub dropped: u64,
    /// Curve or object names dropped for the name bound.
    pub names_dropped: u64,
    /// Points the host itself dropped, as its end frame reports. Set when the plot ends, else 0.
    pub host_dropped: u64,
    /// Number of the newest point accepted, or 0 when none was.
    pub last_point: u64,
    /// Ground track: satellites the open states, cut to the cap. Zero for other kinds.
    pub satellites: u64,
    /// Data display: table rows the open states, cut to the cap. Zero for other kinds.
    pub max_rows: u64,
    /// Data display: table columns the open states, cut to the cap. Zero for other kinds.
    pub max_cols: u64,
    /// Orbit view and ground track: the body the points are centred on, as the engine
    /// reported it. None when the engine reported no body, and for other kinds.
    pub central_body: Option<String>,
    /// Orbit view: the switches and camera the script set. None when the engine sent none.
    pub view: Option<ViewOptions>,
    /// Satellites or cells cut for a bound, over the run. Points cut for a bound are
    /// counted in `dropped`.
    pub dropped_detail: u64,
}

/// The plots of one run, with the run-wide counts that have no plot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunPlotList {
    pub plots: Vec<PlotSummary>,
    /// Opens refused for the plot bound.
    pub refused_plots: u64,
    /// Points for a plot that was never opened, or whose open was refused.
    pub unplaced_points: u64,
}

/// The kept points of one plot after a given point number.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotPointsRead {
    pub plot: PlotSummary,
    /// Kept points in arrival order, with numbers after the one asked for.
    pub points: Vec<PlotPoint>,
}

/// One plot and its kept points.
#[derive(Debug)]
struct PlotEntry {
    summary: PlotSummary,
    points: VecDeque<PlotPoint>,
}

/// Bounded plot store of one run.
#[derive(Debug)]
pub struct RunPlots {
    plots: Vec<PlotEntry>,
    /// Plot index and value count of each kept point, oldest first.
    order: VecDeque<(usize, usize)>,
    values: usize,
    refused_plots: u64,
    unplaced_points: u64,
}

impl RunPlots {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            plots: Vec::new(),
            order: VecDeque::new(),
            values: 0,
            refused_plots: 0,
            unplaced_points: 0,
        }
    }

    /// Opens a plot. A repeated open of a plot that is still open changes
    /// nothing. An open after the plot ended starts a new plot.
    pub fn open(&mut self, frame: &PlotOpenFrame) {
        if let Some(index) = self.find(&frame.name, frame.kind)
            && !self.plots[index].summary.ended
        {
            return;
        }
        if self.plots.len() >= MAX_PLOTS {
            self.refused_plots += 1;
            return;
        }
        let mut names_dropped = 0;
        let curves = kept_names(&frame.curves, &mut names_dropped);
        let objects = kept_names(&frame.objects, &mut names_dropped);
        let shape = grid_shape(frame);
        let summary = PlotSummary {
            id: self.plots.len() as u64 + 1,
            name: truncate_chars(&frame.name, MAX_NAME_CHARS),
            kind: frame.kind,
            curves,
            objects,
            x_axis: truncate_chars(&frame.x_axis, MAX_NAME_CHARS),
            y_axis: truncate_chars(&frame.y_axis, MAX_NAME_CHARS),
            ended: false,
            dropped: 0,
            names_dropped,
            host_dropped: 0,
            last_point: 0,
            satellites: shape.satellites,
            max_rows: shape.max_rows,
            max_cols: shape.max_cols,
            central_body: frame.central_body.clone(),
            view: frame.view,
            dropped_detail: 0,
        };
        self.plots.push(PlotEntry {
            summary,
            points: VecDeque::new(),
        });
    }

    /// Adds the points of one frame to the plot they name. Points for a plot
    /// that was never opened, or was refused, are counted as unplaced.
    pub fn points(&mut self, frame: &PlotPointsFrame) {
        let (name, kind) = match frame {
            PlotPointsFrame::Xy { name, .. } => (name, PlotKind::Xy),
            PlotPointsFrame::OrbitView { name, .. } => (name, PlotKind::OrbitView),
            PlotPointsFrame::GroundTrack { name, .. } => (name, PlotKind::GroundTrack),
            PlotPointsFrame::DataDisplay { name, .. } => (name, PlotKind::DataDisplay),
        };
        let Some(index) = self.find(name, kind) else {
            self.unplaced_points += frame_len(frame) as u64;
            return;
        };
        match frame {
            PlotPointsFrame::Xy { points, .. } => {
                for point in points {
                    let values = 1 + point.y.len();
                    self.push(index, PlotSample::Xy(point.clone()), values);
                }
            }
            PlotPointsFrame::OrbitView { points, .. } => self.orbit_points(index, points),
            PlotPointsFrame::GroundTrack { points, .. } => self.ground_points(index, points),
            PlotPointsFrame::DataDisplay { points, .. } => self.display_points(index, points),
        }
    }

    /// Keeps the orbit points of a frame, counting their reference numbers toward the run limit.
    fn orbit_points(&mut self, index: usize, points: &[OrbitPoint]) {
        for point in points {
            let reference_values = point.reference.map_or(0, |reference| {
                3 * usize::from(reference.sun.is_some())
                    + 3 * usize::from(reference.ecliptic_normal.is_some())
            });
            let sample = PlotSample::Orbit(OrbitPoint {
                epoch: point.epoch,
                object: truncate_chars(&point.object, MAX_NAME_CHARS),
                position: point.position,
                velocity: point.velocity,
                reference: point.reference,
            });
            self.push(index, sample, ORBIT_POINT_VALUES + reference_values);
        }
    }

    /// Keeps the ground track points of a frame within the caps, and counts the rest.
    fn ground_points(&mut self, index: usize, points: &[GroundTrackPoint]) {
        let bound = bound_ground(points);
        let summary = &mut self.plots[index].summary;
        summary.dropped += bound.dropped_points;
        summary.dropped_detail += bound.dropped_satellites;
        for point in bound.points {
            let values = ground_values(&point);
            self.push(index, PlotSample::Ground(point), values);
        }
    }

    /// Keeps the newest data display snapshot of a frame within the caps, and counts the rest.
    fn display_points(&mut self, index: usize, points: &[DisplaySnapshot]) {
        let shape = GridShape {
            satellites: 0,
            max_rows: self.plots[index].summary.max_rows,
            max_cols: self.plots[index].summary.max_cols,
        };
        let bound = bound_display(points, shape);
        let summary = &mut self.plots[index].summary;
        summary.dropped += bound.dropped_points;
        summary.dropped_detail += bound.dropped_cells;
        if let Some(snapshot) = bound.snapshot {
            let values = display_values(&snapshot);
            self.push(index, PlotSample::Display(snapshot), values);
        }
    }

    /// Marks the plot as ended and keeps the host's own drop count. An end for
    /// a plot that is not open does nothing.
    pub fn end(&mut self, frame: &PlotEndFrame) {
        if let Some(index) = self.find(&frame.name, frame.kind) {
            let summary = &mut self.plots[index].summary;
            summary.ended = true;
            summary.host_dropped = frame.dropped_points;
        }
    }

    /// Adds one point to a plot, then drops the oldest kept points until both
    /// run bounds hold. A point after the end, or too large for the value
    /// bound, is counted as dropped and never kept.
    fn push(&mut self, index: usize, sample: PlotSample, values: usize) {
        let entry = &mut self.plots[index];
        if entry.summary.ended || values > MAX_PLOT_VALUES {
            entry.summary.dropped += 1;
            return;
        }
        entry.summary.last_point += 1;
        let number = entry.summary.last_point;
        entry.points.push_back(PlotPoint { number, sample });
        self.order.push_back((index, values));
        self.values += values;
        while self.order.len() > MAX_PLOT_POINTS || self.values > MAX_PLOT_VALUES {
            self.evict_oldest();
        }
    }

    /// Drops the oldest kept point of the run. Each plot keeps its points in
    /// arrival order, so the oldest one of the plot named in `order` is the front.
    fn evict_oldest(&mut self) {
        let Some((index, values)) = self.order.pop_front() else {
            return;
        };
        let entry = &mut self.plots[index];
        entry.points.pop_front();
        entry.summary.dropped += 1;
        self.values -= values;
    }

    /// The most recent plot with this name and kind. Plots are never removed.
    fn find(&self, name: &str, kind: PlotKind) -> Option<usize> {
        let name = truncate_chars(name, MAX_NAME_CHARS);
        self.plots
            .iter()
            .rposition(|entry| entry.summary.kind == kind && entry.summary.name == name)
    }

    /// Every plot of the run, with the counts that belong to no plot.
    #[must_use]
    pub fn list(&self) -> RunPlotList {
        RunPlotList {
            plots: self
                .plots
                .iter()
                .map(|entry| entry.summary.clone())
                .collect(),
            refused_plots: self.refused_plots,
            unplaced_points: self.unplaced_points,
        }
    }

    /// One plot's kept points numbered after `after_point`. Pass 0 for all.
    /// `None` when no plot of this run has `plot_id`.
    #[must_use]
    pub fn points_after(&self, plot_id: u64, after_point: u64) -> Option<PlotPointsRead> {
        let index = usize::try_from(plot_id.checked_sub(1)?).ok()?;
        let entry = self.plots.get(index)?;
        let start = entry
            .points
            .partition_point(|point| point.number <= after_point);
        Some(PlotPointsRead {
            plot: entry.summary.clone(),
            points: entry.points.range(start..).cloned().collect(),
        })
    }
}

impl Default for RunPlots {
    fn default() -> Self {
        Self::new()
    }
}

/// Keeps the first `MAX_PLOT_NAMES` names, each cut to the name length, and
/// counts the rest.
fn kept_names(names: &[String], dropped: &mut u64) -> Vec<String> {
    *dropped += names.len().saturating_sub(MAX_PLOT_NAMES) as u64;
    names
        .iter()
        .take(MAX_PLOT_NAMES)
        .map(|name| truncate_chars(name, MAX_NAME_CHARS))
        .collect()
}

fn frame_len(frame: &PlotPointsFrame) -> usize {
    match frame {
        PlotPointsFrame::Xy { points, .. } => points.len(),
        PlotPointsFrame::OrbitView { points, .. } => points.len(),
        PlotPointsFrame::GroundTrack { points, .. } => points.len(),
        PlotPointsFrame::DataDisplay { points, .. } => points.len(),
    }
}
