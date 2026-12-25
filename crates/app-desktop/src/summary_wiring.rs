//! The window's side of the command summary panel: opening it for a command, reading the summary of
//! the last run off the interface thread, and showing the answer for the selected command. The read
//! is `fetch_summary` in `summary_ops`, and the text for each case is `state_for` there too. The
//! state lives in `MissionBook::summary`.

use gpui_kit::{Context, Window};
use ui::components::{CommandSummaryEvent, CommandSummaryState, SummaryHeading, command_label};

use crate::documents::DocKind;
use crate::mission_ops::listed_at;
use crate::shell::MainWindow;
use crate::summary_book::{SUMMARY_KEY, summary_title};
use crate::summary_ops::{
    HOST_CLOSED, NO_RUN, STILL_RUNNING, SummaryAnswer, coordinate_systems, fetch_summary,
    newest_run_id, script_changed, state_for,
};

impl MainWindow {
    /// Shows the command at `path` (`None` for no command) in the summary tab, and focuses the tab.
    /// Closes the tab instead when it is focused and already shows that command.
    pub(crate) fn summary_toggle(
        &mut self,
        path: Option<Vec<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self
            .documents
            .focused()
            .is_some_and(|tab| tab.kind == DocKind::Command && tab.key == SUMMARY_KEY);
        let summary = &self.mission_book.summary;
        if summary.open && focused && summary.selected == path {
            self.summary_close();
            cx.notify();
        } else {
            self.summary_open(path, window, cx);
        }
    }

    /// Shows the command at `path` (`None` for no command) in the summary tab and focuses it,
    /// opening the tab if needed.
    pub(crate) fn summary_open(
        &mut self,
        path: Option<Vec<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.summary_show(path, true, window, cx);
    }

    /// Shows the command at `path` in the summary tab, opening the tab if needed. The tab takes
    /// the focus when `focus` is true, or when it is opened.
    fn summary_show(
        &mut self,
        path: Option<Vec<usize>>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self.summary_tab_title(path.as_deref());
        self.mission_book.summary.open = true;
        self.mission_book.summary.selected = path;
        if self
            .documents
            .position(DocKind::Command, SUMMARY_KEY)
            .is_some()
        {
            self.documents
                .set_title(DocKind::Command, SUMMARY_KEY, &title);
            if focus {
                self.documents.focus(DocKind::Command, SUMMARY_KEY);
            }
        } else {
            self.documents.open(DocKind::Command, SUMMARY_KEY, &title);
        }
        self.sync_shown_script();
        cx.notify();
        self.summary_sync_systems(cx);
        self.summary_load(window, cx);
    }

    /// The summary tab's title for the command at `path`.
    fn summary_tab_title(&self, path: Option<&[usize]>) -> String {
        let command = path.and_then(|path| listed_at(&self.mission_book.listing.commands, path));
        summary_title(command.map(|command| (command.kind.as_str(), command.name.as_deref())))
    }

    /// Moves the open summary tab to another command, without taking the focus. Does nothing
    /// while the tab is closed.
    pub(crate) fn summary_select(
        &mut self,
        path: Option<Vec<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mission_book.summary.open {
            self.summary_show(path, false, window, cx);
        }
    }

    /// Closes the summary tab and drops any read still running. The tab's close control and the
    /// toggle both come here. The caller redraws.
    pub(crate) fn summary_close(&mut self) {
        let summary = &mut self.mission_book.summary;
        summary.open = false;
        summary.selected = None;
        summary.task = None;
        summary.generation = summary.generation.wrapping_add(1);
        self.documents.remove(DocKind::Command, SUMMARY_KEY);
        self.sync_shown_script();
    }

    /// Forgets the answer and any read in progress when the mission changes. An open tab stays
    /// open and shows no command.
    pub(crate) fn summary_mission_changed(&mut self, cx: &mut Context<Self>) {
        let summary = &mut self.mission_book.summary;
        summary.answer = None;
        summary.task = None;
        summary.selected = None;
        summary.generation = summary.generation.wrapping_add(1);
        let generation = summary.generation;
        if self
            .documents
            .position(DocKind::Command, SUMMARY_KEY)
            .is_some()
        {
            self.documents
                .set_title(DocKind::Command, SUMMARY_KEY, &summary_title(None));
        }
        self.summary_update_in_window(cx, move |this, window, cx| {
            if this.mission_book.summary.generation == generation {
                this.summary_set(CommandSummaryState::Empty, window, cx);
            }
        });
    }

    /// Invalidates the prior run's answer as soon as this window follows a new run.
    pub(crate) fn summary_run_started(&mut self, cx: &mut Context<Self>) {
        if !self.mission_book.summary.open {
            return;
        }
        let summary = &mut self.mission_book.summary;
        summary.answer = None;
        summary.task = None;
        summary.generation = summary.generation.wrapping_add(1);
        let generation = summary.generation;
        self.summary_update_in_window(cx, move |this, window, cx| {
            if this.mission_book.summary.open && this.mission_book.summary.generation == generation
            {
                this.summary_load(window, cx);
            }
        });
    }

    /// Reads the final summary after the run's record enters the window's run list.
    pub(crate) fn summary_run_ended(&mut self, cx: &mut Context<Self>) {
        if !self.mission_book.summary.open {
            return;
        }
        self.summary_update_in_window(cx, |this, window, cx| {
            if this.mission_book.summary.open {
                this.summary_load(window, cx);
            }
        });
    }

