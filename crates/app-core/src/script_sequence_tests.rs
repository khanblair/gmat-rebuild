//! Unit tests for the sequence tree and the sequence edits.

use super::*;
use crate::script_sequence_edit::{
    insert_commands, move_command, reindent, remove_command, set_command,
};

fn parse(text: &str) -> Script {
    Script::parse(text).expect("script should parse")
}

/// A header, a sequence with a comment above a command, an If with Else, and a Target.
const MISSION: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n%lead\nPropagate Prop(Sat) {Sat.ElapsedSecs = 60};\n\nIf Sat.X > 1;\n  Report Sat.X;\nElse;\n  Report 0;\nEndIf;\nTarget 'tgt';\n  Vary 'v' (Sat.X = 1);\n  Achieve 'a' (Sat.Y = 2);\nEndTarget;\n";

#[test]
fn list_nests_branches_and_keeps_their_lines() {
    let script = parse(MISSION);
    let cmds = sequence(&script).expect("tree");
    let kinds: Vec<&str> = cmds.iter().map(|cmd| cmd.kind.as_str()).collect();
    assert_eq!(kinds, ["Propagate", "If", "Target"]);
    let branch = &cmds[1];
    let body: Vec<&str> = branch
        .children
        .iter()
        .map(|cmd| cmd.kind.as_str())
        .collect();
    assert_eq!(body, ["Report", "Else", "Report"]);
    assert_eq!((branch.line, branch.end_line), (6, 10));
    assert_eq!(cmds[2].name.as_deref(), Some("tgt"));
    assert_eq!(cmds[0].name.as_deref(), Some("Prop"));
}

#[test]
fn unmatched_or_unclosed_branches_are_refused() {
    for bad in [
        "BeginMissionSequence;\nIf x;\n",
        "BeginMissionSequence;\nIf x;\nEndFor;\n",
        "BeginMissionSequence;\nEndIf;\n",
        "BeginMissionSequence;\nElse;\n",
        "BeginMissionSequence;\nTarget 't';\nIf x;\nEndTarget;\nEndIf;\n",
    ] {
        assert!(sequence(&parse(bad)).is_err(), "should refuse {bad:?}");
    }
}

#[test]
fn solver_commands_must_sit_in_a_solver_block() {
    let outside = "BeginMissionSequence;\nAchieve 'a' (Sat.Y = 2);\n";
    assert!(sequence(&parse(outside)).is_err());
    let minimize_in_target =
        "BeginMissionSequence;\nTarget 't';\nMinimize 'm' (Sat.Y);\nEndTarget;\n";
    assert!(sequence(&parse(minimize_in_target)).is_err());
    let ok = "BeginMissionSequence;\nOptimize 'o';\nVary 'v' (Sat.X);\nMinimize 'm' (Sat.Y);\nEndOptimize;\n";
    assert!(sequence(&parse(ok)).is_ok());
}

#[test]
fn a_mission_without_begin_or_with_create_in_the_sequence_is_refused() {
    assert!(sequence(&parse("Create Spacecraft Sat;\n")).is_err());
    assert!(sequence(&parse("BeginMissionSequence;\nCreate Spacecraft X;\n")).is_err());
}

#[test]
fn set_replaces_one_command_and_keeps_the_rest() {
    let script = parse(MISSION);
    let out = set_command(
        MISSION,
        &script,
        4,
        "Propagate Prop(Sat) {Sat.ElapsedSecs = 120};",
    )
    .expect("set");
    assert_eq!(
        out,
        MISSION.replace("{Sat.ElapsedSecs = 60}", "{Sat.ElapsedSecs = 120}")
    );
    let branch = set_command(MISSION, &script, 6, "If Sat.X > 2;").expect("set branch");
    assert!(branch.contains("If Sat.X > 2;\n  Report Sat.X;\nElse;"));
}

