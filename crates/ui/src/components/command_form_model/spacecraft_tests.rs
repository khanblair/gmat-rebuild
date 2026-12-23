//! A Propagate with several spacecraft shows each one, and an edit keeps the others.

use super::CommandForm;

#[test]
fn propagate_shows_every_spacecraft_and_an_edit_keeps_the_others() {
    let mut form = CommandForm::new(
        "Propagate",
        "Propagate Prop(Sat1, Sat2, Sat3) {Sat1.ElapsedSecs = 60};",
    );
    let names: Vec<&str> = form.fields().iter().map(|field| field.name()).collect();
    assert_eq!(
        names,
        [
            "Propagator",
            "Spacecraft",
            "Spacecraft 2",
            "Spacecraft 3",
            "Stop conditions"
        ]
    );
    assert_eq!(form.field("Spacecraft 2").map(|f| f.value()), Some("Sat2"));
    assert!(form.set_field("Spacecraft 2", "Sat4"));
    assert_eq!(
        form.statement(),
        "Propagate Prop(Sat1, Sat4, Sat3) {Sat1.ElapsedSecs = 60};"
    );
    assert_eq!(form.field("Spacecraft").map(|f| f.value()), Some("Sat1"));
    assert_eq!(form.field("Spacecraft 3").map(|f| f.value()), Some("Sat3"));
}
