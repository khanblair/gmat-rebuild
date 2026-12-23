//! Window tests for the mission tree: keyboard, branches, search, the category filter, add and
//! insert, rename, delete, and the rows built for a long sequence. Each test runs the tree inside
//! `Root`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, Subscription,
    TestAppContext, VisualTestContext, Window, base::Root, px, size,
};
use ui::components::{
    AddPlace, CommandAppend, CommandDelete, CommandInsertAfter, CommandInsertBefore,
    CommandMoveDown, CommandMoveUp, CommandNameError, CommandRename, CommandSummary,
    MissionCommand, MissionRow, MissionTree, MissionTreeEvent,
};

type Events = Rc<RefCell<Vec<MissionTreeEvent>>>;

struct Harness {
    tree: Entity<MissionTree>,
    _sub: Subscription,
}

impl Harness {
    fn new(tree: Entity<MissionTree>, events: Events, cx: &mut Context<Self>) -> Self {
        let sub = cx.subscribe(&tree, move |_, _, event: &MissionTreeEvent, _| {
            events.borrow_mut().push(event.clone());
        });
        Self { tree, _sub: sub }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.tree.clone()
    }
}

/// Top-level: Propagate, Target (a branch with Vary and Maneuver), Report (running).
fn sample() -> Vec<MissionCommand> {
    vec![
        MissionCommand::new("Propagate", "Prop1", "Physics").with_script("Propagate Prop1(Sat)"),
        MissionCommand::new("Target", "DC1", "Solver")
            .with_script("Target DC1")
            .branch(vec![
                MissionCommand::new("Vary", "dv", "Solver").with_script("Vary dv(Sat)"),
                MissionCommand::new("Maneuver", "Burn1", "Physics")
                    .with_script("Maneuver Burn1(Sat)")
                    .with_error("Burn1 is not defined"),
            ]),
        MissionCommand::new("Report", "Rep1", "Report")
            .with_script("Report Rep1 Sat.X")
            .mark_running(),
    ]
}

fn types() -> Vec<String> {
    vec!["Propagate".to_owned(), "Report".to_owned()]
}

fn open(
    cx: &mut TestAppContext,
    commands: Vec<MissionCommand>,
) -> (Entity<MissionTree>, Events, &mut VisualTestContext) {
    setup(cx);
    let events: Events = Rc::default();
    let mut slot: Option<Entity<MissionTree>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let tree = cx.new(|cx| MissionTree::new(window, cx));
        tree.update(cx, |tree, cx| tree.set_commands(commands, types(), cx));
        slot = Some(tree.clone());
        let harness = cx.new(|cx| Harness::new(tree, events.clone(), cx));
        Root::new(harness, window, cx)
    });
    visual.simulate_resize(size(px(960.0), px(640.0)));
    settle(visual);
    (slot.expect("tree created"), events, visual)
}

fn read<R>(
    cx: &mut VisualTestContext,
    tree: &Entity<MissionTree>,
    read: impl FnOnce(&MissionTree) -> R,
) -> R {
    cx.update(|_, app| read(tree.read(app)))
}

fn act(
    cx: &mut VisualTestContext,
    tree: &Entity<MissionTree>,
    change: impl FnOnce(&mut MissionTree, &mut Window, &mut Context<MissionTree>),
) {
    cx.update(|window, app| tree.update(app, |tree, cx| change(tree, window, cx)));
    settle(cx);
}

fn focus_tree(cx: &mut VisualTestContext, tree: &Entity<MissionTree>) {
    let handle: FocusHandle = read(cx, tree, |tree| tree.focus_handle().clone());
    focus_on(cx, &handle);
}

fn row(path: &[usize], depth: usize, branch: bool, expanded: bool) -> MissionRow {
    MissionRow {
        path: path.to_vec(),
        depth,
        branch,
        expanded,
    }
}

fn row_paths(tree: &MissionTree) -> Vec<Vec<usize>> {
    tree.rows().iter().map(|row| row.path.clone()).collect()
}

fn last_event(events: &Events) -> Option<MissionTreeEvent> {
    events.borrow().last().cloned()
}

/// Every event except Select, which keyboard movement sends on its own.
fn edits(events: &Events) -> Vec<MissionTreeEvent> {
    events
        .borrow()
        .iter()
        .filter(|event| !matches!(event, MissionTreeEvent::Select { .. }))
        .cloned()
        .collect()
}

#[gpui_kit::test]
fn tree_is_reached_by_tab_from_the_search_box(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    let search = cx.update(|_, app| tree.read(app).search_focus(app));
    focus_on(cx, &search);
    let tree_focus = read(cx, &tree, |tree| tree.focus_handle().clone());
    assert!(tab_reaches(cx, &tree_focus), "Tab reaches the mission tree");
}

#[gpui_kit::test]
fn empty_sequence_has_no_rows_and_no_selection(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, Vec::new());
    read(cx, &tree, |tree| {
        assert!(tree.rows().is_empty());
        assert_eq!(tree.selected(), None);
    });
}

