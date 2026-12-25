//! Solver progress for the current run, drawn above the Messages list.
//!
//! The run controller keeps the progress read by each poll. This module only
//! turns it into lines and draws them.

mod model;
mod render;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;

pub(crate) use model::ProgressView;
pub(crate) use render::{ToggleDetails, render_progress};