#[test]
fn set_edits_each_nested_block_header_without_touching_its_body_or_layout() {
    let text = "BeginMissionSequence;\r\n% keep this comment\r\nTarget DC;\r\n  Optimize Opt;\r\n    If Sat.X > 0;\r\n      For i = 1:2;\r\n        While Sat.X < 3;\r\n          BeginScript;\r\n            % keep this body comment\r\n            Report Sat.X;\r\n          EndScript;\r\n        EndWhile;\r\n      EndFor;\r\n    EndIf;\r\n  EndOptimize;\r\nEndTarget;\r\n";
    let edits = [
        (3, "Target DC;", "Target NewDC;"),
        (4, "Optimize Opt;", "Optimize NewOpt;"),
        (5, "If Sat.X > 0;", "If Sat.X > 1;"),
        (6, "For i = 1:2;", "For i = 1:3;"),
        (7, "While Sat.X < 3;", "While Sat.X < 4;"),
        (8, "BeginScript;", "BeginScript ;"),
    ];
    let script = parse(text);
    for (line, before, after) in edits {
        let changed = set_command(text, &script, line, after).expect("set block header");
        assert_eq!(changed, text.replacen(before, after, 1), "line {line}");
    }
}

#[test]
fn set_refuses_a_header_that_changes_kind_adds_a_statement_or_closes_a_block() {
    let script = parse(MISSION);
    for bad in ["While Sat.X > 1;", "If Sat.X > 1; Report Sat.X;", "EndIf;"] {
        assert!(set_command(MISSION, &script, 6, bad).is_err(), "{bad}");
    }
}

#[test]
fn set_refuses_a_kind_change_two_statements_or_a_missing_semicolon() {
    let script = parse(MISSION);
    assert!(set_command(MISSION, &script, 4, "Maneuver Sat;").is_err());
    assert!(set_command(MISSION, &script, 6, "While Sat.X > 1;").is_err());
    assert!(
        set_command(
            MISSION,
            &script,
            4,
            "Propagate Prop(Sat) {Sat.ElapsedSecs = 1}; Report 1;"
        )
        .is_err()
    );
    assert!(
        set_command(
            MISSION,
            &script,
            4,
            "Propagate Prop(Sat) {Sat.ElapsedSecs = 1}"
        )
        .is_err()
    );
    assert!(
        set_command(
            MISSION,
            &script,
            4,
            "Propagate Prop(Sat) {Sat.ElapsedSecs = 1}\n;"
        )
        .is_err()
    );
}

#[test]
fn set_refuses_a_command_sharing_its_line() {
    let text = "BeginMissionSequence;\nPropagate Prop1; Propagate Prop2;\n";
    let script = parse(text);
    assert!(set_command(text, &script, 2, "Propagate New;").is_err());
    assert_eq!(text.matches("Propagate").count(), 2);
}

#[test]
fn insert_after_a_command_takes_its_indent() {
    let script = parse(MISSION);
    let out = insert_commands(MISSION, &script, Some(4), "Report Sat.X;").expect("insert");
    assert_eq!(
        out,
        MISSION.replace(
            "{Sat.ElapsedSecs = 60};\n",
            "{Sat.ElapsedSecs = 60};\nReport Sat.X;\n"
        )
    );
    let inside = insert_commands(MISSION, &script, Some(7), "Report 2;").expect("insert in body");
    assert!(inside.contains("  Report Sat.X;\n  Report 2;\nElse;\n"));
}

#[test]
fn insert_at_the_top_goes_after_begin() {
    let script = parse(MISSION);
    let out = insert_commands(MISSION, &script, None, "Report 0;").expect("insert");
    assert!(out.starts_with("Create Spacecraft Sat;\nBeginMissionSequence;\nReport 0;\n%lead\n"));
}

#[test]
fn insert_keeps_crlf_line_endings() {
    let text = MISSION.replace('\n', "\r\n");
    let script = parse(&text);
    let out = insert_commands(&text, &script, Some(4), "Report Sat.X;").expect("insert");
    assert!(out.contains("Report Sat.X;\r\n"));
    assert!(!out.replace("\r\n", "").contains('\n'));
}