#[gpui_kit::test]
fn branches_open_by_default_and_arrows_collapse_and_expand_them(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    read(cx, &tree, |tree| {
        assert_eq!(
            tree.rows(),
            &[
                row(&[0], 0, false, false),
                row(&[1], 0, true, true),
                row(&[1, 0], 1, false, false),
                row(&[1, 1], 1, false, false),
                row(&[2], 0, false, false),
            ]
        );
    });
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "left");
    read(cx, &tree, |tree| {
        assert_eq!(
            row_paths(tree),
            vec![vec![0], vec![1], vec![2]],
            "left collapses"
        );
    });
    press(cx, "right");
    read(cx, &tree, |tree| {
        assert_eq!(tree.rows().len(), 5, "right expands")
    });
    press(cx, "space");
    read(cx, &tree, |tree| {
        assert_eq!(tree.rows().len(), 3, "space toggles a branch")
    });
}

#[gpui_kit::test]
fn arrows_select_and_emit_the_path_of_each_command(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "down");
    read(cx, &tree, |tree| {
        assert_eq!(tree.selected(), Some(&[1, 0][..]))
    });
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Select { path: vec![1, 0] })
    );
}

#[gpui_kit::test]
fn search_narrows_rows_and_the_category_filter_narrows_them_too(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    act(cx, &tree, |tree, _, cx| tree.set_query("maneuver", cx));
    read(cx, &tree, |tree| {
        assert_eq!(row_paths(tree), vec![vec![1], vec![1, 1]]);
    });
    act(cx, &tree, |tree, _, cx| tree.set_query("", cx));
    act(cx, &tree, |tree, _, cx| tree.set_filter(Some("Report"), cx));
    read(cx, &tree, |tree| {
        assert_eq!(row_paths(tree), vec![vec![2]]);
        assert_eq!(tree.filter(), Some("Report"));
    });
    act(cx, &tree, |tree, _, cx| tree.set_filter(None, cx));
    read(cx, &tree, |tree| {
        assert_eq!(tree.rows().len(), 5, "All clears the filter")
    });
}

#[gpui_kit::test]
fn append_asks_for_a_type_and_emits_the_chosen_type(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "a");
    read(cx, &tree, |tree| {
        assert_eq!(tree.adding(), Some(&AddPlace::Append))
    });
    act(cx, &tree, |tree, _, cx| tree.choose_add("Report", cx));
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Append {
            type_name: "Report".to_owned()
        })
    );
    read(cx, &tree, |tree| assert_eq!(tree.adding(), None));
}

#[gpui_kit::test]
fn insert_needs_a_selected_command_and_then_emits_its_place(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "i");
    read(cx, &tree, |tree| {
        assert_eq!(tree.adding(), None, "no selection, no list")
    });
    press(cx, "down");
    press(cx, "i");
    read(cx, &tree, |tree| {
        assert_eq!(tree.adding(), Some(&AddPlace::InsertBefore(vec![0])));
    });
    press(cx, "escape");
    read(cx, &tree, |tree| {
        assert_eq!(tree.adding(), None, "escape closes the list")
    });
    press(cx, "o");
    act(cx, &tree, |tree, _, cx| tree.choose_add("Propagate", cx));
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::InsertAfter {
            path: vec![0],
            type_name: "Propagate".to_owned(),
        })
    );
}

#[gpui_kit::test]
fn adding_is_refused_while_a_category_filter_is_set(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    act(cx, &tree, |tree, _, cx| tree.set_filter(Some("Report"), cx));
    focus_tree(cx, &tree);
    press(cx, "a");
    read(cx, &tree, |tree| {
        assert_eq!(tree.adding(), None, "GMAT refuses adds under a filter")
    });
}

#[gpui_kit::test]
fn rename_refuses_an_empty_name_then_emits_a_good_one(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "f2");
    read(cx, &tree, |tree| assert!(tree.is_renaming()));
    act(cx, &tree, |tree, _, cx| tree.commit_rename("   ", cx));
    read(cx, &tree, |tree| {
        assert_eq!(tree.rename_error(), Some(CommandNameError::Empty));
    });
    assert!(
        edits(&events).is_empty(),
        "a refused name reaches no caller"
    );
    act(cx, &tree, |tree, _, cx| tree.commit_rename("Prop_Two", cx));
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Rename {
            path: vec![0],
            new_name: "Prop_Two".to_owned(),
        })
    );
    read(cx, &tree, |tree| assert!(!tree.is_renaming()));
}

#[gpui_kit::test]
fn escape_cancels_a_rename_without_an_event(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "f2");
    press(cx, "escape");
    read(cx, &tree, |tree| assert!(!tree.is_renaming()));
    assert!(edits(&events).is_empty());
}

