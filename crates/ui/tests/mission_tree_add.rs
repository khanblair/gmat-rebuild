//! Window tests for adding to the mission sequence without the tree's button row: the add list
//! grouped by category, chosen by keyboard, and the "+" on the Mission sequence header. Each test
//! runs the tree inside `Root`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, TestAppContext, VisualTestContext, Window, base::Root, px, size,
    test::TestWindowExt as _,
};
use ui::components::{MissionCommand, MissionTree, MissionTreeEvent, mission_append_button};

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

/// The tree with the Mission sequence header's "+" above it, as the sidebar draws them.
struct AppendHarness {
    tree: Entity<MissionTree>,
    _sub: Subscription,
}

impl Render for AppendHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::component::v_flex()
            .size_full()
            .child(mission_append_button(&self.tree, cx))
            .child(self.tree.clone())
    }
}

/// Propagate (Physics), Target with two children (Solver), Report (Report).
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

fn focus_tree(cx: &mut VisualTestContext, tree: &Entity<MissionTree>) {
    let handle: FocusHandle = read(cx, tree, |tree| tree.focus_handle().clone());
    focus_on(cx, &handle);
}

fn last_event(events: &Events) -> Option<MissionTreeEvent> {
    events.borrow().last().cloned()
}

#[gpui_kit::test]
fn tree_draws_no_button_row(cx: &mut TestAppContext) {
    let (_tree, _events, cx) = open(cx, sample());
    cx.update(|window, _| {
        for id in [
            "mission-tree-append",
            "mission-tree-insert-before",
            "mission-tree-insert-after",
            "mission-tree-rename",
            "mission-tree-delete",
            "mission-tree-summary",
        ] {
            assert!(window.try_find(id).is_none(), "{id} is still drawn");
        }
    });
}

#[gpui_kit::test]
fn add_list_is_grouped_by_category_and_a_type_can_be_chosen_by_tab_and_enter(
    cx: &mut TestAppContext,
) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "a");
    read(cx, &tree, |tree| assert!(tree.adding().is_some()));
    cx.update(|window, _| {
        for id in ["mission-tree-add-group-0", "mission-tree-add-group-1"] {
            assert!(window.try_find(id).is_some(), "{id} heading is missing");
        }
    });
    let search = cx.update(|_, app| tree.read(app).search_focus(app));
    focus_on(cx, &search);
    // Search, then the category filters (Physics, Solver, Report), then the first type.
    for _ in 0..4 {
        press(cx, "tab");
    }
    press(cx, "enter");
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Append {
            type_name: "Propagate".to_owned()
        }),
        "Tab walks the filters into the add list, and Enter chooses the first type"
    );
}

#[gpui_kit::test]
fn header_plus_menu_lists_types_and_choosing_one_appends_it(cx: &mut TestAppContext) {
    setup(cx);
    let events: Events = Rc::default();
    let mut slot: Option<Entity<MissionTree>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let tree = cx.new(|cx| MissionTree::new(window, cx));
        tree.update(cx, |tree, cx| tree.set_commands(sample(), types(), cx));
        slot = Some(tree.clone());
        let harness = cx.new(|cx| {
            let sub = cx.subscribe(&tree, {
                let events = events.clone();
                move |_, _, event: &MissionTreeEvent, _| events.borrow_mut().push(event.clone())
            });
            AppendHarness {
                tree: tree.clone(),
                _sub: sub,
            }
        });
        Root::new(harness, window, cx)
    });
    visual.simulate_resize(size(px(960.0), px(640.0)));
    settle(visual);
    visual.update(|window, app| window.click("mission-tree-header-append", app));
    settle(visual);
    press(visual, "down");
    press(visual, "enter");
    assert_eq!(
        last_event(&events),
        Some(MissionTreeEvent::Append {
            type_name: "Propagate".to_owned()
        }),
        "the first type under the first category is Propagate"
    );
}