#[test]
fn insert_refuses_text_that_is_not_whole_balanced_commands() {
    let script = parse(MISSION);
    assert!(insert_commands(MISSION, &script, Some(4), "If x;").is_err());
    assert!(insert_commands(MISSION, &script, Some(4), "Report 1;\nEndIf;").is_err());
    assert!(insert_commands(MISSION, &script, Some(4), "Report 1").is_err());
    assert!(insert_commands(MISSION, &script, Some(4), "Create Spacecraft X;").is_err());
    assert!(insert_commands(MISSION, &script, Some(4), "Vary 'v' (Sat.X);").is_err());
    assert!(insert_commands(MISSION, &script, Some(99), "Report 1;").is_err());
}

#[test]
fn move_takes_a_branch_and_puts_it_at_the_top() {
    let script = parse(MISSION);
    let out = move_command(MISSION, &script, 6, None).expect("move");
    let expected = "Create Spacecraft Sat;\nBeginMissionSequence;\nIf Sat.X > 1;\n  Report Sat.X;\nElse;\n  Report 0;\nEndIf;\n%lead\nPropagate Prop(Sat) {Sat.ElapsedSecs = 60};\n\nTarget 'tgt';\n  Vary 'v' (Sat.X = 1);\n  Achieve 'a' (Sat.Y = 2);\nEndTarget;\n";
    assert_eq!(out, expected);
}

#[test]
fn move_takes_the_lead_in_comments_to_the_end() {
    let script = parse(MISSION);
    let out = move_command(MISSION, &script, 4, Some(11)).expect("move");
    let expected = "Create Spacecraft Sat;\nBeginMissionSequence;\n\nIf Sat.X > 1;\n  Report Sat.X;\nElse;\n  Report 0;\nEndIf;\nTarget 'tgt';\n  Vary 'v' (Sat.X = 1);\n  Achieve 'a' (Sat.Y = 2);\nEndTarget;\n%lead\nPropagate Prop(Sat) {Sat.ElapsedSecs = 60};\n";
    assert_eq!(out, expected);
}

#[test]
fn move_refuses_a_command_into_itself_or_a_solver_outside_its_block() {
    let script = parse(MISSION);
    assert!(move_command(MISSION, &script, 6, Some(7)).is_err());
    assert!(move_command(MISSION, &script, 6, Some(6)).is_err());
    assert!(move_command(MISSION, &script, 13, Some(4)).is_err());
}

#[test]
fn move_refuses_crossing_an_else_marker() {
    let script = parse(MISSION);
    assert!(move_command(MISSION, &script, 7, Some(8)).is_err());
}

/// A `Report` inside a `For` that sits in the body of an `If`, and a `Report` in its `Else`.
const NESTED: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\nIf Sat.X > 1;\n   For i = 1:1:2;\n      Report r Sat.X;\n   EndFor;\nElse;\n   Report r 0;\nEndIf;\n";

#[test]
fn move_refuses_a_nested_command_across_an_else_either_way() {
    let script = parse(NESTED);
    // From the body of the If, through the For, to the Else branch.
    assert!(move_command(NESTED, &script, 5, Some(7)).is_err());
    // From the Else branch to a place inside the For in the body of the If.
    assert!(move_command(NESTED, &script, 8, Some(5)).is_err());
}

#[test]
fn move_out_of_a_for_still_works() {
    let script = parse(NESTED);
    // Out of the For, still inside the If body (after the For, before the Else).
    let inside = move_command(NESTED, &script, 5, Some(4)).expect("move inside the If body");
    assert!(inside.contains("EndFor;\n   Report r Sat.X;\nElse;"));
    // Out of the For and the If, to after the EndIf.
    let outside = move_command(NESTED, &script, 5, Some(3)).expect("move after the EndIf");
    assert!(outside.contains("EndIf;\nReport r Sat.X;\n"));
    // Out of the Else branch to the top of the sequence.
    assert!(move_command(NESTED, &script, 8, None).is_ok());
}

