//! Layout model for the plot views in one area: which view is active, whether
//! the views are tiled or one is shown alone, and where each view sits.
//!
//! The model has no interface types, so it is tested without a window. It
//! decides only places and the active view; the caller decides which views exist.

/// How the views in an area are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutMode {
    /// Every open view has a place in a grid.
    #[default]
    Tiled,
    /// Only the active view is shown, filling the area.
    Single,
}

/// A view's place in the area, as fractions of its width and height.
/// `x` and `y` are measured from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The open views of one area: how many there are, which one is active, and the mode.
///
/// When at least one view is open, one of them is always active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ViewLayout {
    count: usize,
    active: usize,
    mode: LayoutMode,
}

impl ViewLayout {
    /// An area with no views.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of open views.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The active view's index, or `None` when no view is open.
    pub fn active(&self) -> Option<usize> {
        (self.count > 0).then_some(self.active)
    }

    /// The layout mode.
    pub fn mode(&self) -> LayoutMode {
        self.mode
    }

    /// Sets the layout mode. The active view does not change.
    pub fn set_mode(&mut self, mode: LayoutMode) {
        self.mode = mode;
    }

    /// Switches between tiled and single. Returns the new mode.
    pub fn toggle_mode(&mut self) -> LayoutMode {
        self.mode = match self.mode {
            LayoutMode::Tiled => LayoutMode::Single,
            LayoutMode::Single => LayoutMode::Tiled,
        };
        self.mode
    }

    /// Adds a view at the end and makes it the active one. Returns its index.
    pub fn open(&mut self) -> usize {
        let index = self.count;
        self.count += 1;
        self.active = index;
        index
    }

    /// Removes the view at `index`. Views after it move down by one.
    ///
    /// If the active view is removed, the view that takes its place becomes
    /// active, or the one before it when the last view was removed.
    /// Returns `false` when there is no view at `index`.
    pub fn close(&mut self, index: usize) -> bool {
        if index >= self.count {
            return false;
        }
        self.count -= 1;
        if self.count == 0 {
            self.active = 0;
        } else if index < self.active {
            self.active -= 1;
        } else if index == self.active && self.active >= self.count {
            self.active = self.count - 1;
        }
        true
    }

    /// Makes the view at `index` the active one. Returns `false` when there is no such view.
    pub fn activate(&mut self, index: usize) -> bool {
        if index >= self.count {
            return false;
        }
        self.active = index;
        true
    }

    /// The place of each open view, in index order.
    ///
    /// Tiled: the views fill a grid of `cols` columns, with the last row sharing its width.
    /// Single: only the active view has a place, and it fills the area.
    pub fn places(&self) -> Vec<Option<Place>> {
        match self.mode {
            LayoutMode::Tiled => tiled_places(self.count),
            LayoutMode::Single => (0..self.count)
                .map(|index| {
                    (Some(index) == self.active()).then_some(Place {
                        x: 0.0,
                        y: 0.0,
                        width: 1.0,
                        height: 1.0,
                    })
                })
                .collect(),
        }
    }
}

/// The grid places for `count` views, in row order.
fn tiled_places(count: usize) -> Vec<Option<Place>> {
    if count == 0 {
        return Vec::new();
    }
    let cols = (1..).find(|cols| cols * cols >= count).unwrap_or(1);
    let rows = count.div_ceil(cols);
    let height = 1.0 / rows as f32;
    (0..count)
        .map(|index| {
            let row = index / cols;
            let col = index % cols;
            // The last row may be shorter; its views share the full width.
            let in_row = (count - row * cols).min(cols);
            let width = 1.0 / in_row as f32;
            Some(Place {
                x: col as f32 * width,
                y: row as f32 * height,
                width,
                height,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "view_layout_tests.rs"]
mod tests;
