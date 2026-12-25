//! Unit tests for the resource tree model: group order, rows, search and name rules.

use std::collections::BTreeSet;

use super::resource_tree_model::{
    NameError, ResourceGroup, ResourceItem, ResourceRow, check_name, flatten_rows,
};

fn sample() -> Vec<ResourceItem> {
    vec![
        ResourceItem::new("Sat", "Spacecraft", ResourceGroup::Spacecraft),
        ResourceItem::new("Prop", "Propagator", ResourceGroup::Propagators),
        ResourceItem::new("Tank1", "ChemicalTank", ResourceGroup::Hardware),
        ResourceItem::new("SatTwo", "Spacecraft", ResourceGroup::Spacecraft)
            .with_error("bad epoch"),
    ]
}

#[test]
fn groups_follow_gmat_order() {
    let titles: Vec<&str> = ResourceGroup::ALL.iter().map(|g| g.title()).collect();
    assert_eq!(titles.first(), Some(&"Spacecraft"));
    assert_eq!(titles.get(1), Some(&"Formations"));
    assert_eq!(titles.get(2), Some(&"Ground Station"));
    assert_eq!(titles.get(3), Some(&"Hardware"));
    assert_eq!(titles.last(), Some(&"Functions"));
    let at = |title| titles.iter().position(|other| *other == title);
    let prototype = [
        "Spacecraft",
        "Hardware",
        "Propagators",
        "Burns",
        "Solvers",
        "Output",
    ];
    assert!(prototype.map(at).is_sorted(), "{titles:?}");
    assert_eq!(
        titles.len(),
        14,
        "every GMAT resource folder is listed once"
    );
}

#[test]
fn a_group_without_items_has_no_heading() {
    let rows = flatten_rows(&[], &BTreeSet::new(), "");
    assert!(rows.is_empty(), "{rows:?}");
}

#[test]
fn items_sit_under_their_group_in_gmat_order() {
    let rows = flatten_rows(&sample(), &BTreeSet::new(), "");
    let groups: Vec<ResourceGroup> = rows
        .iter()
        .filter_map(|row| match row {
            ResourceRow::Group { group, count, .. } if *count > 0 => Some(*group),
            _ => None,
        })
        .collect();
    assert_eq!(
        groups,
        vec![
            ResourceGroup::Spacecraft,
            ResourceGroup::Hardware,
            ResourceGroup::Propagators
        ]
    );
    // The first row after the Spacecraft heading is its first item.
    assert_eq!(
        rows[0],
        ResourceRow::Group {
            group: ResourceGroup::Spacecraft,
            count: 2,
            expanded: true
        }
    );
    assert_eq!(
        rows[1],
        ResourceRow::Item {
            index: 0,
            group: ResourceGroup::Spacecraft
        }
    );
}

#[test]
fn collapsed_group_shows_only_its_heading() {
    let collapsed = BTreeSet::from([ResourceGroup::Spacecraft]);
    let rows = flatten_rows(&sample(), &collapsed, "");
    assert_eq!(
        rows[0],
        ResourceRow::Group {
            group: ResourceGroup::Spacecraft,
            count: 2,
            expanded: false
        }
    );
    assert_eq!(
        rows.len(),
        3 + 2,
        "two resources are hidden, nothing else is"
    );
}

#[test]
fn search_matches_name_or_type_without_case() {
    let by_name = flatten_rows(&sample(), &BTreeSet::new(), "SATTWO");
    let items: Vec<usize> = by_name
        .iter()
        .filter_map(|row| match row {
            ResourceRow::Item { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(items, vec![3]);

    let by_type = flatten_rows(&sample(), &BTreeSet::new(), "propagator");
    assert_eq!(by_type.len(), 2, "one group heading and one item");
}

#[test]
fn search_hides_groups_without_a_match_and_opens_the_rest() {
    let collapsed = BTreeSet::from([ResourceGroup::Spacecraft]);
    let rows = flatten_rows(&sample(), &collapsed, "tank");
    assert_eq!(
        rows,
        vec![
            ResourceRow::Group {
                group: ResourceGroup::Hardware,
                count: 1,
                expanded: true
            },
            ResourceRow::Item {
                index: 2,
                group: ResourceGroup::Hardware
            },
        ]
    );
}

#[test]
fn blank_search_is_no_search() {
    assert_eq!(
        flatten_rows(&sample(), &BTreeSet::new(), "   "),
        flatten_rows(&sample(), &BTreeSet::new(), "")
    );
}

#[test]
fn accepts_a_gmat_name_and_strips_blanks() {
    assert_eq!(
        check_name("  Sat_2 ", &sample(), None),
        Ok("Sat_2".to_owned())
    );
}

#[test]
fn refuses_an_empty_name() {
    assert_eq!(check_name("   ", &sample(), None), Err(NameError::Empty));
}

#[test]
fn refuses_names_gmat_would_reject() {
    for bad in ["2Sat", "_Sat", "Sat-1", "Sat One", "Sàt", "Sat.X"] {
        assert_eq!(
            check_name(bad, &sample(), None),
            Err(NameError::Invalid),
            "{bad:?} should be refused"
        );
    }
}

#[test]
fn refuses_gmat_keywords() {
    for word in ["GMAT", "Create", "function"] {
        assert_eq!(check_name(word, &sample(), None), Err(NameError::Keyword));
    }
    // Keywords are matched exactly, so a longer name that contains one is fine.
    assert!(check_name("GMATSat", &sample(), None).is_ok());
}

#[test]
fn refuses_a_name_another_resource_has() {
    assert_eq!(
        check_name("Sat", &sample(), None),
        Err(NameError::Duplicate)
    );
    assert_eq!(
        check_name("sat", &sample(), None),
        Ok("sat".to_owned()),
        "names are case sensitive"
    );
}

#[test]
fn renaming_a_resource_to_its_own_name_is_not_a_duplicate() {
    assert_eq!(
        check_name("Sat", &sample(), Some("Sat")),
        Ok("Sat".to_owned())
    );
}

#[test]
fn item_error_is_named_in_the_row_label() {
    let resources = sample();
    let failing = ResourceRow::Item {
        index: 3,
        group: ResourceGroup::Spacecraft,
    };
    let healthy = ResourceRow::Item {
        index: 0,
        group: ResourceGroup::Spacecraft,
    };
    assert_eq!(
        super::resource_tree_rows::row_label(&failing, &resources),
        "SatTwo, Spacecraft, error: bad epoch"
    );
    assert_eq!(
        super::resource_tree_rows::row_label(&healthy, &resources),
        "Sat, Spacecraft"
    );
}