#[gpui_kit::test]
fn delete_asks_first_and_emits_only_on_confirm(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "delete");
    read(cx, &tree, |tree| {
        assert_eq!(tree.pending_delete(), Some(&[0][..]))
    });
    assert!(
        edits(&events).is_empty(),
        "nothing is deleted before confirm"
    );
    act(cx, &tree, |tree, _, cx| tree.cancel_delete(cx));
    press(cx, "backspace");
    act(cx, &tree, |tree, _, cx| tree.confirm_delete(cx));
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Delete { path: vec![0] })
    );
}

#[gpui_kit::test]
fn tree_changes_only_when_the_caller_sets_commands(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "delete");
    act(cx, &tree, |tree, _, cx| tree.confirm_delete(cx));
    read(cx, &tree, |tree| {
        assert_eq!(tree.commands().len(), 3, "the event alone changes nothing")
    });
    assert_eq!(
        edits(&events).len(),
        1,
        "only the delete request was sent as an edit"
    );
    act(cx, &tree, |tree, _, cx| {
        tree.set_commands(Vec::new(), types(), cx)
    });
    read(cx, &tree, |tree| {
        assert!(tree.commands().is_empty());
        assert_eq!(
            tree.selected(),
            None,
            "a selection that no longer exists is dropped"
        );
    });
}

#[gpui_kit::test]
fn a_thousand_commands_build_only_the_visible_rows(cx: &mut TestAppContext) {
    let big: Vec<MissionCommand> = (0..1000)
        .map(|i| MissionCommand::new("Report", format!("Rep{i}"), "Report"))
        .collect();
    let (tree, _events, cx) = open(cx, big);
    settle(cx);
    read(cx, &tree, |tree| {
        assert_eq!(tree.rows().len(), 1000, "every row exists in the model");
        let built = tree.rendered_row_count();
        assert!(built > 0, "some rows are built");
        assert!(built < 60, "only rows in the view are built, built {built}");
    });
}

/// Dispatches a GPUI action the way the Edit menu does: to the focused element and up its path.
fn dispatch(cx: &mut VisualTestContext, action: impl gpui_kit::Action) {
    cx.update(|window, app| window.dispatch_action(Box::new(action), app));
    settle(cx);
}

#[gpui_kit::test]
fn menu_actions_do_what_their_buttons_do(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    dispatch(cx, CommandSummary);
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Summary { path: vec![0] }),
        "Summary emits the event the Summary button emits"
    );
    dispatch(cx, CommandMoveDown);
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Move {
            path: vec![0],
            up: false
        })
    );
    dispatch(cx, CommandDelete);
    read(cx, &tree, |tree| {
        assert_eq!(tree.pending_delete(), Some(&[0][..]), "Delete asks first");
    });
    dispatch(cx, CommandAppend);
    read(cx, &tree, |tree| {
        assert!(matches!(tree.adding(), Some(AddPlace::Append)));
    });
    dispatch(cx, CommandRename);
    read(cx, &tree, |tree| assert!(tree.is_renaming()));
}

#[gpui_kit::test]
fn insert_and_move_up_menu_actions_use_the_selected_command(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    dispatch(cx, CommandInsertAfter);
    read(cx, &tree, |tree| {
        assert!(matches!(tree.adding(), Some(AddPlace::InsertAfter(path)) if path == &vec![0]));
    });
    dispatch(cx, CommandInsertBefore);
    read(cx, &tree, |tree| {
        assert!(matches!(tree.adding(), Some(AddPlace::InsertBefore(path)) if path == &vec![0]));
    });
    dispatch(cx, CommandMoveUp);
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Move {
            path: vec![0],
            up: true
        })
    );
}

#[gpui_kit::test]
fn menu_actions_that_need_a_selection_do_nothing_without_one(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    dispatch(cx, CommandSummary);
    dispatch(cx, CommandDelete);
    dispatch(cx, CommandRename);
    dispatch(cx, CommandInsertBefore);
    assert!(edits(&events).is_empty(), "no event without a selection");
    read(cx, &tree, |tree| {
        assert!(tree.pending_delete().is_none());
        assert!(!tree.is_renaming());
        assert!(tree.adding().is_none());
    });
}

#[gpui_kit::test]
fn return_on_a_command_starts_a_rename(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "enter");
    read(cx, &tree, |tree| {
        assert!(tree.is_renaming(), "Return starts a rename of the command");
    });
}

#[gpui_kit::test]
fn return_and_delete_in_the_search_box_change_nothing(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    let search = cx.update(|_, app| tree.read(app).search_focus(app));
    focus_on(cx, &search);
    press(cx, "enter");
    press(cx, "delete");
    read(cx, &tree, |tree| {
        assert!(
            !tree.is_renaming(),
            "Return in the search box renames nothing"
        );
        assert!(
            tree.pending_delete().is_none(),
            "Delete in the search box deletes nothing"
        );
    });
    assert!(edits(&events).is_empty());
}