    fn summary_update_in_window(
        &self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(handle) = self.window_handle else {
            return;
        };
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                shell.update(cx, |this, cx| update(this, window, cx));
            });
        });
    }

    /// The user picked another coordinate system: read the summary again in that system.
    pub(crate) fn summary_coordinate_chosen(
        &mut self,
        event: CommandSummaryEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let CommandSummaryEvent::CoordinateSystemChanged { name } = event;
        self.mission_book.summary.coordinate_system = name;
        self.summary_load(window, cx);
    }

    /// Puts the mission's coordinate systems in the view and keeps the one in use.
    fn summary_sync_systems(&self, cx: &mut Context<Self>) {
        let systems = coordinate_systems(&self.resource_book.records);
        let summary = &self.mission_book.summary;
        let selected = Some(summary.coordinate_system.clone());
        let view = summary.view.clone();
        view.update(cx, |view, cx| {
            view.set_coordinate_systems(systems, selected, cx)
        });
    }

    /// Shows the answer for the selected command. Reads the summary first when the run or the
    /// coordinate system differs from the last answer.
    fn summary_load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mission_book.summary.open {
            return;
        }
        if self.mission_book.summary.selected.is_none() {
            return self.summary_set(CommandSummaryState::Empty, window, cx);
        }
        if self
            .runner
            .as_ref()
            .is_some_and(|runner| runner.is_run_live())
        {
            return self.summary_set(
                CommandSummaryState::Error(STILL_RUNNING.to_string()),
                window,
                cx,
            );
        }
        let run_id = self
            .runner
            .as_ref()
            .and_then(|runner| newest_run_id(&runner.message_runs));
        let Some(run_id) = run_id else {
            return self.summary_set(CommandSummaryState::Error(NO_RUN.to_string()), window, cx);
        };
        let coordinate_system = self.mission_book.summary.coordinate_system.clone();
        let cached = self
            .mission_book
            .summary
            .answer
            .as_ref()
            .is_some_and(|answer| {
                answer.run_id == run_id && answer.coordinate_system == coordinate_system
            });
        if cached {
            return self.summary_show_answer(window, cx);
        }
        let Some(session) = self.open_mission_session() else {
            return self.summary_set(
                CommandSummaryState::Error(HOST_CLOSED.to_string()),
                window,
                cx,
            );
        };
        self.mission_book.summary.generation = self.mission_book.summary.generation.wrapping_add(1);
        let generation = self.mission_book.summary.generation;
        self.summary_set(CommandSummaryState::Loading, window, cx);
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let read = bg
                .spawn(async move { fetch_summary(&session, &run_id, &coordinate_system) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.summary_read_done(generation, read, window, cx);
            });
        });
        self.mission_book.summary.task = Some(task);
    }

    /// Takes a finished read. A reply from an older read is dropped.
    fn summary_read_done(
        &mut self,
        generation: u64,
        read: Result<SummaryAnswer, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.mission_book.summary.open || generation != self.mission_book.summary.generation {
            return;
        }
        match read {
            Ok(answer) => {
                self.mission_book.summary.answer = Some(answer);
                self.summary_show_answer(window, cx);
            }
            Err(message) => {
                self.mission_book.summary.answer = None;
                self.summary_set(CommandSummaryState::Error(message), window, cx);
            }
        }
    }

    /// Shows the selected command's text from the kept answer.
    fn summary_show_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.mission_book.summary.selected.clone() else {
            return self.summary_set(CommandSummaryState::Empty, window, cx);
        };
        let kinds: Vec<String> = self
            .mission_book
            .listing
            .commands
            .iter()
            .map(|command| command.kind.clone())
            .collect();
        let mission = self
            .runner
            .as_ref()
            .and_then(|runner| runner.mission_relative_path().map(str::to_owned));
        let state = match self.mission_book.summary.answer.as_ref() {
            Some(answer) => {
                let shows_saved = self
                    .script_pane
                    .read(cx)
                    .shows_saved_digest(&answer.script_sha256, cx);
                let changed = script_changed(answer, mission.as_deref(), shows_saved);
                state_for(answer, &kinds, &path, changed)
            }
            None => CommandSummaryState::Error(NO_RUN.to_string()),
        };
        self.summary_set(state, window, cx);
    }

    /// The title line for the selected command, with the number of the run the kept answer is
    /// from.
    fn summary_heading(&self, cx: &Context<Self>) -> Option<SummaryHeading> {
        let path = self.mission_book.summary.selected.as_deref()?;
        let command = listed_at(&self.mission_book.listing.commands, path)?;
        let run = self
            .mission_book
            .summary
            .answer
            .as_ref()
            .and_then(|answer| self.output_tree.read(cx).run_number(&answer.run_id));
        Some(SummaryHeading {
            title: command_label(&command.kind, command.name.as_deref(), &command.text),
            kind: command.kind.clone(),
            run,
        })
    }

    /// Sets what the view shows.
    fn summary_set(
        &mut self,
        state: CommandSummaryState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let heading = self.summary_heading(cx);
        let view = self.mission_book.summary.view.clone();
        view.update(cx, |view, cx| {
            view.set_heading(heading, cx);
            view.set_state(state, window, cx);
        });
    }
}
