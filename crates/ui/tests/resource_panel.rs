//! Window tests for the resource property page: keyboard reach, edits, revert, engine messages
//! and lazy row building. Each test runs the page inside `Root`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    Entity, FocusHandle, TestAppContext, VisualTestContext,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use ui::components::{
    FIELD_ROW_PX, FieldKind, FieldSpec, FormStatus, ResourceForm, ResourcePanel, ResourcePanelEvent,
};

/// The extra height the list gives a row that carries the off-list note.
const OFF_LIST_NOTE_PX: f32 = 22.0;

fn spec(name: &str, kind: FieldKind, value: &str) -> FieldSpec {
    FieldSpec {
        name: name.to_owned(),
        kind,
        value: value.to_owned(),
        allowed: Vec::new(),
        unit: None,
        read_only: false,
        default: None,
    }
}

fn sample_form() -> ResourceForm {
    let mut sma = spec("SMA", FieldKind::Real, "7000");
    sma.unit = Some("km".to_owned());
    let mut format = spec("DateFormat", FieldKind::Text, "UTCGregorian");
    format.allowed = vec!["UTCGregorian".to_owned(), "TAIModJulian".to_owned()];
    let mut epoch = spec("Epoch", FieldKind::Text, "26 Dec 2026");
    epoch.read_only = true;
    let plugin = spec("Plugin", FieldKind::Reference, "Earth");
    let mystery = spec(
        "Mystery",
        FieldKind::Unknown("Quaternion".to_owned()),
        "1 0 0 0",
    );
    ResourceForm::ready(
        "Sat",
        "Spacecraft",
        vec![sma, format, epoch, plugin, mystery],
    )
}

fn open_panel(
    cx: &mut TestAppContext,
    form: ResourceForm,
) -> (Entity<ResourcePanel>, &mut VisualTestContext) {
    open_in_root(cx, |window, cx| {
        let mut panel = ResourcePanel::new(window, cx);
        panel.set_form(form, window, cx);
        panel
    })
}

fn with_panel<R>(
    cx: &mut VisualTestContext,
    panel: &Entity<ResourcePanel>,
    read: impl FnOnce(&ResourcePanel, &gpui_kit::App) -> R,
) -> R {
    cx.update(|_, app| read(panel.read(app), app))
}

fn focus_of(
    cx: &mut VisualTestContext,
    panel: &Entity<ResourcePanel>,
    pick: impl FnOnce(&ResourcePanel, &gpui_kit::App) -> Option<FocusHandle>,
) -> FocusHandle {
    with_panel(cx, panel, pick).expect("the control is built and has a focus handle")
}

/// Left-clicks the element whose accessible label is `label`, then lets the frame settle.
fn click_labeled(cx: &mut VisualTestContext, label: &str) {
    cx.update(|window, app| {
        let id = window
            .find_by_label(label)
            .path()
            .last()
            .cloned()
            .expect("a labelled element has a path");
        window.click(id, app);
    });
    settle(cx);
}

#[gpui_kit::test]
fn search_and_action_buttons_are_tab_stops(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let search = focus_of(cx, &panel, |p, app| Some(p.search_focus(app)));
    assert!(tab_reaches(cx, &search), "Tab reaches the search box");

    let script = focus_of(cx, &panel, |p, _| Some(p.script_focus().clone()));
    assert!(tab_reaches(cx, &script), "Tab reaches Show script");

    // Apply and Revert are disabled on a clean page, so Tab skips them until a value changes.
    cx.update(|_, app| panel.update(app, |p, cx| p.set_field_text(0, "7100", cx)));
    settle(cx);
    let apply = focus_of(cx, &panel, |p, _| Some(p.apply_focus().clone()));
    assert!(tab_reaches(cx, &apply), "Tab reaches Apply after an edit");
    let revert = focus_of(cx, &panel, |p, _| Some(p.revert_focus().clone()));
    assert!(tab_reaches(cx, &revert), "Tab reaches Revert after an edit");
}

#[gpui_kit::test]
fn every_text_and_unknown_field_is_a_tab_stop(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    // Index 0 is SMA (Real), 3 is Plugin (Reference), 4 is Mystery (unknown kind).
    for index in [0_usize, 3, 4] {
        let field = focus_of(cx, &panel, move |p, app| p.field_focus(index, app));
        assert!(tab_reaches(cx, &field), "Tab reaches field {index}");
    }
}

