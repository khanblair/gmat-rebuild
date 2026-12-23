//! Data model for one orbit view: every sample that arrived, in arrival order,
//! with the object names and the radius the camera must fit.

use std::collections::HashMap;

use engine_protocol::{OrbitPoint, OrbitReference, PlotOpenFrame, ViewOptions};

use crate::model::format_value;

/// Table columns: object, epoch, then x, y and z.
pub const COLUMN_NAMES: [&str; 5] = ["Object", "Epoch", "X", "Y", "Z"];

/// One stored sample, as the engine sent it. A NaN value marks a value that
/// was missing or not finite.
#[derive(Debug, Clone, PartialEq)]
pub struct OrbitRow {
    /// Index into the model's object names.
    pub object: usize,
    pub epoch: f64,
    pub position: [f64; 3],
    pub reference: Option<OrbitReference>,
}

impl OrbitRow {
    /// True when all three position values are finite. Only these are drawn or fitted.
    pub fn position_is_finite(&self) -> bool {
        self.position.iter().all(|v| v.is_finite())
    }

    /// The playback key of this row: its epoch.
    pub fn key(&self) -> f64 {
        self.epoch
    }
}

/// One orbit plot's data. Rows are kept in the order they arrived, so the
/// table shows the engine's values and each object's trail keeps its order.
#[derive(Debug, Clone, Default)]
pub struct OrbitPlotModel {
    name: String,
    objects: Vec<String>,
    object_index: HashMap<String, usize>,
    rows: Vec<OrbitRow>,
    /// Distinct finite epochs in ascending order: the steps of playback.
    timeline: Vec<f64>,
    extent: f64,
    dropped: u64,
    revision: u64,
    /// Switches and camera from the script. All off when the engine sent none.
    view: ViewOptions,
}

impl OrbitPlotModel {
    /// Creates an empty model from the engine's plot-open frame. The object
    /// names in the frame get their indexes first, in the frame's order.
    pub fn from_open(frame: &PlotOpenFrame) -> Self {
        let mut model = Self {
            name: frame.name.clone(),
            view: frame.view.unwrap_or_default(),
            ..Self::default()
        };
        for object in &frame.objects {
            model.object_id(object);
        }
        model
    }

    /// The switches and camera the script set for this view.
    pub fn view(&self) -> ViewOptions {
        self.view
    }

    /// Sets the switches and camera, as a plot-open frame would.
    pub fn set_view(&mut self, view: ViewOptions) {
        self.view = view;
    }

    /// Plot name from the mission script.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Object names, in index order.
    pub fn objects(&self) -> &[String] {
        &self.objects
    }

    /// Number of distinct objects seen.
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// Number of rows stored.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// True when no sample has arrived.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Every stored row, in arrival order.
    pub fn rows(&self) -> &[OrbitRow] {
        &self.rows
    }

    /// Distinct finite epochs in ascending order. Playback moves along these.
    pub fn timeline(&self) -> &[f64] {
        &self.timeline
    }

    /// Radius of the largest finite position, or 0 when there is none.
    pub fn extent(&self) -> f64 {
        self.extent
    }

    /// Points dropped by the engine before they reached the view.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Records the dropped-point count from the plot-end frame.
    pub fn set_dropped(&mut self, dropped: u64) {
        self.dropped = dropped;
    }

    /// Changes on every append, so a cached drawing can tell it is stale.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Stores a batch of samples after the rows already held. The stored rows are not copied.
    pub fn append(&mut self, points: Vec<OrbitPoint>) {
        self.rows.reserve(points.len());
        for point in points {
            let object = self.object_id(&point.object);
            let row = OrbitRow {
                object,
                epoch: point.epoch,
                position: point.position,
                reference: point.reference,
            };
            if row.position_is_finite() {
                let radius = row.position.iter().map(|v| v * v).sum::<f64>().sqrt();
                self.extent = self.extent.max(radius);
            }
            self.add_epoch(row.epoch);
            self.rows.push(row);
        }
        self.revision += 1;
    }

    /// Table text for a cell. Values print with enough digits to read back as
    /// the same number; a missing value prints as "no value".
    pub fn cell_text(&self, row: &OrbitRow, column: usize) -> String {
        match column {
            0 => self.objects[row.object].clone(),
            1 => format_value(row.epoch),
            2..=4 => format_value(row.position[column - 2]),
            _ => String::new(),
        }
    }

    fn object_id(&mut self, name: &str) -> usize {
        if let Some(&index) = self.object_index.get(name) {
            return index;
        }
        let index = self.objects.len();
        self.objects.push(name.to_owned());
        self.object_index.insert(name.to_owned(), index);
        index
    }

    /// Adds an epoch to the timeline in order, once. A non-finite epoch is not a step.
    fn add_epoch(&mut self, epoch: f64) {
        if !epoch.is_finite() {
            return;
        }
        if let Err(at) = self.timeline.binary_search_by(|key| key.total_cmp(&epoch)) {
            self.timeline.insert(at, epoch);
        }
    }
}

#[cfg(test)]
#[path = "orbit_model_tests.rs"]
mod tests;
