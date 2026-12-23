//! Window tests for the resource tree: keyboard, grouping, search, add, clone, rename, delete and
//! the rows built for a large mission. Each test runs the tree inside `Root`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, Subscription,
    TestAppContext, VisualTestContext, Window, base::Root, px, size, test::TestWindowExt as _,
};
use ui::components::{
    ResourceAdd, ResourceClone, ResourceDelete, ResourceGroup, ResourceItem, ResourceRename,
    ResourceTree, ResourceTreeEvent,
};

type Events = Rc<RefCell<Vec<ResourceTreeEvent>>>;

struct Harness {
    tree: Entity<ResourceTree>,
    _sub: Subscription,
}

impl Harness {
    fn new(tree: Entity<ResourceTree>, events: Events, cx: &mut Context<Self>) -> Self {
        let sub = cx.subscribe(&tree, move |_, _, event: &ResourceTreeEvent, _| {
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

fn sample() -> Vec<ResourceItem> {
    vec![
        ResourceItem::new("Sat", "Spacecraft", ResourceGroup::Spacecraft),
        ResourceItem::new("Prop", "Propagator", ResourceGroup::Propagators),
        ResourceItem::new("Tank1", "ChemicalTank", ResourceGroup::Hardware),
        ResourceItem::new("Sat2", "Spacecraft", ResourceGroup::Spacecraft).with_error("bad epoch"),
    ]
}

fn addable() -> Vec<(ResourceGroup, Vec<String>)> {
    vec![
        (ResourceGroup::Spacecraft, vec!["Spacecraft".to_owned()]),
        (ResourceGroup::Propagators, vec!["Propagator".to_owned()]),
    ]
}

fn open(
    cx: &mut TestAppContext,
    resources: Vec<ResourceItem>,
) -> (Entity<ResourceTree>, Events, &mut VisualTestContext) {
    setup(cx);
    let events: Events = Rc::default();
    let mut slot: Option<Entity<ResourceTree>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let tree = cx.new(|cx| ResourceTree::new(window, cx));
        tree.update(cx, |tree, cx| tree.set_resources(resources, addable(), cx));
        slot = Some(tree.clone());
        let harness = cx.new(|cx| Harness::new(tree, events.clone(), cx));
        Root::new(harness, window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (slot.expect("tree created"), events, visual)
}

fn read<R>(
    cx: &mut VisualTestContext,
    tree: &Entity<ResourceTree>,
    read: impl FnOnce(&ResourceTree) -> R,
) -> R {
    cx.update(|_, app| read(tree.read(app)))
}

fn focus_of_tree(cx: &mut VisualTestContext, tree: &Entity<ResourceTree>) -> FocusHandle {
    read(cx, tree, |tree| tree.focus_handle().clone())
}

fn focus_tree(cx: &mut VisualTestContext, tree: &Entity<ResourceTree>) {
    let handle = focus_of_tree(cx, tree);
    focus_on(cx, &handle);
}

fn selected_events(events: &Events) -> Vec<ResourceTreeEvent> {
    events.borrow().clone()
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
    press(cx, "down");
    dispatch(cx, ResourceClone);
    assert_eq!(
        selected_events(&events).last(),
        Some(&ResourceTreeEvent::Clone {
            name: "Sat".to_owned()
        }),
        "Clone emits the event the Clone button emits"
    );
    dispatch(cx, ResourceDelete);
    read(cx, &tree, |tree| {
        assert_eq!(tree.pending_delete(), Some("Sat"), "Delete asks first");
    });
    dispatch(cx, ResourceAdd);
    read(cx, &tree, |tree| {
        assert!(tree.is_adding(), "Add opens the type list")
    });
    dispatch(cx, ResourceRename);
    read(cx, &tree, |tree| {
        assert!(tree.is_renaming(), "Rename opens the name box")
    });
}

#[gpui_kit::test]
fn menu_actions_that_need_a_selection_do_nothing_without_one(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    dispatch(cx, ResourceClone);
    dispatch(cx, ResourceDelete);
    dispatch(cx, ResourceRename);
    assert!(
        selected_events(&events).is_empty(),
        "no event without a selection"
    );
    read(cx, &tree, |tree| {
        assert!(tree.pending_delete().is_none());
        assert!(!tree.is_renaming());
    });
}

#[gpui_kit::test]
fn return_on_a_resource_starts_a_rename(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    read(cx, &tree, |tree| {
        assert!(tree.is_renaming(), "Return starts a rename of the resource");
    });
}

#[gpui_kit::test]
fn return_and_delete_in_the_search_box_change_nothing(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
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
    assert!(selected_events(&events).iter().all(|event| {
        !matches!(
            event,
            ResourceTreeEvent::Rename { .. } | ResourceTreeEvent::Delete { .. }
        )
    }));
}

#[gpui_kit::test]
fn return_and_delete_in_the_rename_box_change_nothing_in_the_tree(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "f2");
    press(cx, "delete");
    read(cx, &tree, |tree| {
        assert!(
            tree.pending_delete().is_none(),
            "Delete in the name box deletes nothing"
        );
    });
    assert!(
        selected_events(&events)
            .iter()
            .all(|event| { !matches!(event, ResourceTreeEvent::Delete { .. }) })
    );
}

#[gpui_kit::test]
fn right_click_on_a_resource_selects_it_and_its_menu_runs(cx: &mut TestAppContext) {
    let (_tree, events, cx) = open(cx, sample());
    cx.update(|window, app| window.right_click("resource-row-1", app));
    settle(cx);
    assert_eq!(
        selected_events(&events).last(),
        Some(&ResourceTreeEvent::Select {
            name: "Sat".to_owned()
        })
    );
    // The menu reads Add, Clone, Rename, Delete.
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(
        selected_events(&events).last(),
        Some(&ResourceTreeEvent::Clone {
            name: "Sat".to_owned()
        })
    );
}

#[gpui_kit::test]
fn right_click_on_a_group_never_acts_on_the_selected_resource(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "space");
    cx.update(|window, app| window.right_click("resource-row-0", app));
    settle(cx);
    press(cx, "down");
    press(cx, "down");
    press(cx, "enter");
    assert!(
        !selected_events(&events)
            .iter()
            .any(|event| matches!(event, ResourceTreeEvent::Clone { .. })),
        "a group's menu must not clone the resource selected elsewhere"
    );
}
