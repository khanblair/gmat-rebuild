//! Model of the resource tree: GMAT's resource groups, visible rows, search and GMAT name rules.
//! Nothing here draws. The view in `resource_tree.rs` renders these rows.

use std::collections::BTreeSet;

/// A resource group. The order of the variants is the order GMAT lists its folders in
/// (`ResourceTree.cpp`, "Resources" root): Spacecraft, Formations, Ground Station, Hardware,
/// Burns, Propagators, SolarSystem, Solvers, Output, Interfaces, Variables, Coordinate Systems,
/// Event Locators, Functions. The `Scripts` folder is not a resource, so it is not listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ResourceGroup {
    Spacecraft,
    Formations,
    GroundStation,
    Hardware,
    Propagators,
    Burns,
    SolarSystem,
    Solvers,
    Output,
    Interfaces,
    Variables,
    CoordinateSystems,
    EventLocators,
    Functions,
}

impl ResourceGroup {
    /// Every group, in the order the tree lists them.
    pub const ALL: [ResourceGroup; 14] = [
        ResourceGroup::Spacecraft,
        ResourceGroup::Formations,
        ResourceGroup::GroundStation,
        ResourceGroup::Hardware,
        ResourceGroup::Propagators,
        ResourceGroup::Burns,
        ResourceGroup::SolarSystem,
        ResourceGroup::Solvers,
        ResourceGroup::Output,
        ResourceGroup::Interfaces,
        ResourceGroup::Variables,
        ResourceGroup::CoordinateSystems,
        ResourceGroup::EventLocators,
        ResourceGroup::Functions,
    ];

    /// The heading shown for the group. The words follow GMAT's folder names.
    pub fn title(self) -> &'static str {
        match self {
            ResourceGroup::Spacecraft => "Spacecraft",
            ResourceGroup::Formations => "Formations",
            ResourceGroup::GroundStation => "Ground Station",
            ResourceGroup::Hardware => "Hardware",
            ResourceGroup::Burns => "Burns",
            ResourceGroup::Propagators => "Propagators",
            ResourceGroup::SolarSystem => "SolarSystem",
            ResourceGroup::Solvers => "Solvers",
            ResourceGroup::Output => "Output",
            ResourceGroup::Interfaces => "Interfaces",
            ResourceGroup::Variables => "Variables/Arrays/Strings",
            ResourceGroup::CoordinateSystems => "Coordinate Systems",
            ResourceGroup::EventLocators => "Event Locators",
            ResourceGroup::Functions => "Functions",
        }
    }
}

/// One resource in the mission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceItem {
    pub name: String,
    pub type_name: String,
    pub group: ResourceGroup,
    /// The engine's problem with this resource, if it has one.
    pub error: Option<String>,
}

impl ResourceItem {
    pub fn new(
        name: impl Into<String>,
        type_name: impl Into<String>,
        group: ResourceGroup,
    ) -> Self {
        Self {
            name: name.into(),
            type_name: type_name.into(),
            group,
            error: None,
        }
    }

    /// Marks the resource as having an error.
    pub fn with_error(mut self, message: impl Into<String>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// True when the name or the type contains `lowered_query`. The caller lowercases the query.
    fn matches(&self, lowered_query: &str) -> bool {
        self.name.to_lowercase().contains(lowered_query)
            || self.type_name.to_lowercase().contains(lowered_query)
    }
}

/// One visible line of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceRow {
    /// A group heading. `count` is the number of resources it shows.
    Group {
        group: ResourceGroup,
        count: usize,
        expanded: bool,
    },
    /// A resource, by its index in the caller's list.
    Item { index: usize, group: ResourceGroup },
}

/// Builds the visible rows. Each group that holds a resource is listed, in GMAT's order. An
/// empty group has no row; the Resources "+" still offers its types. A group in `collapsed`
/// shows only its heading. A non-empty `query` matches names and types without case, hides
/// groups with no match, and opens every group that has a match.
pub fn flatten_rows(
    resources: &[ResourceItem],
    collapsed: &BTreeSet<ResourceGroup>,
    query: &str,
) -> Vec<ResourceRow> {
    let lowered = query.trim().to_lowercase();
    let searching = !lowered.is_empty();
    let mut rows = Vec::new();
    for group in ResourceGroup::ALL {
        let matching: Vec<usize> = resources
            .iter()
            .enumerate()
            .filter(|(_, item)| item.group == group)
            .filter(|(_, item)| !searching || item.matches(&lowered))
            .map(|(index, _)| index)
            .collect();
        if matching.is_empty() {
            continue;
        }
        let expanded = searching || !collapsed.contains(&group);
        rows.push(ResourceRow::Group {
            group,
            count: matching.len(),
            expanded,
        });
        if expanded {
            rows.extend(
                matching
                    .into_iter()
                    .map(|index| ResourceRow::Item { index, group }),
            );
        }
    }
    rows
}

/// Why a name is refused. The message is shown next to the edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    Invalid,
    Keyword,
    Duplicate,
}

impl NameError {
    pub fn message(self) -> &'static str {
        match self {
            NameError::Empty => "A name is needed.",
            NameError::Invalid => {
                "Use a letter first, then only letters, digits and underscores (no spaces)."
            }
            NameError::Keyword => "GMAT reserves this word. Choose another name.",
            NameError::Duplicate => "Another resource already has this name.",
        }
    }
}

/// Checks a candidate name against GMAT's rule (`GmatStringUtil::IsValidName`): the name starts
/// with an ASCII letter and continues with ASCII letters, digits or underscores. `GMAT`,
/// `Create` and `function` are reserved. Surrounding blanks are removed first, as GMAT does.
/// `current` is the name being renamed, which does not count as a duplicate of itself.
/// Returns the stripped name when it is accepted.
pub fn check_name(
    candidate: &str,
    resources: &[ResourceItem],
    current: Option<&str>,
) -> Result<String, NameError> {
    let name = candidate.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if matches!(name, "GMAT" | "Create" | "function") {
        return Err(NameError::Keyword);
    }
    let mut chars = name.chars();
    let starts_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    if !starts_ok || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(NameError::Invalid);
    }
    let taken = resources
        .iter()
        .any(|item| item.name == name && Some(item.name.as_str()) != current);
    if taken {
        return Err(NameError::Duplicate);
    }
    Ok(name.to_owned())
}

/// What the tree tells its caller. The caller decides what changes; the tree changes only when
/// the caller sets new data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceTreeEvent {
    /// A resource was selected by the keyboard or the mouse.
    Select { name: String },
    /// A new resource of `type_name` is wanted in `group`. The caller picks its name.
    Add {
        group: ResourceGroup,
        type_name: String,
    },
    /// Copy the named resource. The caller picks the copy's name.
    Clone { name: String },
    /// Rename a resource. `new_name` already passed `check_name`.
    Rename { name: String, new_name: String },
    /// The user confirmed deleting the named resource.
    Delete { name: String },
}
