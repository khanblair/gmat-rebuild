//! The plot rows of `OutputTree`: under each open run, after its record and its reports.

use std::collections::BTreeMap;

use gpui_kit::Context;

use crate::components::{
    output_model::{OutputTreeRow, OutputTreeState, RunOutputFileKind, RunPlot},
    output_tree::OutputTree,
};

impl OutputTree {
    /// Sets the plots of each run, by run id.
    pub fn set_plots(&mut self, plots: BTreeMap<String, Vec<RunPlot>>, cx: &mut Context<Self>) {
        self.plots = plots;
        self.rebuild_rows();
        cx.notify();
    }

    fn needle(&self) -> String {
        self.query.trim().to_lowercase()
    }

    /// True when a search is on and one of the run's plots matches it.
    pub(super) fn plot_matches(&self, run_id: &str) -> bool {
        let needle = self.needle();
        !needle.is_empty()
            && self.plots.get(run_id).is_some_and(|plots| {
                plots
                    .iter()
                    .any(|plot| plot.name.to_lowercase().contains(&needle))
            })
    }

    /// The plot rows of an open run. While searching, only the plots that match, unless the
    /// run itself matches by its mission.
    fn plot_rows(&self, run_id: &str) -> Vec<OutputTreeRow> {
        let needle = self.needle();
        let whole_run = match &self.state {
            OutputTreeState::Filled(runs) => runs
                .iter()
                .any(|run| run.id == run_id && run.mission_name.to_lowercase().contains(&needle)),
            _ => false,
        };
        self.plots
            .get(run_id)
            .into_iter()
            .flatten()
            .filter(|plot| whole_run || plot.name.to_lowercase().contains(&needle))
            .map(|plot| OutputTreeRow::Plot {
                run_id: run_id.to_owned(),
                plot: plot.clone(),
            })
            .collect()
    }

    /// Puts each open run's plot rows before its other files and its logs.
    pub(super) fn add_plot_rows(&mut self) {
        let mut rows = Vec::with_capacity(self.rows.len());
        let mut waiting: Vec<OutputTreeRow> = Vec::new();
        for row in std::mem::take(&mut self.rows) {
            let goes_after_plots = matches!(
                &row,
                OutputTreeRow::Run { .. }
                    | OutputTreeRow::Logs { .. }
                    | OutputTreeRow::File {
                        kind: RunOutputFileKind::Other | RunOutputFileKind::Log,
                        ..
                    }
            );
            if goes_after_plots {
                rows.append(&mut waiting);
            }
            if let OutputTreeRow::Run {
                run_id,
                expanded: true,
                ..
            } = &row
            {
                waiting = self.plot_rows(run_id);
            }
            rows.push(row);
        }
        rows.append(&mut waiting);
        self.rows = rows;
    }
}
