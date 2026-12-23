//! Numbers per plot for the view snapshot, summed from the points the window draws.
//!
//! The window feeds every batch to its views and to these stats, so both show the same
//! points. The stats keep a count, the first, last, minimum and maximum of each
//! coordinate, so they stay small however long the run is.

use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use engine_protocol::{DisplaySnapshot, GroundTrackPoint, OrbitPoint, XyPoint};

/// One coordinate of one series.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct CoordStat {
    /// Finite values seen.
    pub(crate) count: u64,
    /// Values that were not finite, so the engine sent no number.
    pub(crate) missing: u64,
    pub(crate) first: Option<f64>,
    pub(crate) last: Option<f64>,
    pub(crate) min: Option<f64>,
    pub(crate) max: Option<f64>,
}

impl CoordStat {
    fn push(&mut self, value: f64) {
        if !value.is_finite() {
            self.missing += 1;
            return;
        }
        self.count += 1;
        self.first.get_or_insert(value);
        self.last = Some(value);
        self.min = Some(self.min.map_or(value, |min| min.min(value)));
        self.max = Some(self.max.map_or(value, |max| max.max(value)));
    }
}

/// One series of a plot: a curve, an object, a satellite or a display label.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SeriesStat {
    pub(crate) name: String,
    /// Points that gave this series a value.
    pub(crate) points: u64,
    pub(crate) coords: Vec<(&'static str, CoordStat)>,
}

impl SeriesStat {
    fn add(&mut self, values: &[(&'static str, f64)]) {
        self.points += 1;
        for &(name, value) in values {
            self.coord(name).push(value);
        }
    }

    fn coord(&mut self, name: &'static str) -> &mut CoordStat {
        let index = match self.coords.iter().position(|(key, _)| *key == name) {
            Some(index) => index,
            None => {
                self.coords.push((name, CoordStat::default()));
                self.coords.len() - 1
            }
        };
        &mut self.coords[index].1
    }
}

/// The stats of one plot over every point the window has drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PlotStats {
    pub(crate) series: Vec<SeriesStat>,
    /// Frames the engine marked as cut, such as satellites or cells past its cap.
    pub(crate) truncated_frames: u64,
}

impl PlotStats {
    /// Adds the points of one batch. `summary` names the curves and objects of the plot.
    pub(crate) fn observe(&mut self, summary: &PlotSummary, points: &[PlotPoint]) {
        for point in points {
            match &point.sample {
                PlotSample::Xy(value) => self.observe_xy(summary, value),
                PlotSample::Orbit(value) => self.observe_orbit(value),
                PlotSample::Ground(value) => self.observe_ground(summary, value),
                PlotSample::Display(value) => self.observe_display(value),
            }
        }
    }

    fn observe_xy(&mut self, summary: &PlotSummary, point: &XyPoint) {
        for (index, value) in point.y.iter().enumerate() {
            let name = summary
                .curves
                .get(index)
                .cloned()
                .unwrap_or_else(|| format!("curve {}", index + 1));
            self.series_mut(&name).add(&[("x", point.x), ("y", *value)]);
        }
    }

    fn observe_orbit(&mut self, point: &OrbitPoint) {
        let [px, py, pz] = point.position;
        let [vx, vy, vz] = point.velocity;
        self.series_mut(&point.object).add(&[
            ("epoch", point.epoch),
            ("position_x", px),
            ("position_y", py),
            ("position_z", pz),
            ("velocity_x", vx),
            ("velocity_y", vy),
            ("velocity_z", vz),
        ]);
    }

    fn observe_ground(&mut self, summary: &PlotSummary, point: &GroundTrackPoint) {
        if point.satellites_truncated {
            self.truncated_frames += 1;
        }
        for satellite in &point.satellites {
            let name = summary
                .objects
                .get(satellite.object_index as usize)
                .cloned()
                .unwrap_or_else(|| format!("satellite {}", satellite.object_index + 1));
            self.series_mut(&name).add(&[
                ("epoch", point.epoch),
                ("longitude_deg", satellite.longitude_deg),
                ("latitude_deg", satellite.latitude_deg),
            ]);
        }
    }

    fn observe_display(&mut self, point: &DisplaySnapshot) {
        if point.cells_truncated || point.text_truncated {
            self.truncated_frames += 1;
        }
        for cell in &point.cells {
            self.series_mut(&cell.label)
                .add(&[("reading", cell.reading)]);
        }
    }

    fn series_mut(&mut self, name: &str) -> &mut SeriesStat {
        let index = match self.series.iter().position(|series| series.name == name) {
            Some(index) => index,
            None => {
                self.series.push(SeriesStat {
                    name: name.to_owned(),
                    ..SeriesStat::default()
                });
                self.series.len() - 1
            }
        };
        &mut self.series[index]
    }
}
