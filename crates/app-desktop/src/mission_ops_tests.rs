//! Unit tests for the pure helpers of `mission_ops`: placement, the text of renames and edits,
//! the tree rows and the parsing of a `sequence.list` answer.

use std::collections::BTreeMap;

use serde_json::json;
use ui::components::CommandForm;

use crate::command_templates::{addable_command_types, command_template};
use crate::mission_ops::{
    BLOCK_START_REFUSAL, ListedCommand, Place, SeqWrite, after_place, append_place, before_place,
    edit_write, listed_at, move_place, parse_listing, read_only_reason, rename_write, renamed_text,
    shared_start_lines, tree_commands,
};
use crate::resource_ops::ResourceRecord;

fn plain(kind: &str, line: usize, name: Option<&str>, text: &str) -> ListedCommand {
    ListedCommand {
        kind: kind.to_string(),
        name: name.map(str::to_string),
        text: text.to_string(),
        text_cut: false,
        line,
        end_line: line,
        children: Vec::new(),
    }
}

fn block(kind: &str, line: usize, end_line: usize, children: Vec<ListedCommand>) -> ListedCommand {
    ListedCommand {
        end_line,
        children,
        ..plain(kind, line, None, kind)
    }
}

/// Lines 1 to 3 are top-level commands; line 2 is an `If` block with two children on lines 5 and 6.
fn sample() -> Vec<ListedCommand> {
    vec![
        plain(
            "Propagate",
            1,
            Some("Prop"),
            "Propagate Prop(Sat) {Sat.ElapsedSecs = 60};",
        ),
        block(
            "If",
            2,
            8,
            vec![
                plain("Assignment", 5, None, "x = 1;"),
                plain("Report", 6, None, "Report Sat;"),
            ],
        ),
        plain("Report", 9, None, "Report Sat;"),
    ]
}

#[test]
fn append_goes_after_the_last_top_level_command() {
    assert_eq!(append_place(&sample()), Place::After(9));
    assert_eq!(append_place(&[]), Place::Top);
}

#[test]
fn insert_after_uses_the_start_line_of_the_command() {
    assert_eq!(after_place(&sample(), &[1]), Ok(Place::After(2)));
    assert_eq!(after_place(&sample(), &[1, 0]), Ok(Place::After(5)));
}

#[test]
fn insert_before_goes_after_the_sibling_above_or_to_the_top() {
    assert_eq!(before_place(&sample(), &[0]), Ok(Place::Top));
    assert_eq!(before_place(&sample(), &[2]), Ok(Place::After(2)));
    assert_eq!(before_place(&sample(), &[1, 1]), Ok(Place::After(5)));
}

#[test]
fn insert_before_the_first_child_of_a_block_is_refused() {
    assert_eq!(
        before_place(&sample(), &[1, 0]),
        Err(BLOCK_START_REFUSAL.to_string())
    );
}

#[test]
fn move_up_and_down_swap_with_the_neighbour() {
    let commands = sample();
    assert_eq!(
        move_place(&commands, &[0], false),
        Ok(Some(Place::After(2)))
    );
    assert_eq!(move_place(&commands, &[2], true), Ok(Some(Place::After(1))));
    assert_eq!(move_place(&commands, &[1], true), Ok(Some(Place::Top)));
    assert_eq!(move_place(&commands, &[0], true), Ok(None));
    assert_eq!(move_place(&commands, &[2], false), Ok(None));
}

#[test]
fn move_up_to_the_start_of_a_block_is_refused() {
    let commands = sample();
    assert_eq!(
        move_place(&commands, &[1, 1], true),
        Err(BLOCK_START_REFUSAL.to_string())
    );
}

#[test]
fn rename_replaces_the_first_whole_word_only() {
    assert_eq!(
        renamed_text("Propagate Prop(Sat) {};", "Prop", "Tour"),
        Some("Propagate Tour(Sat) {};".to_string())
    );
    assert_eq!(renamed_text("Propagate Propagator;", "Prop", "Tour"), None);
    assert_eq!(renamed_text("x = 1;", "", "y"), None);
    assert_eq!(renamed_text("Sat.SMA = Sat.SMA + 1;", "Sat", "Other"), None);
    assert_eq!(
        renamed_text("Target 'trip';", "trip", "tour"),
        Some("Target 'tour';".to_string())
    );
}

#[test]
fn rename_needs_a_name_and_becomes_a_set() {
    let commands = sample();
    let write = rename_write(&commands[0], "Tour");
    assert_eq!(
        write,
        Ok(SeqWrite::Set {
            line: 1,
            text: "Propagate Tour(Sat) {Sat.ElapsedSecs = 60};".to_string(),
        })
    );
    assert!(rename_write(&commands[2], "Tour").is_err());
}

#[test]
fn shared_line_commands_cannot_be_renamed_in_the_tree() {
    let commands = vec![
        plain("Propagate", 2, Some("P1"), "Propagate P1(Sat);"),
        plain("Propagate", 2, Some("P2"), "Propagate P2(Sat);"),
    ];
    assert!(shared_start_lines(&commands).contains(&2));
    assert!(
        tree_commands(&commands, &BTreeMap::new(), &[])
            .iter()
            .all(|row| !row.can_rename)
    );
}

#[test]
fn a_command_that_shares_its_line_is_read_only_with_a_reason() {
    let commands = vec![
        plain("Propagate", 2, Some("P1"), "Propagate P1(Sat);"),
        plain("Propagate", 2, Some("P2"), "Propagate P2(Sat);"),
        plain("Report", 3, Some("R1"), "Report R1 Sat.X;"),
    ];
    assert!(read_only_reason(&commands, &[0]).is_some_and(|notice| notice.contains("read only")));
    assert!(read_only_reason(&commands, &[1]).is_some());
    assert_eq!(read_only_reason(&commands, &[2]), None);
    assert_eq!(read_only_reason(&commands, &[9]), None);
}