#[test]
fn insert_and_move_after_a_block_use_its_end() {
    let script = parse(MISSION);
    let inserted = insert_commands(MISSION, &script, Some(6), "Report 2;").expect("insert");
    assert!(inserted.contains("EndIf;\nReport 2;\nTarget"));
    let moved = move_command(MISSION, &script, 4, Some(6)).expect("move");
    assert!(moved.contains("EndIf;\n%lead\nPropagate"));
}

#[test]
fn remove_takes_a_command_with_its_comments_and_refuses_a_marker() {
    let script = parse(MISSION);
    let out = remove_command(MISSION, &script, 4).expect("remove");
    assert_eq!(
        out,
        MISSION.replace("%lead\nPropagate Prop(Sat) {Sat.ElapsedSecs = 60};\n", "")
    );
    let branch = remove_command(MISSION, &script, 6).expect("remove branch");
    assert_eq!(
        branch,
        MISSION.replace(
            "If Sat.X > 1;\n  Report Sat.X;\nElse;\n  Report 0;\nEndIf;\n",
            ""
        )
    );
    assert!(remove_command(MISSION, &script, 8).is_err());
}

#[test]
#[ignore = "reads the GMAT samples; run with --ignored"]
fn sample_sequences_parse_or_are_named_in_the_report() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    scripts_under(
        &root.join("third_party/gmat/application/samples"),
        &mut files,
    );
    files.sort();
    assert!(!files.is_empty(), "no .script files found");
    let mut named = Vec::new();
    let mut read = 0usize;
    for file in &files {
        let shown = file.display().to_string();
        let Ok(text) = std::fs::read_to_string(file) else {
            named.push(format!("{shown}: cannot read"));
            continue;
        };
        let Ok(script) = Script::parse(&text) else {
            named.push(format!("{shown}: does not parse"));
            continue;
        };
        match sequence(&script) {
            Ok(_) => read += 1,
            Err(refusal) => named.push(format!("{shown}: {}", refusal.0)),
        }
    }
    eprintln!(
        "sample scripts: {}, sequences read: {read}, named in report: {}",
        files.len(),
        named.len()
    );
    for line in &named {
        eprintln!("{line}");
    }
}

fn scripts_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scripts_under(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "script") {
            out.push(path);
        }
    }
}

#[test]
fn finite_burn_and_file_thrust_are_plain_commands() {
    let script = parse(
        "BeginMissionSequence;\nBeginFiniteBurn Burn(Sat);\nPropagate P(Sat) {Sat.ElapsedSecs = 60};\nEndFiniteBurn Burn(Sat);\nBeginFileThrust Hist(Sat);\nEndFileThrust Hist(Sat);\n",
    );
    let cmds = sequence(&script).expect("tree");
    let kinds: Vec<&str> = cmds.iter().map(|cmd| cmd.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "BeginFiniteBurn",
            "Propagate",
            "EndFiniteBurn",
            "BeginFileThrust",
            "EndFileThrust"
        ]
    );
    assert!(cmds.iter().all(|cmd| cmd.children.is_empty()));
}

#[test]
fn quoted_label_multi_output_and_gmat_assignments_are_read() {
    let script = parse(
        "BeginMissionSequence;\n'Save' RAAN = Sat.RAAN;\n[a, b] = f(x);\nGMAT 'Cost' Cost = 2;\n",
    );
    let cmds = sequence(&script).expect("tree");
    let names: Vec<Option<&str>> = cmds.iter().map(|cmd| cmd.name.as_deref()).collect();
    assert_eq!(cmds.len(), 3);
    assert!(cmds.iter().all(|cmd| cmd.kind == "Assignment"));
    assert_eq!(names, [Some("RAAN"), Some("a"), Some("Cost")]);
}

