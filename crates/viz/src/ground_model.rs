//! Data model for one ground track: every sample that arrived, in arrival order,
//! with the object names and the ground stations.

use std::collections::HashMap;

use crate::model::format_value;

/// Table columns: object, epoch, then latitude and longitude.
pub const GROUND_COLUMN_NAMES: [&str; 4] = ["Object", "Epoch", "Latitude", "Longitude"];

/// One sample as the caller gives it. Latitude and longitude are in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundPoint {
    pub object: String,
    pub epoch: String,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
}

/// A ground station the caller wants on the map. Latitude and longitude are in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundStation {
    pub name: String,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
}

/// One stored sample. A NaN value marks a value that was missing or not finite.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundRow {
    /// Index into the model's object names.
    pub object: usize,
    pub epoch: String,
    /// Index of this row's epoch among the distinct epochs, in order of first arrival.
    pub order: usize,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
}

impl GroundRow {
    /// True when both values are finite. Only these are drawn.
    pub fn is_finite(&self) -> bool {
        self.latitude_deg.is_finite() && self.longitude_deg.is_finite()
    }

    /// The playback key of this row: its epoch's order. Epoch text does not sort
    /// reliably, so the order of first arrival stands in for time.
    pub fn key(&self) -> f64 {
        self.order as f64
    }
}

/// Ground track data: rows in arrival order, object names, and the dropped count.
#[derive(Debug, Clone, Default)]
pub struct GroundTrackModel {
    name: String,
    objects: Vec<String>,
    object_index: HashMap<String, usize>,
    rows: Vec<GroundRow>,
    dropped: u64,
    /// Distinct epochs as text, in order of first arrival. The index is the epoch order.
    epoch_labels: Vec<String>,
    epoch_order: HashMap<String, usize>,
    /// The playback steps: one key per distinct epoch, in order.
    timeline: Vec<f64>,
}

impl GroundTrackModel {
    /// Creates an empty model. The names get their indexes first, in the given order.
    pub fn new(name: &str, objects: &[String]) -> Self {
        let mut model = Self {
            name: name.to_owned(),
            ..Self::default()
        };
        for object in objects {
            model.object_id(object);
        }
        model
    }

    /// Plot name, as the caller gave it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Object names, in index order.
    pub fn objects(&self) -> &[String] {
        &self.objects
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
    pub fn rows(&self) -> &[GroundRow] {
        &self.rows
    }

    /// Points dropped before they reached the view.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Records the dropped-point count when the track ends.
    pub fn set_dropped(&mut self, dropped: u64) {
        self.dropped = dropped;
    }

    /// Stores a batch of samples after the rows already held. The stored rows are not copied.
    /// Longitude outside -180 to 180 is wrapped into that range. Latitude is clamped to -90 to 90.
    pub fn append(&mut self, points: Vec<GroundPoint>) {
        self.rows.reserve(points.len());
        for point in points {
            let object = self.object_id(&point.object);
            let order = self.epoch_id(&point.epoch);
            self.rows.push(GroundRow {
                object,
                epoch: point.epoch,
                order,
                latitude_deg: clamp_latitude(point.latitude_deg),
                longitude_deg: wrap_longitude(point.longitude_deg),
            });
        }
    }

    /// The playback steps, one key per distinct epoch, in order of first arrival.
    pub fn timeline(&self) -> &[f64] {
        &self.timeline
    }

    /// The epoch text for a playback key, or an empty string when there is none.
    pub fn epoch_label(&self, key: f64) -> String {
        self.epoch_labels
            .get(key as usize)
            .cloned()
            .unwrap_or_default()
    }

    /// Table text for a cell. A missing value prints as "no value".
    pub fn cell_text(&self, row: &GroundRow, column: usize) -> String {
        match column {
            0 => self.objects[row.object].clone(),
            1 => row.epoch.clone(),
            2 => format_value(row.latitude_deg),
            3 => format_value(row.longitude_deg),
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

    /// The order of an epoch. A new epoch gets the next order and a new playback step.
    fn epoch_id(&mut self, epoch: &str) -> usize {
        if let Some(&order) = self.epoch_order.get(epoch) {
            return order;
        }
        let order = self.epoch_labels.len();
        self.epoch_labels.push(epoch.to_owned());
        self.epoch_order.insert(epoch.to_owned(), order);
        self.timeline.push(order as f64);
        order
    }
}

/// Wraps a longitude in degrees into -180 to 180. NaN and infinity pass through.
pub fn wrap_longitude(longitude_deg: f64) -> f64 {
    if !longitude_deg.is_finite() || (-180.0..=180.0).contains(&longitude_deg) {
        longitude_deg
    } else {
        (longitude_deg + 180.0).rem_euclid(360.0) - 180.0
    }
}

/// Clamps a latitude in degrees to -90 to 90. NaN passes through.
pub fn clamp_latitude(latitude_deg: f64) -> f64 {
    latitude_deg.clamp(-90.0, 90.0)
}

#[cfg(test)]
#[path = "ground_model_tests.rs"]
mod tests;
