//! Window tests for what the property page checks and shows before a write: a number field with
//! other text is refused at once, and an unset Boolean shows the engine's default. A refused value scrolls into view.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use ui::components::{
    FieldKind, FieldSpec, FormStatus, ResourceForm, ResourcePanel, ResourcePanelEvent,
};

fn spec(name: &str, kind: FieldKind, value: &str, default: Option<&str>) -> FieldSpec {
    FieldSpec {
        name: name.to_owned(),
        kind,
        value: value.to_owned(),
        allowed: Vec::new(),
        unit: None,
        read_only: false,
        default: default.map(str::to_owned),
    }
}

fn open_panel(
    cx: &mut TestAppContext,
    fields: Vec<FieldSpec>,
) -> (Entity<ResourcePanel>, &mut VisualTestContext) {
    let form = ResourceForm::ready("Sat", "Spacecraft", fields);
    open_in_root(cx, |window, cx| {
        let mut panel = ResourcePanel::new(window, cx);
        panel.set_form(form, window, cx);
        panel
    })
}

fn count_applies(cx: &mut VisualTestContext, panel: &Entity<ResourcePanel>) -> Rc<RefCell<usize>> {
    let count = Rc::new(RefCell::new(0));
    let seen = Rc::clone(&count);
    cx.update(|_, app| {
        app.subscribe(panel, move |_, event: &ResourcePanelEvent, _| {
            if matches!(event, ResourcePanelEvent::Apply { .. }) {
                *seen.borrow_mut() += 1;
            }
        })
        .detach();
    });
    count
}

#[gpui_kit::test]
fn a_number_field_with_other_text_is_not_applied(cx: &mut TestAppContext) {
    let fields = vec![spec("DryMass", FieldKind::Real, "850", None)];
    let (panel, cx) = open_panel(cx, fields);
    let applies = count_applies(cx, &panel);

    cx.update(|_, app| {
        panel.update(app, |panel, cx| {
            panel.set_field_text(0, "850x", cx);
            panel.apply(cx);
        });
    });
    settle(cx);

    assert_eq!(*applies.borrow(), 0, "nothing is sent");
    cx.update(|_, app| {
        let form = panel.read(app).form();
        let field = form.field(0).expect("the field");
        assert_eq!(field.error(), Some("850x is not a number."));
        assert_eq!(field.value(), "850x", "the typed text stays");
        assert_eq!(form.status(), FormStatus::Invalid);
    });

    // A negative number is the engine's to judge, so it is sent.
    cx.update(|_, app| {
        panel.update(app, |panel, cx| {
            panel.set_field_text(0, "-1", cx);
            panel.apply(cx);
        });
    });
    settle(cx);
    assert_eq!(*applies.borrow(), 1);
}

#[gpui_kit::test]
fn an_unset_boolean_shows_the_engine_default(cx: &mut TestAppContext) {
    let fields = vec![
        spec("WriteReport", FieldKind::Boolean, "", Some("true")),
        spec("LeftJustify", FieldKind::Boolean, "", None),
        spec("WriteHeaders", FieldKind::Boolean, "false", Some("true")),
    ];
    let (panel, cx) = open_panel(cx, fields);
    let shown = |cx: &mut VisualTestContext, index: usize| {
        cx.update(|window, _| {
            let id = gpui_kit::ElementId::Name(format!("resource-field-{index}-choice").into());
            let label = window.find(id).label().expect("a label").to_owned();
            label.rsplit(": ").next().unwrap_or_default().to_owned()
        })
    };
    assert_eq!(shown(cx, 0), "true", "the engine's default");
    assert_eq!(shown(cx, 1), "Choose", "no value and no default");
    assert_eq!(shown(cx, 2), "false", "the script's value wins");

    // Picking the other word of a default-on field is a change.
    cx.update(|_, app| panel.update(app, |panel, cx| panel.set_field_text(0, "false", cx)));
    settle(cx);
    assert_eq!(shown(cx, 0), "false");
    cx.update(|_, app| {
        let panel = panel.read(app);
        assert_eq!(panel.form().modified_count(), 1);
        let allowed = panel
            .form()
            .field(0)
            .map(|field| field.spec().allowed.clone());
        assert_eq!(allowed.expect("field"), ["true", "false"]);
    });
}

/// True when the element is on screen, inside the panel.
fn on_screen(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| {
        let panel = window.find("resource-panel").bounds();
        window
            .try_find(id)
            .is_some_and(|found| found.bounds().bottom() <= panel.bottom())
    })
}

#[gpui_kit::test]
fn a_refused_value_below_the_fold_scrolls_its_message_into_view(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..60).map(|index| format!("Field{index}")).collect();
    let fields = names
        .iter()
        .map(|name| spec(name, FieldKind::Real, "1", None))
        .collect();
    let (panel, cx) = open_panel(cx, fields);
    let error = "resource-field-error-Field55";
    assert!(!on_screen(cx, error));

    cx.update(|_, app| {
        panel.update(app, |panel, cx| {
            let message = "The value is not allowed.".to_owned();
            panel.set_errors(&[("Field55".to_owned(), message)], cx);
        });
    });
    settle(cx);
    assert!(on_screen(cx, error), "the message is fully in view");
}
