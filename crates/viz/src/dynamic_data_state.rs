//! The states of a dynamic data display and the rules that move between them.
//! The states are the same as the plot views': empty, streaming, filled and error.

use crate::dynamic_data_model::{CellUpdate, Grid, Limits, OutOfRange};
use crate::state::Status;

/// Why an update to a cell was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateError {
    /// No display is open yet. The state becomes an error.
    NotOpen,
    /// The row or column is outside the grid. Nothing changes.
    OutOfRange(OutOfRange),
}

/// Display data and status, kept apart from the GPUI view so the rules can be tested.
#[derive(Debug, Clone, Default)]
pub struct DynamicDataState {
    name: String,
    status: Option<Status>,
    grid: Option<Grid>,
    error: Option<String>,
}

impl DynamicDataState {
    /// The current status. A new state is `Empty`.
    pub fn status(&self) -> Status {
        self.status.unwrap_or(Status::Empty)
    }

    /// The display's name, once one has been opened.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The cells, once a display has been opened.
    pub fn grid(&self) -> Option<&Grid> {
        self.grid.as_ref()
    }

    /// The reason for `Status::Error`.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Status text for the top bar. Empty when nothing is open or shown.
    pub fn status_line(&self) -> &'static str {
        match self.status() {
            Status::Streaming => "Streaming",
            Status::Filled => "Filled",
            Status::Empty | Status::Error => "",
        }
    }

    /// Opens a display of `rows` by `cols` empty cells. A display with no rows or no
    /// columns becomes an error.
    pub fn open(&mut self, name: &str, rows: usize, cols: usize) {
        self.name = name.to_owned();
        match Grid::new(rows, cols) {
            Some(grid) => {
                self.grid = Some(grid);
                self.status = Some(Status::Streaming);
                self.error = None;
            }
            None => self.fail(format!("{name} needs at least one row and one column.")),
        }
    }

    /// Replaces the label and value of one cell, in place.
    pub fn update(
        &mut self,
        row: usize,
        col: usize,
        update: CellUpdate,
    ) -> Result<(), UpdateError> {
        let Some(grid) = self.grid.as_mut() else {
            self.fail("Values arrived before the display opened.".to_owned());
            return Err(UpdateError::NotOpen);
        };
        grid.update(row, col, update)
            .map_err(UpdateError::OutOfRange)
    }

    /// Sets the limits of one cell.
    pub fn set_limits(
        &mut self,
        row: usize,
        col: usize,
        limits: Limits,
    ) -> Result<(), UpdateError> {
        let Some(grid) = self.grid.as_mut() else {
            self.fail("Limits were set before the display opened.".to_owned());
            return Err(UpdateError::NotOpen);
        };
        grid.set_limits(row, col, limits)
            .map_err(UpdateError::OutOfRange)
    }

    /// Ends the display. Its values are final. Updates that arrive after this keep it filled.
    pub fn end(&mut self) {
        if self.grid.is_none() {
            let message = format!("{} ended before it opened.", self.name);
            self.fail(message);
            return;
        }
        self.status = Some(Status::Filled);
    }

    /// Shows an error in place of the display.
    pub fn fail(&mut self, message: String) {
        self.status = Some(Status::Error);
        self.error = Some(message);
    }
}

#[cfg(test)]
#[path = "dynamic_data_state_tests.rs"]
mod tests;