#[gpui_kit::test]
fn read_only_value_is_a_tab_stop(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let value = focus_of(cx, &panel, |p, _| p.option_focus(2, None).cloned());
    assert!(
        tab_reaches(cx, &value),
        "Tab reaches the read-only Epoch value"
    );
}

#[gpui_kit::test]
fn cut_value_is_read_only_and_apply_has_no_changes(cx: &mut TestAppContext) {
    let mut cut = spec("ArrayValue", FieldKind::Array, &"x".repeat(1024));
    cut.read_only = true;
    let (panel, cx) = open_panel(cx, ResourceForm::ready("Sat", "Spacecraft", vec![cut]));
    cx.update(|_, app| {
        panel.update(app, |panel, cx| {
            panel.set_truncation(["ArrayValue".to_owned()], false, cx);
        });
    });
    settle(cx);
    let value = focus_of(cx, &panel, |p, _| p.option_focus(0, None).cloned());
    assert!(tab_reaches(cx, &value));
    cx.update(|_, app| panel.update(app, |p, cx| p.set_field_text(0, "short", cx)));
    let changes = with_panel(cx, &panel, |p, _| p.form().changes());
    assert!(changes.is_empty());
}

#[gpui_kit::test]
fn a_choice_button_is_a_tab_stop_and_the_keyboard_picks_a_value(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let button = focus_of(cx, &panel, |p, _| p.option_focus(1, Some(0)).cloned());
    assert!(tab_reaches(cx, &button), "Tab reaches the choice button");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("down down enter");
    settle(cx);
    let value = with_panel(cx, &panel, |p, _| {
        p.form().field(1).map(|f| f.value().to_owned())
    });
    assert_eq!(value.as_deref(), Some("TAIModJulian"), "Enter picks");
}

#[gpui_kit::test]
fn picking_a_choice_makes_one_change(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let button = focus_of(cx, &panel, |p, _| p.option_focus(1, Some(0)).cloned());
    assert!(tab_reaches(cx, &button), "Tab reaches the choice button");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("down down enter");
    settle(cx);
    let changes = with_panel(cx, &panel, |p, _| p.form().changes());
    assert_eq!(
        changes.len(),
        1,
        "the picked field is the one change for Apply"
    );
}

#[gpui_kit::test]
fn value_outside_the_choices_is_not_written_until_one_is_picked(cx: &mut TestAppContext) {
    let mut format = spec("DateFormat", FieldKind::Text, "Other");
    format.allowed = vec!["UTCGregorian".to_owned(), "TAIModJulian".to_owned()];
    let (panel, cx) = open_panel(cx, ResourceForm::ready("Sat", "Spacecraft", vec![format]));
    let (value, changes) = with_panel(cx, &panel, |p, _| {
        (
            p.form().field(0).map(|f| f.value().to_owned()),
            p.form().changes(),
        )
    });
    assert_eq!(
        value.as_deref(),
        Some("Other"),
        "the script value stays shown"
    );
    assert!(changes.is_empty(), "nothing is written before a pick");
}

#[gpui_kit::test]
fn edit_marks_the_page_modified_and_revert_restores(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    cx.update(|_, app| panel.update(app, |p, cx| p.set_field_text(0, "7100", cx)));
    settle(cx);
    let (status, edited, changes) = with_panel(cx, &panel, |p, _| {
        (
            p.form().status(),
            p.form().field(0).is_some_and(|f| f.is_modified()),
            p.form().changes(),
        )
    });
    assert_eq!(status, FormStatus::Modified);
    assert!(edited, "the edited field is marked");
    assert_eq!(
        changes.len(),
        1,
        "only the changed field is listed for Apply"
    );

    cx.update(|window, app| panel.update(app, |p, cx| p.revert(window, cx)));
    settle(cx);
    let status = with_panel(cx, &panel, |p, _| p.form().status());
    assert_eq!(status, FormStatus::Clean);
}

#[gpui_kit::test]
fn engine_message_sits_on_the_field_and_marks_the_page_invalid(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let errors = vec![("SMA".to_owned(), "SMA must be positive".to_owned())];
    cx.update(|_, app| panel.update(app, |p, cx| p.set_errors(&errors, cx)));
    settle(cx);
    let (status, message) = with_panel(cx, &panel, |p, _| {
        (
            p.form().status(),
            p.form().field(0).and_then(|f| f.error().map(str::to_owned)),
        )
    });
    assert_eq!(status, FormStatus::Invalid);
    assert_eq!(message.as_deref(), Some("SMA must be positive"));
}

