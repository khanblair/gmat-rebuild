//! What one plot tab shows: the plot, or why there is none yet. Also the empty state the
//! side by side view shares.

use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, TestSupportExt as _,
    component::{ActiveTheme as _, Disableable as _, button::ButtonVariants as _, v_flex},
    div, px,
};
use ui::{components::RunOutcome, kit::btn};

use super::{PlotWorkspace, stale_notice};
use crate::actions::RunMission;
use crate::shell::MainWindow;
use crate::shell_documents::PLOT_KEY;

/// The words of an empty state: the note in the bar, the title and the line under it.
pub(super) struct Empty {
    pub(super) note: &'static str,
    pub(super) title: String,
    pub(super) text: String,
    /// The run is being read, so the button waits.
    pub(super) busy: bool,
}

impl Empty {
    /// No run has sent plots to this window.
    pub(super) fn no_run(text: &str) -> Self {
        Self {
            note: "no run yet",
            title: "No plot data yet".to_owned(),
            text: text.to_owned(),
            busy: false,
        }
    }
}

/// Why a run that is over has nothing for a plot. A run that ran to its end is not blamed.
pub(super) fn no_data_text(outcome: Option<RunOutcome>) -> String {
    match outcome {
        Some(RunOutcome::Completed | RunOutcome::Unverified) | None => {
            "It sent no data for this plot. Run the mission again.".to_owned()
        }
        Some(outcome) => format!(
            "It ended as {}. Fix the cause and run again.",
            outcome.label().to_lowercase()
        ),
    }
}

/// The bar of `name`, then the words and the button that runs the mission, in the middle.
pub(super) fn empty_state(name: &str, empty: Empty, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let run = btn("plot-run", "Run the mission")
        .primary()
        .disabled(empty.busy)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(RunMission), cx));
    let words = v_flex()
        .max_w(px(360.0))
        .items_center()
        .gap(px(12.0))
        .text_center()
        .child(
            v_flex()
                .items_center()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(empty.title))
                .child(div().text_color(theme.muted_foreground).child(empty.text)),
        )
        .child(run);
    v_flex()
        .id("plot-empty")
        .test_support()
        .size_full()
        .min_h_0()
        .bg(theme.background)
        .child(viz::plot_bar(
            name,
            vec![empty.note.to_owned()],
            Vec::new(),
            theme,
        ))
        .child(
            v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .p(px(20.0))
                .child(words),
        )
        .into_any_element()
}

impl MainWindow {
    /// The content of the plot tab with `key`: every plot side by side, or one plot.
    pub(crate) fn plot_pane(&self, key: &str, cx: &Context<Self>) -> AnyElement {
        if key == PLOT_KEY {
            return self.plot_workspace().clone().into_any_element();
        }
        let current = self.plot_workspace().read(cx);
        let shown = current.past().map_or(current, |past| past.read(cx));
        match (shown.view_of(key), shown.stale_reason()) {
            (Some(view), None) => view,
            (Some(view), Some(reason)) => v_flex()
                .size_full()
                .child(stale_notice(&reason))
                .child(div().flex_1().min_h_0().child(view))
                .into_any_element(),
            (None, _) => empty_state(key, self.missing_plot(shown, cx), cx),
        }
    }

    /// Why a plot tab has no plot to show.
    fn missing_plot(&self, shown: &PlotWorkspace, cx: &App) -> Empty {
        let Some(run_id) = shown.run_id() else {
            return Empty::no_run("Run the mission to see this plot.");
        };
        let tree = self.output_tree.read(cx);
        let run = tree
            .run_number(run_id)
            .map_or_else(|| "the run".to_owned(), |number| format!("run {number}"));
        let mut capital = run.clone();
        capital.replace_range(..1, &run[..1].to_uppercase());
        let (note, title, text) = if shown.is_reading() {
            (
                "streaming",
                format!("Loading {run}"),
                "The plot fills in as the engine streams data.".to_owned(),
            )
        } else if let Some(reason) = shown.stale_reason() {
            (
                "stale",
                format!("{capital} could not be read"),
                stale_notice(&reason),
            )
        } else {
            let text = no_data_text(tree.run_outcome(run_id));
            ("no data", format!("{capital} has no plot data"), text)
        };
        Empty {
            note,
            title,
            text,
            busy: shown.is_reading(),
        }
    }
}
