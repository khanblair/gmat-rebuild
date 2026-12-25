//! Window tests for the resource tree: keyboard, grouping, search, add, clone, rename, delete and
//! the rows built for a large mission. Each test runs the tree inside `Root`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, Subscription,
    TestAppContext, VisualTestContext, Window, base::Root, px, size,
};
use ui::components::{
    NameError, ResourceGroup, ResourceItem, ResourceRow, ResourceTree, ResourceTreeEvent,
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

fn act(
    cx: &mut VisualTestContext,
    tree: &Entity<ResourceTree>,
    change: impl FnOnce(&mut ResourceTree, &mut Window, &mut Context<ResourceTree>),
) {
    cx.update(|window, app| tree.update(app, |tree, cx| change(tree, window, cx)));
    settle(cx);
}

fn focus_of_tree(cx: &mut VisualTestContext, tree: &Entity<ResourceTree>) -> FocusHandle {
    read(cx, tree, |tree| tree.focus_handle().clone())
}

fn focus_tree(cx: &mut VisualTestContext, tree: &Entity<ResourceTree>) {
    let handle = focus_of_tree(cx, tree);
    focus_on(cx, &handle);
}

fn item_names(tree: &ResourceTree) -> Vec<String> {
    tree.rows()
        .iter()
        .filter_map(|row| match row {
            ResourceRow::Item { index, .. } => Some(tree.resources()[*index].name.clone()),
            ResourceRow::Group { .. } => None,
        })
        .collect()
}

fn selected_events(events: &Events) -> Vec<ResourceTreeEvent> {
    events.borrow().clone()
}

#[gpui_kit::test]
fn tree_is_reached_by_tab_from_the_search_box(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    let search = cx.update(|_, app| tree.read(app).search_focus(app));
    focus_on(cx, &search);
    let tree_focus = focus_of_tree(cx, &tree);
    assert!(
        tab_reaches(cx, &tree_focus),
        "Tab reaches the resource tree"
    );
}

#[gpui_kit::test]
fn an_empty_tree_has_no_group_and_no_resource(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, Vec::new());
    read(cx, &tree, |tree| {
        assert!(tree.rows().is_empty(), "a group without items has no row");
        assert!(item_names(tree).is_empty());
        assert_eq!(tree.selected(), None);
    });
}

#[gpui_kit::test]
fn resources_sit_under_their_group(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    read(cx, &tree, |tree| {
        assert_eq!(item_names(tree), vec!["Sat", "Sat2", "Tank1", "Prop"]);
        assert_eq!(
            tree.rows()[0],
            ResourceRow::Group {
                group: ResourceGroup::Spacecraft,
                count: 2,
                expanded: true
            }
        );
    });
}

#[gpui_kit::test]
fn arrows_home_and_end_move_and_select(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    read(cx, &tree, |tree| assert_eq!(tree.focused_row(), Some(0)));
    press(cx, "down");
    read(cx, &tree, |tree| {
        assert_eq!(tree.focused_row(), Some(1));
        assert_eq!(tree.selected(), Some("Sat"));
    });
    press(cx, "down");
    press(cx, "up");
    read(cx, &tree, |tree| assert_eq!(tree.focused_row(), Some(1)));
    press(cx, "end");
    let last = read(cx, &tree, |tree| tree.rows().len() - 1);
    read(cx, &tree, |tree| assert_eq!(tree.focused_row(), Some(last)));
    press(cx, "home");
    read(cx, &tree, |tree| assert_eq!(tree.focused_row(), Some(0)));
    assert_eq!(
        selected_events(&events),
        vec![
            ResourceTreeEvent::Select {
                name: "Sat".to_owned()
            },
            ResourceTreeEvent::Select {
                name: "Sat2".to_owned()
            },
            ResourceTreeEvent::Select {
                name: "Sat".to_owned()
            },
            ResourceTreeEvent::Select {
                name: "Prop".to_owned()
            },
        ],
        "moving onto a resource selects it and tells the caller; group rows select nothing"
    );
}

