//! The cells of a dynamic data display: a grid of labelled values, each with its own
//! warning and critical limits, and the rules for which limit a value is past.
//!
//! The limit rules follow GMAT's `DynamicDataDisplay::UpdateData`: the critical limits
//! are tested first, the comparisons are strict, a value equal to a limit is in range,
//! NaN is never past a limit, and only numeric cells can be out of range.

/// GMAT's "infinity" for a limit that is not set: 9.999e300.
pub const UNSET_LIMIT: f64 = 9.999e300;

/// Where a value sits against its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    Warning,
    Critical,
}

/// The warning and critical limits of one cell. Both default to GMAT's unset limits, so
/// nothing is out of range until a limit is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub warn_low: f64,
    pub warn_high: f64,
    pub crit_low: f64,
    pub crit_high: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            warn_low: -UNSET_LIMIT,
            warn_high: UNSET_LIMIT,
            crit_low: -UNSET_LIMIT,
            crit_high: UNSET_LIMIT,
        }
    }
}

impl Limits {
    /// The level of `value`. Critical is tested before warning, as GMAT does.
    pub fn classify(&self, value: f64) -> Level {
        if value < self.crit_low || value > self.crit_high {
            Level::Critical
        } else if value < self.warn_low || value > self.warn_high {
            Level::Warning
        } else {
            Level::Normal
        }
    }
}

/// One cell: its parameter label, its value as text, and the number behind the text when
/// the value is numeric. Only a number can be past a limit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub label: String,
    pub value: String,
    pub reading: Option<f64>,
    pub limits: Limits,
}

impl Cell {
    /// The level of this cell's value. A text value is always normal.
    pub fn level(&self) -> Level {
        self.reading
            .map_or(Level::Normal, |value| self.limits.classify(value))
    }
}

/// New contents for one cell.
#[derive(Debug, Clone, PartialEq)]
pub struct CellUpdate {
    pub label: String,
    pub value: String,
    pub reading: Option<f64>,
}

/// A row or column index that is outside the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfRange {
    pub row: usize,
    pub col: usize,
}

/// A grid of cells, stored row by row. Its size is set by the caller and does not change.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    rows: usize,
    cols: usize,
    cells: Vec<Cell>,
}

impl Grid {
    /// A grid of empty cells. Returns `None` when either side is zero.
    pub fn new(rows: usize, cols: usize) -> Option<Self> {
        if rows == 0 || cols == 0 {
            return None;
        }
        Some(Self {
            rows,
            cols,
            cells: vec![Cell::default(); rows * cols],
        })
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    /// The cell at (`row`, `col`), or `None` outside the grid.
    pub fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        self.index(row, col).map(|index| &self.cells[index])
    }

    /// Replaces the label and value of one cell. Its limits are kept.
    pub fn update(&mut self, row: usize, col: usize, update: CellUpdate) -> Result<(), OutOfRange> {
        let index = self.checked_index(row, col)?;
        let cell = &mut self.cells[index];
        cell.label = update.label;
        cell.value = update.value;
        cell.reading = update.reading;
        Ok(())
    }

    /// Sets the warning and critical limits of one cell.
    pub fn set_limits(&mut self, row: usize, col: usize, limits: Limits) -> Result<(), OutOfRange> {
        let index = self.checked_index(row, col)?;
        self.cells[index].limits = limits;
        Ok(())
    }

    fn index(&self, row: usize, col: usize) -> Option<usize> {
        (row < self.rows && col < self.cols).then_some(row * self.cols + col)
    }

    fn checked_index(&self, row: usize, col: usize) -> Result<usize, OutOfRange> {
        self.index(row, col).ok_or(OutOfRange { row, col })
    }
}

/// The cell the keyboard cursor moves to for an arrow key, or `None` when the key is not
/// an arrow. The cursor stops at the edges of the grid.
pub fn cursor_after_key(
    key: &str,
    (row, col): (usize, usize),
    rows: usize,
    cols: usize,
) -> Option<(usize, usize)> {
    let (last_row, last_col) = (rows.saturating_sub(1), cols.saturating_sub(1));
    let next = match key {
        "up" => (row.saturating_sub(1), col),
        "down" => ((row + 1).min(last_row), col),
        "left" => (row, col.saturating_sub(1)),
        "right" => (row, (col + 1).min(last_col)),
        _ => return None,
    };
    Some(next)
}

#[cfg(test)]
#[path = "dynamic_data_model_tests.rs"]
mod tests;
