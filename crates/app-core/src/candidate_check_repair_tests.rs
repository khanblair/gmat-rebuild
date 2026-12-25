//! A mission that already fails to load must stay repairable from the form.

use std::env;
use std::fs;
use std::path::Path;

use super::{EditVerdict, MISSION, TempDir, check, edit, faked, session};

const REMAINING: &str = "**** ERROR **** Interpreter Exception: the tank is too small";

/// The verdict on a new `SMA` when the edited copy fails with `REMAINING` and the unedited
/// mission with `old`.
fn repair_sma(tag: &str, old: &'static str) -> EditVerdict {
    let root = TempDir::new(tag);
    let (session, _) = faked(&root, vec![Some(REMAINING), Some(old)]);
    check(&session, &[edit("SMA", "8000")])
}

#[test]
fn an_edit_of_a_field_that_already_failed_is_written_without_a_check() {
    let named = "**** ERROR **** Interpreter Exception: The value of \"x\" for field \"SMA\" \
on object \"Sat\" is not an allowed value.\n**** ERROR **** Interpreter Exception: the tank \
is too small";
    let quoted = "**** ERROR **** Interpreter Exception: a bad number in line:\n   \
\"  4: GMAT Sat.SMA = 7000;\"\n**** ERROR **** Interpreter Exception: the tank is too small";
    let plain = "**** ERROR **** Interpreter Exception: a bad number in line:\n   \
\"  4: Sat.SMA = x;\"";
    for (tag, old) in [("named", named), ("quoted", quoted), ("plain", plain)] {
        let verdict = repair_sma(tag, old);
        let EditVerdict::Unchecked { reason } = verdict else {
            panic!("{tag}: expected no verdict, got {verdict:?}");
        };
        assert!(
            reason.contains("still does not load") && reason.contains("the tank is too small"),
            "{tag}: {reason}"
        );
    }
}

#[test]
fn an_old_error_elsewhere_does_not_excuse_a_new_one() {
    let other_line = "**** ERROR **** Interpreter Exception: a bad number in line:\n   \
\"  5: GMAT Sat.ECC = x;\"";
    let like_named = "**** ERROR **** Interpreter Exception: a bad number in line:\n   \
\"  4: GMAT MySat.SMA = x;\"";
    // The field of one error and the object of another.
    let split = "**** ERROR **** Interpreter Exception: bad field \"SMA\" on object \"Probe\"\n\
**** ERROR **** Interpreter Exception: bad field \"ECC\" on object \"Sat\"";
    for (tag, old) in [
        ("line", other_line),
        ("object", like_named),
        ("split", split),
    ] {
        let verdict = repair_sma(tag, old);
        assert!(
            matches!(&verdict, EditVerdict::Refused { field, .. } if field == "SMA"),
            "{tag}: {verdict:?}"
        );
    }
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn the_engine_lets_one_of_two_bad_values_be_repaired() {
    let root = TempDir::new("engine-repair");
    let broken = MISSION
        .replace("Sat.DryMass = 850;", "Sat.DryMass = 850x;")
        .replace("Sat.ECC = 0.001;", "Sat.ECC = 0.001y;");
    fs::write(root.0.join("missions/main.script"), &broken).expect("write mission");
    let host = env::var_os("GMAT_HOST").expect("GMAT_HOST must be set for ignored tests");
    let engine = env::var_os("GMAT_ENGINE").expect("GMAT_ENGINE must be set for ignored tests");
    let session = session(&root).with_engine_paths(Path::new(&host), Path::new(&engine));
    for (field, value, left) in [("ECC", "0.002", "DryMass"), ("DryMass", "900", "ECC")] {
        let verdict = check(&session, &[edit(field, value)]);
        println!("{field} = {value}: {verdict:?}");
        let EditVerdict::Unchecked { reason } = verdict else {
            panic!("{field}: expected no verdict, got {verdict:?}");
        };
        assert!(reason.contains(left), "{field}: {reason}");
    }
}