#[gpui_kit::test]
fn enter_and_arrows_expand_and_collapse_groups(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "enter");
    read(cx, &tree, |tree| {
        assert!(
            matches!(
                tree.rows()[0],
                ResourceRow::Group {
                    expanded: false,
                    ..
                }
            ),
            "Enter collapses the open group"
        );
        let names = item_names(tree);
        assert!(
            !names.iter().any(|n| n == "Sat" || n == "Sat2"),
            "its resources are hidden, got {names:?}"
        );
    });
    press(cx, "right");
    read(cx, &tree, |tree| {
        assert!(matches!(
            tree.rows()[0],
            ResourceRow::Group { expanded: true, .. }
        ));
    });
    press(cx, "left");
    read(cx, &tree, |tree| {
        assert!(matches!(
            tree.rows()[0],
            ResourceRow::Group {
                expanded: false,
                ..
            }
        ));
    });
}

#[gpui_kit::test]
fn left_on_a_resource_moves_to_its_group(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "left");
    read(cx, &tree, |tree| assert_eq!(tree.focused_row(), Some(0)));
}

#[gpui_kit::test]
fn search_matches_name_or_type_and_hides_empty_groups(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    act(cx, &tree, |tree, _, cx| tree.set_query("SAT", cx));
    read(cx, &tree, |tree| {
        assert_eq!(item_names(tree), vec!["Sat", "Sat2"]);
        assert_eq!(tree.rows().len(), 3, "one group heading with two resources");
    });
    act(cx, &tree, |tree, _, cx| tree.set_query("chemicaltank", cx));
    read(cx, &tree, |tree| {
        assert_eq!(item_names(tree), vec!["Tank1"])
    });
    act(cx, &tree, |tree, _, cx| {
        tree.set_query("nothing like this", cx)
    });
    read(cx, &tree, |tree| assert!(tree.rows().is_empty()));
}

#[gpui_kit::test]
fn add_opens_the_type_list_and_emits_the_chosen_type(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "n");
    read(cx, &tree, |tree| {
        assert!(tree.is_adding(), "N opens the type list")
    });
    act(cx, &tree, |tree, _, cx| {
        tree.choose_add(ResourceGroup::Propagators, "Propagator", cx)
    });
    read(cx, &tree, |tree| {
        assert!(!tree.is_adding(), "choosing closes the list")
    });
    assert_eq!(
        selected_events(&events),
        vec![ResourceTreeEvent::Add {
            group: ResourceGroup::Propagators,
            type_name: "Propagator".to_owned()
        }]
    );
    assert_eq!(
        read(cx, &tree, |tree| tree.resources().len()),
        4,
        "the tree waits for new data"
    );
}

#[gpui_kit::test]
fn clone_needs_a_selected_resource_and_emits_clone(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "c");
    assert!(
        selected_events(&events).is_empty(),
        "no selection, nothing to clone"
    );
    press(cx, "down");
    press(cx, "down");
    press(cx, "c");
    assert_eq!(
        selected_events(&events).last(),
        Some(&ResourceTreeEvent::Clone {
            name: "Sat".to_owned()
        })
    );
}

#[gpui_kit::test]
fn rename_refuses_empty_invalid_keyword_and_duplicate_names(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "f2");
    read(cx, &tree, |tree| assert!(tree.is_renaming()));
    let cases = [
        ("   ", NameError::Empty),
        ("2Sat", NameError::Invalid),
        ("GMAT", NameError::Keyword),
        ("Prop", NameError::Duplicate),
    ];
    for (text, expected) in cases {
        act(cx, &tree, |tree, _, cx| tree.commit_rename(text, cx));
        read(cx, &tree, |tree| {
            assert!(tree.is_renaming(), "a refused name keeps the edit open");
            assert_eq!(tree.rename_error(), Some(expected), "{text:?}");
        });
    }
    assert!(
        selected_events(&events)
            .iter()
            .all(|e| !matches!(e, ResourceTreeEvent::Rename { .. })),
        "no refused name reaches the caller as a rename"
    );
}

