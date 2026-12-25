//! Which run the plots come from: the open run's, or an earlier one shown in their place.
//! The open run's plots stay as they are while an earlier run is shown.

use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::run_plots::PlotSummary;
use engine_protocol::PlotKind;
use gpui_kit::{AnyElement, App, AppContext as _, Context, Entity, IntoElement as _};

use super::{PlotClosed, PlotView, PlotWorkspace};
use crate::goal_units::goal_unit;

/// What the plot tabs draw from, apart from the views themselves.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PaneState {
    names: Vec<String>,
    stale: Option<String>,
    reading: bool,
    past: Option<String>,
}

/// Gives a new view its run label and, for an XY plot, the unit of each curve.
pub(super) fn describe(
    view: &PlotView,
    summary: &PlotSummary,
    label: Option<String>,
    cx: &mut Context<PlotWorkspace>,
) {
    if let PlotView::Xy(view) = view {
        let units = summary
            .curves
            .iter()
            .map(|curve| goal_unit(curve).map(str::to_owned))
            .collect();
        view.update(cx, |view, cx| view.set_units(units, cx));
    }
    set_label(view, label, cx);
}

fn set_label(view: &PlotView, label: Option<String>, cx: &mut Context<PlotWorkspace>) {
    match view {
        PlotView::Xy(view) => view.update(cx, |view, cx| view.set_run_label(label, cx)),
        PlotView::Orbit(view) => view.update(cx, |view, cx| view.set_run_label(label, cx)),
        PlotView::Ground(view) => view.update(cx, |view, cx| view.set_run_label(label, cx)),
        PlotView::Display(_) => {}
    }
}

impl PlotWorkspace {
    /// The run of the open plots, not of an earlier run shown in their place.
    pub(crate) fn run_id(&self) -> Option<&str> {
        self.run_id.as_deref()
    }

    /// The earlier run's plots, while they are shown in place of the open run's.
    pub(crate) fn past(&self) -> Option<&Entity<PlotWorkspace>> {
        self.past.as_ref()
    }

    /// True while the run is being read, which is while its plots may still grow.
    pub(crate) fn is_reading(&self) -> bool {
        self.read_task.is_some()
    }

    /// Says which run the plot bars are from.
    pub(crate) fn set_run_label(&mut self, label: Option<String>, cx: &mut Context<Self>) {
        if self.run_label == label {
            return;
        }
        self.run_label = label.clone();
        for entry in &self.entries {
            set_label(&entry.view, label.clone(), cx);
        }
    }

    /// Shows the open run's plots again.
    pub(crate) fn show_current(&mut self, cx: &mut Context<Self>) {
        if self.past.take().is_some() {
            self._past_sub = None;
            cx.notify();
        }
    }

    /// Shows the plots of the earlier run `run_id` in place of the open run's.
    pub(crate) fn show_past(
        &mut self,
        session: Arc<ActionSession>,
        run_id: String,
        cx: &mut Context<Self>,
    ) {
        let shown = self.past.as_ref().and_then(|past| past.read(cx).run_id());
        if shown == Some(run_id.as_str()) {
            return;
        }
        let folder = self.texture_folder.clone();
        let past = cx.new(PlotWorkspace::new);
        let changes = cx.observe(&past, |_, _, cx| cx.notify());
        let closes = cx.subscribe(&past, |_, _, event: &PlotClosed, cx| {
            cx.emit(PlotClosed(event.0.clone()));
        });
        past.update(cx, |past, cx| {
            past.set_texture_folder(folder);
            past.start(session, run_id, cx);
        });
        self.past = Some(past);
        self._past_sub = Some((changes, closes));
        cx.notify();
    }

    /// Brings back a plot that was closed in the side by side view, reading it from the start.
    pub(crate) fn reopen(
        &mut self,
        name: &str,
        session: Arc<ActionSession>,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self
            .closed
            .iter()
            .find_map(|(id, closed)| (closed == name).then_some(*id))
        else {
            return;
        };
        self.closed.remove(&id);
        self.cursors.remove(&id);
        let Some(run_id) = self.run_id.clone() else {
            return;
        };
        // A read in flight holds the old cursors, so a new reader takes over.
        self.generation = self.generation.wrapping_add(1);
        self.read_task = None;
        self.start(session, run_id, cx);
    }

    /// The kind of the open plot with this name.
    pub(crate) fn kind_of(&self, name: &str) -> Option<PlotKind> {
        self.entries
            .iter()
            .find(|entry| entry.summary.name == name)
            .map(|entry| entry.summary.kind)
    }

    /// The view of the open plot with this name.
    pub(crate) fn view_of(&self, name: &str) -> Option<AnyElement> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.summary.name == name)?;
        Some(match &entry.view {
            PlotView::Xy(view) => view.clone().into_any_element(),
            PlotView::Orbit(view) => view.clone().into_any_element(),
            PlotView::Ground(view) => view.clone().into_any_element(),
            PlotView::Display(view) => view.clone().into_any_element(),
        })
    }

    /// True when what a plot tab draws has changed since the last call.
    pub(crate) fn take_pane_change(&mut self, cx: &App) -> bool {
        let past = self.past.as_ref().map(|past| past.read(cx));
        let shown = past.unwrap_or(self);
        let now = PaneState {
            names: shown.plot_names(),
            stale: shown.stale_reason(),
            reading: shown.is_reading(),
            past: past.and_then(|past| past.run_id.clone()),
        };
        let changed = now != self.pane;
        self.pane = now;
        changed
    }
}
