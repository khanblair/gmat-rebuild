//! Window tests for the section headings of a designed resource page: click and keyboard
//! toggles, Tab order over headings and fields, and focus on the heading after a toggle.
//! Each test runs the page inside `Root`.

mod common;

use common::*;
use gpui_kit::{
    Entity, FocusHandle, Modifiers, TestAppContext, VisualTestContext, test::TestWindowExt as _,
};
use ui::components::{FieldKind, FieldSpec, ResourceForm, ResourcePanel};

fn spec(name: &str, kind: FieldKind) -> FieldSpec {
    FieldSpec {
        name: name.to_owned(),
        kind,
        value: "1".to_owned(),
        allowed: Vec::new(),
        unit: None,
        read_only: false,
        default: None,
    }
}

/// Sections: Epoch (0) holds Epoch (field 0); Orbit state (1) holds CoordinateSystem (1) and
/// DisplayStateType (2); Mass (2) holds Tanks (3).
fn sections_form() -> ResourceForm {
    ResourceForm::ready(
        "Sat",
        "Spacecraft",
        vec![
            spec("Epoch", FieldKind::Text),
            spec("CoordinateSystem", FieldKind::Text),
            spec("DisplayStateType", FieldKind::Text),
            spec("Tanks", FieldKind::Text),
        ],
    )
}

fn open(cx: &mut TestAppContext) -> (Entity<ResourcePanel>, &mut VisualTestContext) {
    open_in_root(cx, |window, cx| {
        let mut panel = ResourcePanel::new(window, cx);
        panel.set_form(sections_form(), window, cx);
        panel
    })
}

fn read<R>(
    cx: &mut VisualTestContext,
    panel: &Entity<ResourcePanel>,
    pick: impl FnOnce(&ResourcePanel, &gpui_kit::App) -> R,
) -> R {
    cx.update(|_, app| pick(panel.read(app), app))
}

fn heading(
    cx: &mut VisualTestContext,
    panel: &Entity<ResourcePanel>,
    section: usize,
) -> FocusHandle {
    read(cx, panel, |p, _| p.section_focus(section))
        .expect("the section heading is built and has a focus handle")
}

fn field(cx: &mut VisualTestContext, panel: &Entity<ResourcePanel>, index: usize) -> FocusHandle {
    read(cx, panel, |p, app| p.field_focus(index, app))
        .expect("the field is built and has a focus handle")
}

/// Presses Tab `steps` times from the current focus. Returns the positions in `expected` that
/// focus landed on, in the order Tab reached them. Stops that are not in `expected` are ignored.
fn tab_order(cx: &mut VisualTestContext, expected: &[FocusHandle], steps: usize) -> Vec<usize> {
    let mut visited = Vec::new();
    let mut last = focused(cx);
    for _ in 0..steps {
        cx.simulate_keystrokes("tab");
        settle(cx);
        let now = focused(cx);
        let landed = expected.iter().position(|e| Some(e) == now.as_ref());
        if now != last {
            visited.extend(landed);
        }
        last = now;
    }
    visited
}

#[gpui_kit::test]
fn click_on_a_heading_collapses_and_expands_its_section(cx: &mut TestAppContext) {
    let (panel, cx) = open(cx);
    settle(cx);
    let center = cx.update(|window, _| window.find("resource-section-1").bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
    assert!(
        !read(cx, &panel, |p, _| p.form().section_expanded(1)),
        "a click collapses the section"
    );
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
    assert!(
        read(cx, &panel, |p, _| p.form().section_expanded(1)),
        "a second click expands it again"
    );
}

#[gpui_kit::test]
fn enter_and_space_toggle_a_focused_heading(cx: &mut TestAppContext) {
    let (panel, cx) = open(cx);
    settle(cx);
    let h1 = heading(cx, &panel, 1);
    focus_on(cx, &h1);

    press(cx, "enter");
    assert!(
        !read(cx, &panel, |p, _| p.form().section_expanded(1)),
        "Enter collapses the focused section"
    );
    press(cx, "space");
    assert!(
        read(cx, &panel, |p, _| p.form().section_expanded(1)),
        "Space expands it again"
    );
    press(cx, "space");
    assert!(
        !read(cx, &panel, |p, _| p.form().section_expanded(1)),
        "Space collapses it"
    );
}

#[gpui_kit::test]
fn focus_stays_on_the_heading_after_a_toggle(cx: &mut TestAppContext) {
    let (panel, cx) = open(cx);
    settle(cx);
    let h1 = heading(cx, &panel, 1);
    focus_on(cx, &h1);
    press(cx, "enter");
    assert_eq!(
        focused(cx).as_ref(),
        Some(&h1),
        "focus is still on the heading after collapse"
    );
    press(cx, "space");
    assert_eq!(
        focused(cx).as_ref(),
        Some(&h1),
        "focus is still on the heading after expand"
    );
}

#[gpui_kit::test]
fn tab_visits_headings_and_fields_in_visual_order(cx: &mut TestAppContext) {
    let (panel, cx) = open(cx);
    settle(cx);
    let search = read(cx, &panel, |p, app| p.search_focus(app));
    focus_on(cx, &search);

    let expected = vec![
        heading(cx, &panel, 0),
        field(cx, &panel, 0),
        heading(cx, &panel, 1),
        field(cx, &panel, 1),
        field(cx, &panel, 2),
        heading(cx, &panel, 2),
        field(cx, &panel, 3),
    ];
    assert_eq!(
        tab_order(cx, &expected, expected.len()),
        (0..expected.len()).collect::<Vec<_>>(),
        "Tab visits each heading, then its fields, in visual order"
    );
}

#[gpui_kit::test]
fn tab_skips_the_fields_of_a_collapsed_section(cx: &mut TestAppContext) {
    let (panel, cx) = open(cx);
    settle(cx);
    let h1 = heading(cx, &panel, 1);
    focus_on(cx, &h1);
    press(cx, "enter");
    assert!(!read(cx, &panel, |p, _| p.form().section_expanded(1)));

    // Fields 1 and 2 belong to the collapsed section. They stay in the list so that a Tab
    // landing on either would show up in the result.
    let expected = vec![
        heading(cx, &panel, 0),
        field(cx, &panel, 0),
        heading(cx, &panel, 1),
        field(cx, &panel, 1),
        field(cx, &panel, 2),
        heading(cx, &panel, 2),
        field(cx, &panel, 3),
    ];
    focus_on(cx, &expected[0]);
    // Four Tabs: Epoch field, collapsed heading, Mass heading, Tanks field.
    assert_eq!(
        tab_order(cx, &expected, 4),
        vec![1, 2, 5, 6],
        "Tab skips the fields of the collapsed section"
    );
}
