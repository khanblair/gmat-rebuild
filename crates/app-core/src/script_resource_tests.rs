//! Unit tests for the resource edits and the value rules.

use super::*;
use crate::script_lex::Script;
use crate::script_resources::{
    LoadBudget, MAX_LOAD_BYTES, MAX_LOAD_TOKENS, MAX_RESOURCES, Model, Origin, check_name,
    check_value,
};

fn model(text: &str) -> Model {
    let script = Script::parse(text).expect("script should parse");
    Model::build(script, Vec::new()).expect("model should build")
}

const MISSION: &str =
    "Create Spacecraft Sat;\nSat.Element1 = 7000; % keep me\nBeginMissionSequence;\n";

#[test]
fn set_changes_only_the_assigning_line() {
    let text = MISSION;
    let out = set_field(text, &model(text), "Sat", "Element1", "7100").expect("set");
    assert_eq!(
        out,
        "Create Spacecraft Sat;\nSat.Element1 = 7100; % keep me\nBeginMissionSequence;\n"
    );
}

#[test]
fn set_adds_a_line_after_the_resource() {
    let text = "Create Spacecraft Sat;\nCreate ForceModel FM;\nBeginMissionSequence;\n";
    let out = set_field(text, &model(text), "Sat", "Element2", "3").expect("set");
    assert_eq!(
        out,
        "Create Spacecraft Sat;\nSat.Element2 = 3;\nCreate ForceModel FM;\nBeginMissionSequence;\n"
    );
}

#[test]
fn set_keeps_crlf_and_adds_a_line_at_end_without_newline() {
    let text = "Create Spacecraft Sat;\r\nBeginMissionSequence;";
    let out = set_field(text, &model(text), "Sat", "Element1", "1").expect("set");
    assert_eq!(
        out,
        "Create Spacecraft Sat;\r\nSat.Element1 = 1;\r\nBeginMissionSequence;"
    );
}

#[test]
fn set_refuses_a_value_that_could_hold_a_second_statement() {
    let text = MISSION;
    let model = model(text);
    assert!(set_field(text, &model, "Sat", "Element1", "1; Sat.Y = 2").is_err());
    assert!(set_field(text, &model, "Sat", "Element1", "1\nSat.Y = 2").is_err());
    assert!(set_field(text, &model, "Sat", "Element1", "1 % c").is_err());
    assert!(set_field(text, &model, "Sat", "Bad Field", "1").is_err());
}

#[test]
fn rename_changes_references_and_not_names_that_contain_it() {
    let text = "Create Spacecraft Sat;\nCreate Spacecraft Satellite;\nSat.X = Satellite.Y;\nBeginMissionSequence;\nPropagate Prop(Sat) {Sat.ElapsedDays = 0.01}; % Sat in comment\n";
    let out = rename_resource(text, &model(text), "Sat", "Bird").expect("rename");
    assert_eq!(
        out,
        "Create Spacecraft Bird;\nCreate Spacecraft Satellite;\nBird.X = Satellite.Y;\nBeginMissionSequence;\nPropagate Prop(Bird) {Bird.ElapsedDays = 0.01}; % Sat in comment\n"
    );
}

#[test]
fn rename_refuses_an_existing_name_and_a_type_clash() {
    let text = "Create Spacecraft Sat;\nCreate Spacecraft Bird;\nBeginMissionSequence;\n";
    assert!(rename_resource(text, &model(text), "Sat", "Bird").is_err());
    let clash = "Create Spacecraft Spacecraft;\nBeginMissionSequence;\n";
    assert!(rename_resource(clash, &model(clash), "Spacecraft", "Bird").is_err());
}

#[test]
fn remove_refuses_while_referenced_and_says_where() {
    let text = "Create Spacecraft Sat;\nCreate Propagator Prop;\nProp.Origin = Sat;\nBeginMissionSequence;\n";
    let err = remove_resource(text, &model(text), "Sat").expect_err("refused");
    assert!(err.0.contains("line 3"), "{}", err.0);
}

#[test]
fn remove_deletes_the_create_line_and_its_assignments() {
    let text = "Create Spacecraft Sat;\nSat.X = 1;\nCreate ForceModel FM;\nBeginMissionSequence;\n";
    let out = remove_resource(text, &model(text), "Sat").expect("remove");
    assert_eq!(out, "Create ForceModel FM;\nBeginMissionSequence;\n");
}

