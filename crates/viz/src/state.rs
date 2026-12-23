//! The states of an XY plot view and the rules that move between them.

use std::cell::RefCell;
use std::rc::Rc;

use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame};

use crate::model::XyPlotModel;

/// What the plot view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// No plot has been opened yet.
    Empty,
    /// The plot is open and points may still arrive.
    Streaming,
    /// The engine ended the plot. Its data is final.
    Filled,
    /// The plot could not be shown. The message says why.
    Error,
}

/// Plot data and status, kept apart from the GPUI view so the rules can be tested.
///
/// The model sits behind `Rc<RefCell<_>>`. The view's paint code holds a clone of
/// the handle, and appending a batch changes the model in place. It never
/// copies the stored points.
#[derive(Debug, Clone, Default)]
pub struct XyPlotState {
    status: Option<Status>,
    model: Option<Rc<RefCell<XyPlotModel>>>,
    error: Option<String>,
}

impl XyPlotState {
    /// The current status. A new state is `Empty`.
    pub fn status(&self) -> Status {
        self.status.unwrap_or(Status::Empty)
    }

    /// The plot's data, once a plot has been opened.
    pub fn model(&self) -> Option<&Rc<RefCell<XyPlotModel>>> {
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

    /// Opens a plot. An orbit plot is not an XY plot and becomes an error.
    pub fn open(&mut self, frame: PlotOpenFrame) {
        if frame.kind != PlotKind::Xy {
            self.fail(format!("{} is not an XY plot.", frame.name));
            return;
        }
        self.model = Some(Rc::new(RefCell::new(XyPlotModel::from_open(&frame))));
        self.status = Some(Status::Streaming);
        self.error = None;
    }

    /// Adds a batch of points to the open plot, in place.
    pub fn points(&mut self, frame: PlotPointsFrame) {
        let points = match frame {
            PlotPointsFrame::Xy { points, .. } => points,
            PlotPointsFrame::OrbitView { name, .. }
            | PlotPointsFrame::GroundTrack { name, .. }
            | PlotPointsFrame::DataDisplay { name, .. } => {
                self.fail(format!("{name} is not an XY plot."));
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
        if frame.kind != PlotKind::Xy {
            self.fail(format!("{} is not an XY plot.", frame.name));
            return;
        }
        let Some(model) = self.model.as_ref() else {
            self.fail(format!("{} ended before it opened.", frame.name));
            return;
        };
        model.borrow_mut().set_dropped(frame.dropped_points);
        self.status = Some(Status::Filled);
    }

    /// Shows an error in place of the plot.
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
mod tests {
    use engine_protocol::XyPoint;

    use super::*;

    fn open_frame(kind: PlotKind) -> PlotOpenFrame {
        PlotOpenFrame {
            central_body: None,
            view: None,
            satellites: 0,
            max_rows: 0,
            max_cols: 0,
            name: "Plot1".to_owned(),
            kind,
            curves: vec!["a".to_owned()],
            objects: Vec::new(),
            x_axis: "Time".to_owned(),
            y_axis: "Value".to_owned(),
        }
    }

    fn point(x: f64) -> XyPoint {
        XyPoint {
            x,
            y: vec![x * 2.0],
        }
    }

    fn end(dropped_points: u64) -> PlotEndFrame {
        PlotEndFrame {
            dropped_satellites: 0,
            dropped_cells: 0,
            name: "Plot1".to_owned(),
            kind: PlotKind::Xy,
            dropped_points,
        }
    }

    fn stored(state: &XyPlotState) -> usize {
        state.model().map_or(0, |model| model.borrow().len())
    }

    #[test]
    fn new_state_is_empty() {
        let state = XyPlotState::default();
        assert_eq!(state.status(), Status::Empty);
        assert!(state.model().is_none());
        assert_eq!(state.status_line(), "");
    }

    #[test]
    fn open_then_points_then_end_is_filled() {
        let mut state = XyPlotState::default();
        state.open(open_frame(PlotKind::Xy));
        assert_eq!(state.status(), Status::Streaming);
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: vec![point(1.0), point(2.0)],
        });
        assert_eq!(stored(&state), 2);
        state.end(end(7));
        assert_eq!(state.status(), Status::Filled);
        assert_eq!(state.model().map(|m| m.borrow().dropped()), Some(7));
    }

    #[test]
    fn append_does_not_copy_the_stored_points() {
        // A paint pass holds its own clone of the handle. Appending must still
        // change the same model in place; a copy would give a new handle.
        let mut state = XyPlotState::default();
        state.open(open_frame(PlotKind::Xy));
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: (0..1000).map(|i| point(i as f64)).collect(),
        });
        let held = Rc::clone(state.model().expect("model"));
        let before = Rc::as_ptr(&held);
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: vec![point(1000.0)],
        });
        let after = state.model().expect("model");
        assert!(
            std::ptr::eq(before, Rc::as_ptr(after)),
            "same model after append"
        );
        assert_eq!(
            held.borrow().len(),
            1001,
            "the held handle sees the new point"
        );
        assert_eq!(Rc::strong_count(&held), 2, "no second copy of the model");
    }

    #[test]
    fn status_line_shows_count_and_dropped_points() {
        let mut state = XyPlotState::default();
        state.open(open_frame(PlotKind::Xy));
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: vec![point(1.0), point(2.0), point(3.0)],
        });
        assert_eq!(state.status_line(), "Streaming: 3 points");
        state.end(end(0));
        assert_eq!(state.status_line(), "3 points");
        state.end(end(1));
        assert_eq!(state.status_line(), "3 points, 1 point dropped");
        state.end(end(12));
        assert_eq!(state.status_line(), "3 points, 12 points dropped");
    }

    #[test]
    fn status_line_uses_singular_for_one_point() {
        let mut state = XyPlotState::default();
        state.open(open_frame(PlotKind::Xy));
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: vec![point(1.0)],
        });
        assert_eq!(state.status_line(), "Streaming: 1 point");
    }

    #[test]
    fn orbit_plot_becomes_an_error() {
        let mut state = XyPlotState::default();
        state.open(open_frame(PlotKind::OrbitView));
        assert_eq!(state.status(), Status::Error);
        assert_eq!(state.error(), Some("Plot1 is not an XY plot."));
    }

    #[test]
    fn points_before_open_are_an_error() {
        let mut state = XyPlotState::default();
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: vec![point(1.0)],
        });
        assert_eq!(state.status(), Status::Error);
    }

    #[test]
    fn late_points_do_not_reopen_a_filled_plot() {
        let mut state = XyPlotState::default();
        state.open(open_frame(PlotKind::Xy));
        state.end(end(0));
        state.points(PlotPointsFrame::Xy {
            name: "Plot1".to_owned(),
            points: vec![point(3.0)],
        });
        assert_eq!(state.status(), Status::Filled);
    }
}
