//! The states of a ground track and the rules that move between them.

use std::cell::RefCell;
use std::rc::Rc;

use crate::ground_model::{GroundPoint, GroundTrackModel};
use crate::state::Status;

/// Ground track data and status, kept apart from the GPUI view so the rules can be tested.
///
/// The model sits behind `Rc<RefCell<_>>`. A paint pass holds its own handle, and
/// appending a batch changes the model in place without copying the stored rows.
#[derive(Debug, Clone, Default)]
pub struct GroundTrackState {
    status: Option<Status>,
    model: Option<Rc<RefCell<GroundTrackModel>>>,
    error: Option<String>,
}

impl GroundTrackState {
    /// The current status. A new state is `Empty`.
    pub fn status(&self) -> Status {
        self.status.unwrap_or(Status::Empty)
    }

    /// The track's data, once a track has been opened.
    pub fn model(&self) -> Option<&Rc<RefCell<GroundTrackModel>>> {
        self.model.as_ref()
    }

    /// The reason for `Status::Error`.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Status text for the top bar: the point count, and any dropped points.
    /// Empty when no track is open.
    pub fn status_line(&self) -> String {
        let Some(model) = self.model.as_ref() else {
            return String::new();
        };
        let model = model.borrow();
        let count = model.len();
        let mut text = match self.status() {
            Status::Streaming => format!("Streaming: {}", point_count(count)),
            _ => point_count(count),
        };
        if model.dropped() > 0 {
            text = format!("{text}, {} dropped", point_count(model.dropped() as usize));
        }
        text
    }

    /// Opens a track with its object names. A new track replaces the old one.
    pub fn open(&mut self, name: &str, objects: &[String]) {
        self.model = Some(Rc::new(RefCell::new(GroundTrackModel::new(name, objects))));
        self.status = Some(Status::Streaming);
        self.error = None;
    }

    /// Adds a batch of samples to the open track, in place.
    pub fn append(&mut self, points: Vec<GroundPoint>) {
        let Some(model) = self.model.as_ref() else {
            self.fail("Points arrived before the track opened.".to_owned());
            return;
        };
        model.borrow_mut().append(points);
        if self.status != Some(Status::Filled) {
            self.status = Some(Status::Streaming);
        }
    }

    /// Ends the track and records how many points were dropped.
    pub fn end(&mut self, name: &str, dropped_points: u64) {
        let Some(model) = self.model.as_ref() else {
            self.fail(format!("{name} ended before it opened."));
            return;
        };
        model.borrow_mut().set_dropped(dropped_points);
        self.status = Some(Status::Filled);
    }

    /// Shows an error in place of the view.
    pub fn fail(&mut self, message: String) {
        self.status = Some(Status::Error);
        self.error = Some(message);
    }
}

/// "1 point" or "N points".
fn point_count(count: usize) -> String {
    if count == 1 {
        format!("{count} point")
    } else {
        format!("{count} points")
    }
}

#[cfg(test)]
#[path = "ground_state_tests.rs"]
mod tests;