#[test]
fn remove_refuses_a_shared_create_line() {
    let text = "Create Spacecraft Sat, Sat2;\nBeginMissionSequence;\n";
    assert!(remove_resource(text, &model(text), "Sat").is_err());
}

#[test]
fn add_copies_the_fields_of_a_resource_of_the_same_type() {
    let text = "Create Spacecraft Sat;\nSat.Element1 = 7000;\nBeginMissionSequence;\n";
    let out = add_resource(text, &model(text), "Spacecraft", "Sat2", Some("Sat")).expect("add");
    assert_eq!(
        out,
        "Create Spacecraft Sat;\nSat.Element1 = 7000;\nCreate Spacecraft Sat2;\nSat2.Element1 = 7000;\nBeginMissionSequence;\n"
    );
    assert!(add_resource(text, &model(text), "ForceModel", "F2", Some("Sat")).is_err());
}

#[test]
fn value_rules_refuse_hostile_values() {
    for bad in [
        "",
        "1 % c",
        "a = b",
        "1 ... 2",
        "(1",
        "'open",
        "1\n2",
        "1 # x",
        "'a' ]",
        "{1, 2; 3, 4}",
    ] {
        assert!(check_value(bad).is_err(), "should refuse {bad:?}");
    }
    for good in [
        "7000",
        "'Keplerian'",
        "{1, 2, 3}",
        "'a;b%c=d...'",
        "[1 0 0]",
        "[1 0; 0 1]",
    ] {
        assert!(check_value(good).is_ok(), "should accept {good:?}");
    }
}

#[test]
fn semicolon_is_refused_outside_brackets_and_quotes_only() {
    for bad in [
        "1;2",
        "[1 0] ; 2",
        "1 0; 0 1",
        "{1; 2}",
        "(1; 2)",
        "[{1; 2}]",
    ] {
        assert!(check_value(bad).is_err(), "should refuse {bad:?}");
    }
    for good in ["[1 0; 0 1]", "'a;b'", "'x' [2; 3]"] {
        assert!(check_value(good).is_ok(), "should accept {good:?}");
    }
}

#[test]
fn double_quotes_are_refused_even_inside_single_quotes() {
    for bad in ["\"a\"", "'a\"b'", "\"a;b\""] {
        assert!(check_value(bad).is_err(), "should refuse {bad:?}");
    }
    let text = MISSION;
    assert!(set_field(text, &model(text), "Sat", "Element1", "\"7100\"").is_err());
}

#[test]
fn a_byte_order_mark_does_not_hide_a_create_line() {
    let text = "\u{feff}Create Spacecraft Sat;\nBeginMissionSequence;\n";
    let model = model(text);
    assert!(model.resource("Sat").is_some(), "Sat is declared on line 1");
    assert!(add_resource(text, &model, "Spacecraft", "Sat", None).is_err());
    let out = add_resource(text, &model, "Spacecraft", "Sat2", None).expect("add");
    assert!(out.starts_with("\u{feff}Create Spacecraft Sat;"));
}

#[test]
fn reserved_gmat_words_are_refused_as_names() {
    for bad in ["Report", "propagate", "If", "EndTarget", "Vary"] {
        assert!(check_name(bad).is_err(), "should refuse {bad}");
    }
    let text = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
    assert!(rename_resource(text, &model(text), "Sat", "Stop").is_err());
    assert!(add_resource(text, &model(text), "Spacecraft", "While", None).is_err());
}

#[test]
fn the_resource_cap_applies_to_reads_too() {
    let mut text = String::new();
    for index in 0..=MAX_RESOURCES {
        text.push_str(&format!("Create Spacecraft S{index};\n"));
    }
    text.push_str("BeginMissionSequence;\n");
    let script = Script::parse(&text).expect("parses");
    assert!(Model::build(script, Vec::new()).is_err());
}

#[test]
fn fields_are_matched_to_their_resources_in_a_large_header() {
    let mut text = String::new();
    for index in 0..500 {
        text.push_str(&format!(
            "Create Spacecraft S{index};\nS{index}.X = {index};\n"
        ));
    }
    text.push_str("BeginMissionSequence;\n");
    assert_eq!(model(&text).fields.len(), 500);
}