#[test]
fn set_refuses_a_comment_that_swallows_the_rest_of_the_line() {
    // The comment would hide `EndIf;`, so the If is never closed.
    let nested = "BeginMissionSequence;\nIf x;\nPropagate P(Sat); EndIf;\n";
    let script = parse(nested);
    assert!(set_command(nested, &script, 3, "Propagate P(Sat); %").is_err());
    // The comment would hide `Propagate Moon;`, so the edit changes another command.
    let pair = "BeginMissionSequence;\nPropagate Earth; Propagate Moon;\n";
    let script = parse(pair);
    assert!(set_command(pair, &script, 2, "Propagate Earth; % keep").is_err());
    // A comment is fine when nothing else follows the statement on its line.
    let alone = "BeginMissionSequence;\nPropagate Earth;\nPropagate Moon;\n";
    let script = parse(alone);
    let out = set_command(alone, &script, 2, "Propagate Earth; % keep").expect("set");
    assert_eq!(
        out,
        "BeginMissionSequence;\nPropagate Earth; % keep\nPropagate Moon;\n"
    );
}

#[test]
fn every_edit_reads_its_result_back_and_respects_the_command_cap() {
    let full = format!(
        "BeginMissionSequence;\n{}",
        "Report 1;\n".repeat(MAX_SEQUENCE_COMMANDS)
    );
    let script = parse(&full);
    assert!(insert_commands(&full, &script, Some(2), "Report 2;").is_err());
    assert!(insert_commands(&full, &script, None, "Report 2;").is_err());
    let one_short = format!(
        "BeginMissionSequence;\n{}",
        "Report 1;\n".repeat(MAX_SEQUENCE_COMMANDS - 1)
    );
    let script = parse(&one_short);
    let out = insert_commands(&one_short, &script, Some(2), "Report 2;").expect("insert");
    assert_eq!(out.matches("Report").count(), MAX_SEQUENCE_COMMANDS);
}

#[test]
fn branches_nest_to_the_depth_cap_and_no_deeper() {
    let nest = |depth: usize| {
        let mut text = String::from("BeginMissionSequence;\n");
        text.push_str(&"If a;\n".repeat(depth));
        text.push_str(&"EndIf;\n".repeat(depth));
        text
    };
    assert!(sequence(&parse(&nest(MAX_NESTING_DEPTH))).is_ok());
    let deep = nest(150_000);
    let refusal = sequence(&parse(&deep)).expect_err("deep nesting should be refused");
    // The first If is on line 2, so the 65th If is on line 66.
    assert!(refusal.0.contains("line 66"), "refusal was: {}", refusal.0);
    assert!(refusal.0.contains("nest deeper than 64"));
}

#[test]
fn a_lone_carriage_return_in_new_text_is_refused() {
    let script = parse(MISSION);
    let err = insert_commands(MISSION, &script, Some(4), "Report 1;\rReport 2;")
        .expect_err("lone CR should be refused");
    assert!(err.0.contains("carriage return"), "refusal was: {}", err.0);
    let crlf = insert_commands(MISSION, &script, Some(4), "Report 1;\r\nReport 2;");
    assert!(crlf.is_ok());
}

#[test]
fn reindent_keeps_a_line_with_a_unicode_space() {
    assert_eq!(
        reindent("  Report 1;\n\u{3000}\n", "", "\n"),
        "  Report 1;\n\u{3000}\n"
    );
    assert_eq!(reindent("  A;\n\n  B;\n", "> ", "\n"), "> A;\n\n> B;\n");
}

#[test]
fn a_function_call_line_from_call_line_reads_back_into_the_sequence() {
    use crate::function_signature::{FunctionSignature, call_line};
    let sig = FunctionSignature {
        outputs: vec!["a".to_string(), "b".to_string()],
        inputs: vec!["x".to_string(), "y".to_string()],
    };
    let text = format!("BeginMissionSequence;\n{}\n", call_line("Helper", &sig));
    let cmds = sequence(&parse(&text)).expect("tree");
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].kind, "Assignment");
    assert_eq!(cmds[0].name.as_deref(), Some("a"));
    assert!(cmds[0].children.is_empty());
}