#[gpui_kit::test]
fn only_rows_on_screen_are_built(cx: &mut TestAppContext) {
    let specs: Vec<FieldSpec> = (0..200)
        .map(|i| spec(&format!("Field{i}"), FieldKind::Real, "1"))
        .collect();
    let (panel, cx) = open_panel(cx, ResourceForm::ready("Big", "Spacecraft", specs));
    let built = with_panel(cx, &panel, |p, _| p.built_rows());
    assert!(built > 0, "visible rows are built");
    assert!(built < 60, "rows off screen are not built: {built} of 200");
}

#[gpui_kit::test]
fn loading_page_builds_no_rows(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, ResourceForm::loading("Sat", "Spacecraft"));
    let (status, built) = with_panel(cx, &panel, |p, _| (p.form().status(), p.built_rows()));
    assert_eq!(status, FormStatus::Loading);
    assert_eq!(built, 0);
}

#[gpui_kit::test]
fn a_choice_button_names_the_selected_value(cx: &mut TestAppContext) {
    // DateFormat holds UTCGregorian, so screen readers hear it in the button's name.
    let (_panel, cx) = open_panel(cx, sample_form());
    let (named, other) = cx.update(|window, _| {
        (
            window
                .try_find_by_label("Time format (DateFormat): UTCGregorian")
                .is_some(),
            window.try_find_by_label("TAIModJulian").is_some(),
        )
    });
    assert!(named, "the button names the selected value");
    assert!(
        !other,
        "the other values are listed only when the menu opens"
    );
}

#[gpui_kit::test]
fn loading_state_replaces_the_previous_fields(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    cx.update(|window, app| {
        panel.update(app, |p, cx| {
            p.set_form(ResourceForm::loading("Other", "Spacecraft"), window, cx);
        });
    });
    settle(cx);
    let (status, fields) = with_panel(cx, &panel, |p, _| {
        (p.form().status(), p.form().fields().len())
    });
    assert_eq!(status, FormStatus::Loading);
    assert_eq!(fields, 0, "the previous resource's fields are gone");
}

const LOAD_FAILURE: &str = "Sat could not be read. The engine reported an unknown type.";

#[gpui_kit::test]
fn failed_read_shows_its_message_and_no_fields(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    cx.update(|window, app| {
        panel.update(app, |p, cx| {
            p.set_load_error(LOAD_FAILURE.to_owned(), Vec::new(), window, cx);
        });
    });
    settle(cx);
    let (fields, message) = with_panel(cx, &panel, |p, _| {
        (p.form().fields().len(), p.load_error().map(str::to_owned))
    });
    assert_eq!(fields, 0, "the previous resource's fields are dropped");
    assert_eq!(message.as_deref(), Some(LOAD_FAILURE));
    let shown = cx.update(|window, _| {
        window
            .find("resource-load-error")
            .label()
            .map(str::to_owned)
    });
    assert_eq!(shown.as_deref(), Some(LOAD_FAILURE), "the message is shown");
}

const WRITE_FAILURE: &str = "SMA must be positive";

#[gpui_kit::test]
fn failed_write_messages_are_listed_under_the_read_error(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let note = format!("SMA: {WRITE_FAILURE}");
    let notes = vec![note.clone()];
    cx.update(|window, app| {
        panel.update(app, |p, cx| {
            p.set_load_error(LOAD_FAILURE.to_owned(), notes, window, cx);
        });
    });
    settle(cx);
    let shown = cx.update(|window, _| {
        window
            .find("resource-load-note-0")
            .label()
            .map(str::to_owned)
    });
    assert_eq!(
        shown.as_deref(),
        Some(note.as_str()),
        "the write message is kept"
    );
}

fn time_system_form(values: &[&str]) -> ResourceForm {
    let mut time = spec("TimeSystem", FieldKind::Text, "UTC");
    time.allowed = values.iter().map(|v| (*v).to_owned()).collect();
    ResourceForm::ready("Sat", "Spacecraft", vec![time])
}