#[test]
fn a_load_is_capped_in_bytes_and_tokens() {
    let mut bytes = LoadBudget::default();
    assert!(bytes.add(MAX_LOAD_BYTES as usize, 10).is_ok());
    assert!(bytes.add(1, 0).is_err());
    let mut tokens = LoadBudget::default();
    assert!(tokens.add(10, MAX_LOAD_TOKENS).is_ok());
    assert!(tokens.add(10, 1).is_err());
}

#[test]
fn a_mission_with_an_include_refuses_rename_and_remove() {
    let text = "Create Spacecraft Sat;\n#Include 'parts.script'\nBeginMissionSequence;\n";
    let script = Script::parse(text).expect("parses");
    let model = Model::build(script, vec![("parts.script".to_string(), None)]).expect("model");
    assert!(rename_resource(text, &model, "Sat", "Bird").is_err());
    assert!(remove_resource(text, &model, "Sat").is_err());
}

fn collect_scripts(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_scripts(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "script") {
            out.push(path);
        }
    }
}

/// Parses every GMAT sample and test fixture, then renames each script resource to a
/// new name and back. The bytes must come back unchanged. A rename that is refused is
/// skipped and counted. Run with `cargo test -p app-core <name> -- --ignored`.
#[test]
#[ignore = "reads the GMAT samples and fixtures; run with --ignored"]
fn real_scripts_parse_and_rename_round_trips() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    collect_scripts(
        &root.join("third_party/gmat/application/samples"),
        &mut files,
    );
    collect_scripts(&root.join("tests/fixtures"), &mut files);
    files.sort();
    assert!(!files.is_empty(), "no .script files found");

    let (mut parsed, mut renamed, mut skipped) = (0usize, 0usize, 0usize);
    let mut failures = Vec::new();
    for file in &files {
        let shown = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .display()
            .to_string();
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(err) => {
                failures.push(format!("{shown}: cannot read: {err}"));
                continue;
            }
        };
        let script = match Script::parse(&text) {
            Ok(script) => script,
            Err(err) => {
                failures.push(format!("{shown}: does not parse: {err:?}"));
                continue;
            }
        };
        parsed += 1;
        let Ok(model) = Model::build(script, Vec::new()) else {
            skipped += 1;
            continue;
        };
        let names: Vec<String> = model
            .resources
            .iter()
            .filter(|res| matches!(res.origin, Origin::Script))
            .map(|res| res.name.clone())
            .collect();
        for name in names {
            match round_trip(&text, &model, &name) {
                Ok(true) => renamed += 1,
                Ok(false) => skipped += 1,
                Err(why) => failures.push(format!("{shown}: {name}: {why}")),
            }
        }
    }
    eprintln!(
        "scripts: {}, parsed: {parsed}, renames round-tripped: {renamed}, skipped: {skipped}",
        files.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Renames `name` to a temporary name and back. `Ok(false)` when the first rename is
/// refused; `Err` when the round trip changes the bytes or the second rename fails.
fn round_trip(text: &str, model: &Model, name: &str) -> Result<bool, String> {
    let Ok(away) = rename_resource(text, model, name, "ZzRoundTrip") else {
        return Ok(false);
    };
    let away_script = Script::parse(&away).map_err(|err| format!("renamed text: {err:?}"))?;
    let away_model = Model::build(away_script, Vec::new())
        .map_err(|_| "renamed model does not build".to_owned())?;
    let back = rename_resource(&away, &away_model, "ZzRoundTrip", name)
        .map_err(|err| format!("rename back refused: {}", err.0))?;
    if back != text {
        return Err("bytes differ after rename and rename back".to_owned());
    }
    Ok(true)
}

#[test]
fn a_clone_copies_every_header_field_of_the_source() {
    let text = "Create Spacecraft Sat;\nSat.Element1 = 7000; % keep me\nSat.Orbit.SMA = 7100;\nGMAT Sat.DryMass = 850;\nSat.Element1 = 7200;\nBeginMissionSequence;\n";
    let out = add_resource(text, &model(text), "Spacecraft", "Sat1", Some("Sat")).expect("clone");
    let header = out.split("BeginMissionSequence;").next().expect("header");
    for line in [
        "Create Spacecraft Sat1;",
        "Sat1.Element1 = 7000;",
        "Sat1.Orbit.SMA = 7100;",
        "Sat1.DryMass = 850;",
        "Sat1.Element1 = 7200;",
    ] {
        assert!(header.contains(line), "missing {line:?} in:\n{header}");
    }
}
