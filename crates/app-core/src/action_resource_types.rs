//! Argument and output types for the resource actions: `resource.list`,
//! `resource.get`, `resource.add`, `resource.set`, `resource.rename` and `resource.remove`.

use serde::{Deserialize, Serialize};

/// Most entries `resource.list` returns. A longer list is marked truncated.
pub const MAX_RESOURCE_LIST: usize = 512;
/// Most header fields `resource.get` returns for one resource.
pub const MAX_RESOURCE_FIELDS: usize = 512;
/// Longest field value `resource.get` returns, in characters. A longer value is cut.
pub const MAX_RESOURCE_VALUE_CHARS: usize = 1024;

/// Arguments of `resource.list`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceListArgs {
    pub path: String,
}

/// Arguments of `resource.get`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceGetArgs {
    pub path: String,
    pub name: String,
}

/// Arguments of `resource.add`. `clone_from` names a resource of the same type whose header fields are copied.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceAddArgs {
    pub path: String,
    pub type_name: String,
    pub name: String,
    #[serde(default)]
    pub clone_from: Option<String>,
}

/// Arguments of `resource.set`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceSetArgs {
    pub path: String,
    pub name: String,
    pub field: String,
    pub value: String,
}

/// Arguments of `resource.rename`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRenameArgs {
    pub path: String,
    pub name: String,
    pub new_name: String,
}

/// Arguments of `resource.remove`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRemoveArgs {
    pub path: String,
    pub name: String,
}

/// One resource in a `resource.list` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceEntry {
    pub name: String,
    pub type_name: String,
    /// `mission` when the mission declares it, `include` when an `#Include` file does.
    pub source: String,
    /// The include file's name, for an included resource.
    pub include: Option<String>,
    /// 1-based line of its `Create` statement in its own file.
    pub line: usize,
}

/// One `#Include` of a mission in a `resource.list` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncludeEntry {
    pub name: String,
    /// False when the file is missing, outside the workspace, or cannot be read.
    pub readable: bool,
}

/// Result of `resource.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceListOutput {
    pub path: String,
    pub digest: String,
    pub resources: Vec<ResourceEntry>,
    pub includes: Vec<IncludeEntry>,
    pub truncated: bool,
}

/// One header field of a resource in a `resource.get` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldEntry {
    /// The field path below the resource, for example `Orbit.SMA`.
    pub path: String,
    /// The value as written, without the `=` and the `;`.
    pub value: String,
    /// True when the value is only a prefix of the script's value.
    pub value_truncated: bool,
    /// 1-based line of the assignment.
    pub line: usize,
}

/// Result of `resource.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceGetOutput {
    pub path: String,
    pub digest: String,
    pub name: String,
    pub type_name: String,
    pub source: String,
    pub include: Option<String>,
    pub line: usize,
    pub fields: Vec<FieldEntry>,
    /// True when assignments were omitted after the field limit.
    pub fields_truncated: bool,
    pub truncated: bool,
}
