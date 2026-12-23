//! Unit tests for the mission tree model: rows, branches, search, the category filter, and the
//! command name rule.

use std::collections::BTreeSet;

use super::mission_tree_model::{
    AddPlace, CommandNameError, MAX_COMMAND_NAME_CHARS, MissionCommand, MissionRow, categories_of,
    check_command_name, command_at, flatten_mission_rows, types_for_place,
};

fn sample() -> Vec<MissionCommand> {
    vec![
        MissionCommand::new("Propagate", "", "Propagation").with_script("Propagate Prop(Sat)"),
        MissionCommand::new("Target", "", "Targeting")
            .branch(vec![
                MissionCommand::new("Vary", "", "Targeting").with_script("Vary DC(dv)"),
                MissionCommand::new("Maneuver", "", "Maneuvers")
                    .with_script("Maneuver Burn(b)")
                    .with_error("Burn not found"),
            ])
            .with_script("Target DC"),
        MissionCommand::new("Report", "", "Output")
            .with_script("Report Sat.X")
            .mark_running(),
    ]
}

fn row(path: &[usize], depth: usize, branch: bool, expanded: bool) -> MissionRow {
    MissionRow {
        path: path.to_vec(),
        depth,
        branch,
        expanded,
    }
}

fn none() -> BTreeSet<Vec<usize>> {
    BTreeSet::new()
}

#[test]
fn branch_starts_open_and_lists_its_children_below_it() {
    let rows = flatten_mission_rows(&sample(), &none(), "", None);
    assert_eq!(
        rows,
        vec![
            row(&[0], 0, false, false),
            row(&[1], 0, true, true),
            row(&[1, 0], 1, false, false),
            row(&[1, 1], 1, false, false),
            row(&[2], 0, false, false),
        ]
    );
}

#[test]
fn collapsed_branch_shows_only_its_own_line() {
    let collapsed: BTreeSet<Vec<usize>> = [vec![1]].into_iter().collect();
    let rows = flatten_mission_rows(&sample(), &collapsed, "", None);
    let paths: Vec<Vec<usize>> = rows.iter().map(|row| row.path.clone()).collect();
    assert_eq!(paths, vec![vec![0], vec![1], vec![2]]);
    assert!(!rows[1].expanded, "the collapsed branch says so");
}

#[test]
fn search_matches_name_type_or_script_and_keeps_the_branch_that_holds_a_match() {
    let rows = flatten_mission_rows(&sample(), &none(), "BURN", None);
    let paths: Vec<Vec<usize>> = rows.iter().map(|row| row.path.clone()).collect();
    assert_eq!(
        paths,
        vec![vec![1], vec![1, 1]],
        "parent kept, others hidden"
    );
    assert!(rows[0].expanded, "a branch with a match is opened");
}

#[test]
fn search_with_no_match_gives_no_rows() {
    assert!(flatten_mission_rows(&sample(), &none(), "nothing like this", None).is_empty());
}

#[test]
fn category_filter_keeps_matching_commands_and_their_branch_for_context() {
    let rows = flatten_mission_rows(&sample(), &none(), "", Some("Targeting"));
    let paths: Vec<Vec<usize>> = rows.iter().map(|row| row.path.clone()).collect();
    assert_eq!(paths, vec![vec![1], vec![1, 0]]);
}

#[test]
fn filter_and_search_must_both_pass_for_a_command() {
    let rows = flatten_mission_rows(&sample(), &none(), "vary", Some("Output"));
    assert!(rows.is_empty(), "Vary is in Targeting, not Output");
}

#[test]
fn command_at_follows_the_path_into_branches_and_ends_on_missing_paths() {
    let commands = sample();
    assert_eq!(
        command_at(&commands, &[1, 1]).map(|c| c.type_name.as_str()),
        Some("Maneuver")
    );
    assert!(command_at(&commands, &[1, 2]).is_none());
    assert!(command_at(&commands, &[]).is_none());
}

#[test]
fn categories_come_out_once_each_in_order_of_first_appearance() {
    assert_eq!(
        categories_of(&sample()),
        vec!["Propagation", "Targeting", "Maneuvers", "Output"]
    );
}

#[test]
fn a_command_name_is_trimmed_and_checked() {
    assert_eq!(check_command_name("  Burn1  "), Ok("Burn1".to_owned()));
    assert_eq!(check_command_name("   "), Err(CommandNameError::Empty));
    assert_eq!(check_command_name("a\nb"), Err(CommandNameError::LineBreak));
    let long = "x".repeat(MAX_COMMAND_NAME_CHARS + 1);
    assert_eq!(check_command_name(&long), Err(CommandNameError::TooLong));
    let edge = "x".repeat(MAX_COMMAND_NAME_CHARS);
    assert_eq!(check_command_name(&edge), Ok(edge.clone()));
}

#[test]
fn an_empty_sequence_has_no_rows() {
    assert!(flatten_mission_rows(&[], &none(), "", None).is_empty());
}

#[test]
fn solver_types_are_offered_only_for_a_place_inside_their_block() {
    let commands = vec![
        MissionCommand::new("Target", "DC1", "Targeting")
            .branch(vec![
                MissionCommand::new("Vary", "", "Targeting").with_script("Vary DC1(Sat.X)"),
            ])
            .with_solver_types(vec!["Vary".to_string(), "Achieve".to_string()]),
    ];
    let common = vec!["Propagate".to_string()];
    let inside = AddPlace::InsertAfter(vec![0, 0]);
    let beside = AddPlace::InsertAfter(vec![0]);
    let append = AddPlace::Append;

    let offered_inside = types_for_place(&commands, &common, Some(&inside));
    assert_eq!(offered_inside, vec!["Propagate", "Vary", "Achieve"]);
    assert_eq!(
        types_for_place(&commands, &common, Some(&beside)),
        vec!["Propagate"]
    );
    assert_eq!(
        types_for_place(&commands, &common, Some(&append)),
        vec!["Propagate"]
    );
    assert_eq!(types_for_place(&commands, &common, None), vec!["Propagate"]);
}
