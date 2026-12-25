//! The run record tab: opening it, reading the record off the interface thread and going from an
//! error to its script line. There is one record tab, as there is one report tab.

use app_core::actions::ActionSession;
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task, Window};
use ui::components::{RecordState, RunRecordEvent, RunRecordView};

use crate::documents::DocKind;
use crate::panels::status_bar::processor_label;
use crate::record_sheet::{SheetContext, record_sheet};
use crate::run_config::map_outcome;
use crate::run_controller::{PollOutcome, read_progress_once, read_status_once};
use crate::shell::MainWindow;

/// The key of the run record tab.
pub(crate) const RECORD_KEY: &str = "record";

/// State of the run record tab.
#[derive(Default)]
pub(crate) struct RecordBook {
    pub(crate) view: Option<Entity<RunRecordView>>,
    /// The run the tab shows.
    pub(crate) run_id: Option<String>,
    /// Counts reads. A reply from an older read is dropped.
    seq: u64,
    task: Option<Task<()>>,
    sub: Option<Subscription>,
}

/// The run's status with its solver progress, which the status reply leaves out. Runs on a
/// background thread.
fn read_record(session: &ActionSession, run_id: &str) -> Result<PollOutcome, String> {
    let mut outcome = read_status_once(session, run_id)?;
    // Without progress the sheet still shows each solver's saved verdict.
    if let Ok(progress) = read_progress_once(session, run_id) {
        outcome.record.solver_progress = progress;
    }
    Ok(outcome)
}

impl MainWindow {
    /// Opens the record of `run_id` in its tab and reads it.
    pub(crate) fn open_record(
        &mut self,
        run_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runner) = self.runner.as_ref() else {
            return;
        };
        let Some(session) = runner.session.clone() else {
            return;
        };
        let epoch = runner.generation;
        self.record.seq = self.record.seq.wrapping_add(1);
        let seq = self.record.seq;
        self.record.run_id = Some(run_id.to_owned());
        self.record_show(RecordState::Loading, window, cx);
        self.record_tab_title(run_id, cx);
        let work_focus = self.work_focus().clone();
        work_focus.focus(window, cx);
        let run_id = run_id.to_owned();
        let reading = cx
            .background_executor()
            .spawn(async move { read_record(&session, &run_id) });
        let task = cx.spawn_in(window, async move |this, cx| {
            let read = reading.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.record_read_done((epoch, seq), read, window, cx);
            });
        });
        self.record.task = Some(task);
    }

    fn record_read_done(
        &mut self,
        (epoch, seq): (u64, u64),
        read: Result<PollOutcome, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A read for a mission or a record that is no longer shown changes nothing.
        if !self.is_epoch_current(epoch) || self.record.seq != seq {
            return;
        }
        self.record.task = None;
        let state = match read {
            Ok(outcome) => {
                let record = outcome.record;
                // The tolerances are read from the editor only while it shows the text that ran.
                let pane = self.mission_pane.read(cx);
                let same = pane.shows_saved_digest(&record.script_sha256, cx);
                let script = same.then(|| pane.editor().read(cx).text(cx));
                let context = SheetContext {
                    number: self.output_tree.read(cx).run_number(&record.id),
                    outcome: if outcome.live {
                        ui::components::RunOutcome::Unverified
                    } else {
                        map_outcome(record.outcome)
                    },
                    script: script.as_deref(),
                    processor: processor_label(std::env::consts::ARCH),
                    catalog: self.engine_catalog(),
                };
                RecordState::Filled(Box::new(record_sheet(&record, &context)))
            }
            Err(message) => RecordState::Missing(message),
        };
        self.record_show(state, window, cx);
    }

    /// Shows `state` in the record view, making the view and its tab when there are none.
    fn record_show(&mut self, state: RecordState, window: &mut Window, cx: &mut Context<Self>) {
        match &self.record.view {
            Some(view) => view.update(cx, |view, cx| view.set_state(state, cx)),
            None => {
                let view = cx.new(|_| RunRecordView::new(state));
                self.record.sub = Some(cx.subscribe_in(
                    &view,
                    window,
                    |this, _, event: &RunRecordEvent, _, cx| {
                        let RunRecordEvent::GoToLine(line) = event;
                        this.record_go_to_line(*line, cx);
                    },
                ));
                self.record.view = Some(view);
            }
        }
        cx.notify();
    }

    /// Opens the tab, named after the run.
    fn record_tab_title(&mut self, run_id: &str, cx: &mut Context<Self>) {
        let title = match self.output_tree.read(cx).run_number(run_id) {
            Some(number) => format!("Run {number} record"),
            None => "Run record".to_owned(),
        };
        self.documents.open(DocKind::Record, RECORD_KEY, &title);
        self.documents
            .set_title(DocKind::Record, RECORD_KEY, &title);
        self.documents.focus(DocKind::Record, RECORD_KEY);
        self.sync_shown_script();
        cx.notify();
    }

    fn record_go_to_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let mission = self.mission_pane.clone();
        if let Some(key) = self.script_key_of(&mission) {
            self.documents.focus(DocKind::Script, &key);
            self.sync_shown_script();
        }
        let editor = mission.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.reveal_line(line, cx));
    }

    /// Drops the record tab when the mission changes.
    pub(crate) fn reset_record(&mut self) {
        self.record.seq = self.record.seq.wrapping_add(1);
        self.record.task = None;
        self.record.run_id = None;
        self.record.view = None;
        self.record.sub = None;
        self.documents.remove(DocKind::Record, RECORD_KEY);
    }
}