#[gpui_kit::test]
fn choice_with_more_than_three_values_is_one_popup_button(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, time_system_form(&["UTC", "TAI", "TT", "TDB"]));
    let (pop_up, options) = cx.update(|window, _| {
        (
            window
                .try_find_by_label("Time system (TimeSystem): UTC")
                .is_some(),
            window.try_find_by_label("TAI").is_some(),
        )
    });
    assert!(pop_up, "one pop-up button names the field and its value");
    assert!(!options, "the values are not drawn as buttons");

    click_labeled(cx, "Time system (TimeSystem): UTC");
    click_labeled(cx, "TDB");
    let value = with_panel(cx, &panel, |p, _| {
        p.form().field(0).map(|f| f.value().to_owned())
    });
    assert_eq!(value.as_deref(), Some("TDB"), "the pick sets the field");
}

#[gpui_kit::test]
fn choice_with_two_values_is_a_popup_button_too(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, time_system_form(&["UTC", "TAI"]));
    click_labeled(cx, "Time system (TimeSystem): UTC");
    click_labeled(cx, "TAI");
    let value = with_panel(cx, &panel, |p, _| {
        p.form().field(0).map(|f| f.value().to_owned())
    });
    assert_eq!(value.as_deref(), Some("TAI"), "the pick sets the field");
}

#[gpui_kit::test]
fn a_clean_form_draws_apply_and_revert_that_do_nothing(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&events);
    let _subscription = cx.update(|_, app| {
        app.subscribe(&panel, move |_, event: &ResourcePanelEvent, _| {
            sink.borrow_mut().push(event.clone());
        })
    });
    click_labeled(cx, "Apply changes to Sat");
    click_labeled(cx, "Revert changes to Sat");
    assert!(
        events.borrow().is_empty(),
        "a clean page has nothing to apply"
    );

    cx.update(|_, app| panel.update(app, |p, cx| p.set_field_text(0, "7100", cx)));
    settle(cx);
    click_labeled(cx, "Apply changes to Sat");
    assert!(
        matches!(
            events.borrow().as_slice(),
            [ResourcePanelEvent::Apply { .. }]
        ),
        "a change makes Apply work"
    );
}

#[gpui_kit::test]
fn show_script_is_a_header_button(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, sample_form());
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&events);
    let _subscription = cx.update(|_, app| {
        app.subscribe(&panel, move |_, event: &ResourcePanelEvent, _| {
            sink.borrow_mut().push(event.clone());
        })
    });
    click_labeled(cx, "Show the script for Sat");
    assert_eq!(
        events.borrow().as_slice(),
        &[ResourcePanelEvent::ShowScript {
            resource: "Sat".to_owned()
        }],
    );
}

#[gpui_kit::test]
fn a_row_holds_its_off_list_note_in_a_narrow_page(cx: &mut TestAppContext) {
    let mut format = spec("DateFormat", FieldKind::Text, "Zed");
    format.allowed = vec!["UTCGregorian".to_owned(), "TAIModJulian".to_owned()];
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![format]);
    let (_panel, cx) = open_panel(cx, form);

    for width in [900.0, 420.0] {
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(600.0)));
        settle(cx);
        let (row, note) = cx.update(|window, _| {
            let row = gpui_kit::ElementId::Name("resource-row-0".into());
            (
                window.find(row).bounds(),
                window.find("resource-off-list-note").bounds(),
            )
        });
        assert!(
            row.size.height <= gpui_kit::px(FIELD_ROW_PX + OFF_LIST_NOTE_PX),
            "at {width} px the row is taller than its slot: {row:?}"
        );
        assert!(
            note.bottom() <= row.bottom(),
            "at {width} px the note leaves its row: {note:?} {row:?}"
        );
    }
}

#[gpui_kit::test]
fn a_popup_choice_is_picked_with_the_keyboard(cx: &mut TestAppContext) {
    let (panel, cx) = open_panel(cx, time_system_form(&["UTC", "TAI", "TT", "TDB"]));
    let pop_up = focus_of(cx, &panel, |p, _| p.option_focus(0, Some(0)).cloned());
    cx.update(|window, cx| pop_up.focus(window, cx));
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("down down enter");
    settle(cx);
    let value = with_panel(cx, &panel, |p, _| {
        p.form().field(0).map(|f| f.value().to_owned())
    });
    assert_eq!(
        value.as_deref(),
        Some("TAI"),
        "the keys did not pick a value"
    );
}
