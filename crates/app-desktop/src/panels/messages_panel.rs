//! Bottom messages panel: the header with its filter, the solver strips of the run and the
//! virtualized `MessageList`.

use std::{collections::HashMap, rc::Rc};

use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    component::{ActiveTheme as _, button::ButtonVariants as _, v_flex},
    div,
};
use ui::components::{MessageListRow, MessageListState, RunGroup, RunOutcome, RunPhase};
use ui::{icons::Glyph, kit::icon_button};

use crate::progress::{ProgressView, ToggleDetails, render_progress};
use crate::shell::MainWindow;

/// Renders the messages panel below the work area.
pub fn render_messages_panel(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let collapsed = view.messages_collapsed();
    let focus_handle = view.messages_focus().clone();
    let message_list = view.message_list().clone();
    let groups = run_groups(view, &message_list, cx);
    let chevron = collapse_button(collapsed, cx);
    let header = message_list.update(cx, |list, cx| {
        list.set_run_groups(groups);
        list.header(Some(chevron), cx)
    });
    let strips = (!collapsed).then(|| solver_strips(view, cx)).flatten();
    let body = (!collapsed).then(|| {
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(message_list)
    });
    v_flex()
        .id("messages-panel")
        .test_support()
        .size_full()
        .min_h_0()
        .min_w_0()
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(cx.theme().ring))
        .child(header)
        .children(strips)
        .children(body)
}

/// The chevron that folds the panel to its header. Cmd+J and the file menu hide it.
fn collapse_button(collapsed: bool, cx: &mut Context<MainWindow>) -> AnyElement {
    let (glyph, name) = if collapsed {
        (Glyph::ChevronRight, "Expand messages")
    } else {
        (Glyph::ChevronDown, "Collapse messages")
    };
    icon_button("messages-collapse", glyph, 12.0, name)
        .ghost()
        .on_click(cx.listener(|this, _, window, cx| {
            // Folding removes the list. Focus inside it moves to the panel, which stays.
            if this.messages_focus().contains_focused(window, cx) {
                this.messages_focus().clone().focus(window, cx);
            }
            this.toggle_messages_collapsed(cx);
        }))
        .into_any_element()
}

/// Solver progress is shown only while the run has some; it stays with the run.
fn solver_strips(view: &MainWindow, cx: &mut Context<MainWindow>) -> Option<AnyElement> {
    let progress = view.runner.as_ref()?.solver_progress.as_ref()?;
    let shell = cx.entity().downgrade();
    let toggle: ToggleDetails = Rc::new(move |_, cx| {
        let _ = shell.update(cx, |this, cx| {
            this.panel_state.solver_details_open = !this.panel_state.solver_details_open;
            cx.notify();
        });
    });
    let view_data = ProgressView::from_progress(progress);
    let strips = render_progress(
        &view_data,
        view.panel_state.solver_details_open,
        &toggle,
        cx.theme(),
    );
    Some(strips.into_any_element())
}

/// What the group header of one run says. A live run has no outcome yet, and `phase` is its
/// phase. None for a run that neither goes on nor has an outcome.
fn run_group(
    number: usize,
    outcome: Option<RunOutcome>,
    live: bool,
    phase: RunPhase,
) -> Option<RunGroup> {
    let outcome = outcome.filter(|_| !live);
    (live || outcome.is_some()).then_some(RunGroup {
        number,
        outcome,
        paused: live && phase == RunPhase::Paused,
    })
}

/// The number and outcome of each run in the list, from the run records. A run that is still
/// going has no outcome, and is numbered after the recorded ones.
fn run_groups(
    view: &MainWindow,
    message_list: &Entity<ui::components::MessageList>,
    cx: &mut Context<MainWindow>,
) -> HashMap<String, RunGroup> {
    let list = message_list.read(cx);
    if matches!(list.state(), MessageListState::Empty) {
        return HashMap::new();
    }
    let ids: Vec<String> = list
        .rows()
        .iter()
        .filter_map(|row| match row {
            MessageListRow::RunHeader { run_id, .. } => Some(run_id.clone()),
            MessageListRow::Message { .. } => None,
        })
        .collect();
    let live = view
        .runner
        .as_ref()
        .and_then(|runner| runner.active_run.as_ref())
        .filter(|run| run.live)
        .map(|run| run.id.as_str());
    let tree = view.output_tree.read(cx);
    let phase = view.run_status.phase;
    ids.into_iter()
        .filter_map(|id| {
            let running = live == Some(id.as_str());
            let number = tree
                .run_number(&id)
                .or_else(|| running.then(|| tree.run_count() + 1))?;
            let outcome = tree.run_outcome(&id);
            run_group(number, outcome, running, phase).map(|group| (id, group))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ui::components::{RunOutcome, RunPhase};

    use super::run_group;

    #[test]
    fn a_paused_run_group_says_so_and_an_ended_one_keeps_its_outcome() {
        let paused = run_group(2, None, true, RunPhase::Paused).expect("live");
        assert!(paused.paused && paused.outcome.is_none());
        let running = run_group(2, None, true, RunPhase::Running).expect("live");
        assert!(!running.paused);

        // The phase belongs to the live run, so it does not change an ended one.
        let ended = run_group(1, Some(RunOutcome::Stopped), false, RunPhase::Paused);
        let ended = ended.expect("ended");
        assert!(!ended.paused);
        assert_eq!(ended.outcome, Some(RunOutcome::Stopped));
        assert!(run_group(1, None, false, RunPhase::Running).is_none());
    }
}