#[gpui_kit::test]
fn rename_to_a_good_name_emits_rename_and_escape_cancels(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "f2");
    press(cx, "escape");
    read(cx, &tree, |tree| {
        assert!(!tree.is_renaming(), "Escape cancels")
    });
    assert!(
        selected_events(&events)
            .iter()
            .all(|e| !matches!(e, ResourceTreeEvent::Rename { .. }))
    );

    press(cx, "f2");
    act(cx, &tree, |tree, _, cx| tree.commit_rename("Sat_Two", cx));
    read(cx, &tree, |tree| assert!(!tree.is_renaming()));
    assert_eq!(
        selected_events(&events).last(),
        Some(&ResourceTreeEvent::Rename {
            name: "Sat".to_owned(),
            new_name: "Sat_Two".to_owned()
        })
    );
}

#[gpui_kit::test]
fn typing_in_the_rename_box_does_not_drive_the_tree(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "f2");
    press(cx, "n");
    read(cx, &tree, |tree| {
        assert!(!tree.is_adding(), "the letter n is text in the name box");
        assert!(tree.is_renaming());
    });
}

#[gpui_kit::test]
fn delete_asks_first_and_emits_only_on_confirm(cx: &mut TestAppContext) {
    let (tree, events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "delete");
    read(cx, &tree, |tree| {
        assert_eq!(tree.pending_delete(), Some("Sat"))
    });
    assert!(
        selected_events(&events)
            .iter()
            .all(|e| !matches!(e, ResourceTreeEvent::Delete { .. }))
    );

    act(cx, &tree, |tree, _, cx| tree.cancel_delete(cx));
    read(cx, &tree, |tree| assert_eq!(tree.pending_delete(), None));

    press(cx, "backspace");
    act(cx, &tree, |tree, _, cx| tree.confirm_delete(cx));
    assert_eq!(
        selected_events(&events).last(),
        Some(&ResourceTreeEvent::Delete {
            name: "Sat".to_owned()
        })
    );
    let deletes = selected_events(&events)
        .iter()
        .filter(|e| matches!(e, ResourceTreeEvent::Delete { .. }))
        .count();
    assert_eq!(deletes, 1, "one confirmation, one delete event");
}

#[gpui_kit::test]
fn tree_changes_only_when_the_caller_sets_data(cx: &mut TestAppContext) {
    let (tree, _events, cx) = open(cx, sample());
    focus_tree(cx, &tree);
    press(cx, "down");
    press(cx, "down");
    press(cx, "delete");
    act(cx, &tree, |tree, _, cx| tree.confirm_delete(cx));
    read(cx, &tree, |tree| {
        assert_eq!(
            item_names(tree).len(),
            4,
            "the caller has not changed the list yet"
        );
    });
    let remaining: Vec<ResourceItem> = sample().into_iter().skip(1).collect();
    act(cx, &tree, move |tree, _, cx| {
        tree.set_resources(remaining, Vec::new(), cx)
    });
    read(cx, &tree, |tree| {
        assert_eq!(item_names(tree), vec!["Sat2", "Tank1", "Prop"]);
        assert_eq!(
            tree.selected(),
            None,
            "the deleted resource is no longer selected"
        );
    });
}

#[gpui_kit::test]
fn a_thousand_resources_build_only_the_visible_rows(cx: &mut TestAppContext) {
    let big: Vec<ResourceItem> = (0..1000)
        .map(|i| ResourceItem::new(format!("Sat{i}"), "Spacecraft", ResourceGroup::Spacecraft))
        .collect();
    let (tree, _events, cx) = open(cx, big);
    settle(cx);
    read(cx, &tree, |tree| {
        assert_eq!(tree.rows().len(), 1001, "every row exists in the model");
        let built = tree.rendered_row_count();
        assert!(built > 0, "some rows are built");
        assert!(built < 60, "only rows in the view are built, built {built}");
    });
}