#[test]
fn add_menu_only_offers_commands_with_complete_templates() {
    let resources = vec![
        ResourceRecord {
            name: "Sat".into(),
            type_name: "Spacecraft".into(),
            include: None,
        },
        ResourceRecord {
            name: "Prop".into(),
            type_name: "Propagator".into(),
            include: None,
        },
    ];
    assert_eq!(
        command_template("Propagate", &resources).as_deref(),
        Some("Propagate Prop(Sat) {Sat.ElapsedSecs = 60};")
    );
    assert_eq!(command_template("Maneuver", &resources), None);
    assert!(addable_command_types(&resources).contains(&"Propagate".to_string()));
    assert!(!addable_command_types(&resources).contains(&"Maneuver".to_string()));
}

#[test]
fn edit_is_refused_for_a_cut_text_and_accepts_block_headers() {
    let mut cut = plain("Report", 1, None, "Report Sat;");
    cut.text_cut = true;
    assert!(edit_write(&cut, "Report Sat;").is_err());
    let commands = sample();
    assert_eq!(
        edit_write(&commands[1], "If x == 1;"),
        Ok(SeqWrite::Set {
            line: 2,
            text: "If x == 1;".to_string(),
        })
    );
    assert_eq!(
        edit_write(&commands[2], "Report Sat2;"),
        Ok(SeqWrite::Set {
            line: 9,
            text: "Report Sat2;".to_string(),
        })
    );
}

#[test]
fn edited_block_fields_go_to_sequence_set_without_enabling_rename() {
    let cases = [
        ("Target", "Target DC;", "Targeter", "NewDC"),
        ("Optimize", "Optimize Opt;", "Optimizer", "NewOpt"),
        ("If", "If x > 1;", "Condition", "x > 2"),
        ("For", "For i = 1:2;", "Range", "1:3"),
        ("While", "While x < 3;", "Condition", "x < 4"),
        (
            "BeginScript",
            "BeginScript;",
            "BeginScript",
            "BeginScript ;",
        ),
    ];
    for (kind, text, field, value) in cases {
        let mut form = CommandForm::new(kind, text);
        assert!(form.set_field(field, value), "{kind}");
        let command = ListedCommand {
            text: text.to_string(),
            end_line: 9,
            ..plain(kind, 2, Some("Old"), text)
        };
        assert_eq!(
            edit_write(&command, form.statement()),
            Ok(SeqWrite::Set {
                line: 2,
                text: form.statement().to_string(),
            }),
            "{kind}"
        );
        assert!(rename_write(&command, "New").is_err(), "{kind}");
    }
}

#[test]
fn listed_at_follows_the_path_into_blocks() {
    let commands = sample();
    assert_eq!(listed_at(&commands, &[1, 1]).map(|c| c.line), Some(6));
    assert!(listed_at(&commands, &[1, 2]).is_none());
    assert!(listed_at(&commands, &[]).is_none());
}

#[test]
fn tree_rows_carry_errors_on_their_own_path_and_blocks_hold_children() {
    let commands = sample();
    let mut errors = BTreeMap::new();
    errors.insert(vec![1, 0], "Bad line".to_string());
    let rows = tree_commands(&commands, &errors, &[]);
    assert_eq!(rows.len(), 3);
    assert!(rows[1].is_branch);
    assert_eq!(rows[1].children.len(), 2);
    assert_eq!(rows[1].children[0].error.as_deref(), Some("Bad line"));
    assert!(rows[1].children[1].error.is_none());
    assert_eq!(rows[0].name, "Prop");
}

#[test]
fn parse_reads_the_digest_and_the_nested_commands() {
    let value = json!({
        "path": "missions/a.script",
        "digest": "abc",
        "commands": [{
            "kind": "If",
            "name": null,
            "text": "If x == 1",
            "text_cut": false,
            "line": 2,
            "end_line": 4,
            "children": [{
                "kind": "Assignment",
                "name": null,
                "text": "x = 2;",
                "text_cut": false,
                "line": 3,
                "end_line": 3,
                "children": []
            }]
        }]
    });
    let listing = parse_listing(&value).expect("listing parses");
    assert_eq!(listing.digest, "abc");
    assert_eq!(listing.commands[0].children[0].line, 3);
    assert!(parse_listing(&json!({ "digest": "abc" })).is_none());
}

#[test]
fn categories_follow_gmat_mission_tree_filter_groups() {
    use crate::mission_ops::category_of;
    assert_eq!(category_of("Propagate"), "Physics");
    assert_eq!(category_of("BeginFiniteBurn"), "Physics");
    assert_eq!(category_of("Target"), "Solver");
    assert_eq!(category_of("NonlinearConstraint"), "Solver");
    assert_eq!(category_of("BeginScript"), "Script");
    assert_eq!(category_of("While"), "Control");
    assert_eq!(category_of("Report"), "Report");
    assert_eq!(category_of("Assignment"), "Equation");
    assert_eq!(category_of("Toggle"), "Plot");
    assert_eq!(category_of("CallMatlabFunction"), "Call");
    assert_eq!(category_of("Stop"), "Other");
}

#[test]
fn a_bracketed_line_is_a_function_call_group_in_the_tree() {
    use crate::mission_ops::command_group;
    assert_eq!(command_group("Assignment", "[a, b] = Helper(x);"), "Call");
    assert_eq!(command_group("Assignment", "x = 1;"), "Equation");
}
