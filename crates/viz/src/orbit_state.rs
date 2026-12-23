//! The states of an orbit view and the rules that move between them.

use std::cell::RefCell;
use std::rc::Rc;

use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame};

use crate::orbit_model::OrbitPlotModel;
use crate::state::Status;

/// Orbit plot data and status, kept apart from the GPUI view so the rules can be tested.
///
/// The model sits behind `Rc<RefCell<_>>`. A paint pass holds its own handle, and
/// appending a batch changes the model in place without copying the stored rows.
#[derive(Debug, Clone, Default)]
pub struct OrbitPlotState {
    status: Option<Status>,
    model: Option<Rc<RefCell<OrbitPlotModel>>>,
    error: Option<String>,
}

impl OrbitPlotState {
    /// The current status. A new state is `Empty`.
    pub fn status(&self) -> Status {
        self.status.unwrap_or(Status::Empty)
    }

    /// The plot's data, once a plot has been opened.
    pub fn model(&self) -> Option<&Rc<RefCell<OrbitPlotModel>>> {
        self.model.as_ref()
    }

    /// The reason for `Status::Error`.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Status text for the top bar: the point count, and any dropped points.
    /// Empty when no plot is open.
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

    /// Opens a plot. A plot that is not an orbit view becomes an error.
    pub fn open(&mut self, frame: PlotOpenFrame) {
        if frame.kind != PlotKind::OrbitView {
            self.fail(format!("{} is not an orbit view.", frame.name));
            return;
        }
        self.model = Some(Rc::new(RefCell::new(OrbitPlotModel::from_open(&frame))));
        self.status = Some(Status::Streaming);
        self.error = None;
    }

    /// Adds a batch of samples to the open plot, in place.
    pub fn points(&mut self, frame: PlotPointsFrame) {
        let points = match frame {
            PlotPointsFrame::OrbitView { points, .. } => points,
            PlotPointsFrame::Xy { name, .. }
            | PlotPointsFrame::GroundTrack { name, .. }
            | PlotPointsFrame::DataDisplay { name, .. } => {
                self.fail(format!("{name} is not an orbit view."));
                return;
            }
        };
        let Some(model) = self.model.as_ref() else {
            self.fail("Points arrived before the plot opened.".to_owned());
            return;
        };
        model.borrow_mut().append(points);
        if self.status != Some(Status::Filled) {
            self.status = Some(Status::Streaming);
        }
    }

    /// Ends the plot and records how many points the engine dropped.
    pub fn end(&mut self, frame: PlotEndFrame) {
        if frame.kind != PlotKind::OrbitView {
            self.fail(format!("{} is not an orbit view.", frame.name));
            return;
        }
        let Some(model) = self.model.as_ref() else {
            self.fail(format!("{} ended before it opened.", frame.name));
            return;
        };
        model.borrow_mut().set_dropped(frame.dropped_points);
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
#[path = "orbit_state_tests.rs"]
mod tests;
