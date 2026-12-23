//! Saved permission rules, one per action: refuse, ask or allow.
//!
//! The rules live in one settings file that only the user's own clicks change. A file that
//! cannot be used gives no rules at all, so it never loosens anything. The decision itself is
//! in `permissions::decide_with_rule`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::action_types::find_action;
use crate::atomic_write::{FileModePolicy, write_atomic};
use crate::permissions::RiskClass;

/// Largest rules file that is read (16 KiB).
pub const MAX_RULES_FILE_BYTES: u64 = 16 * 1024;
/// Most rules one file may hold.
pub const MAX_RULES: usize = 64;
const RULES_VERSION: u32 = 1;

/// A saved rule for one action.
///
/// `Refuse` applies to any action. `Ask` and `Allow` apply only to `edit` actions, and a rule
/// that would loosen a decision in `read-only` mode is ignored there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionRule {
    Refuse,
    Ask,
    Allow,
}

impl PermissionRule {
    pub fn label(self) -> &'static str {
        match self {
            Self::Refuse => "refuse",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }

    /// True when this rule may be saved for an action of risk class `risk`.
    pub fn applies_to(self, risk: RiskClass) -> bool {
        match self {
            Self::Refuse => true,
            Self::Ask | Self::Allow => risk == RiskClass::Edit,
        }
    }
}

/// The saved rules and where they are kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionRules {
    path: Option<PathBuf>,
    rules: BTreeMap<String, PermissionRule>,
    problem: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    version: u32,
    #[serde(deserialize_with = "unique_rules")]
    rules: BTreeMap<String, PermissionRule>,
}

fn unique_rules<'de, D>(deserializer: D) -> Result<BTreeMap<String, PermissionRule>, D::Error>
where
    D: Deserializer<'de>,
{
    struct UniqueRules;
    impl<'de> Visitor<'de> for UniqueRules {
        type Value = BTreeMap<String, PermissionRule>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("permission rules with unique action names")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut rules = BTreeMap::new();
            while let Some((name, rule)) = map.next_entry::<String, PermissionRule>()? {
                insert_unique(&mut rules, name, rule)?;
            }
            Ok(rules)
        }
    }
    deserializer.deserialize_map(UniqueRules)
}

fn insert_unique<E: serde::de::Error>(
    rules: &mut BTreeMap<String, PermissionRule>,
    name: String,
    rule: PermissionRule,
) -> Result<(), E> {
    if rules.insert(name.clone(), rule).is_some() {
        return Err(E::custom(format!("duplicate permission rule for {name}")));
    }
    Ok(())
}

impl PermissionRules {
    /// No rules and no file.
    pub fn none() -> Self {
        Self::default()
    }

    pub(crate) fn rejected(reason: &str) -> Self {
        Self {
            path: None,
            rules: BTreeMap::new(),
            problem: Some(reason.to_string()),
        }
    }

    /// Reads the rules file at `path`. Never fails. A missing file means no rules. A file that
    /// cannot be used gives no rules and a problem text for the interface.
    pub fn load(path: PathBuf) -> Self {
        match read_rules(&path) {
            Ok(rules) => Self {
                path: Some(path),
                rules,
                problem: None,
            },
            Err(problem) => Self {
                path: Some(path),
                rules: BTreeMap::new(),
                problem: Some(problem),
            },
        }
    }

    /// The settings file the rules are saved to, if one was given.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Why the file was not used, for the interface. `None` when it loaded or is missing.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The saved rule for an action, by its `group.verb` name.
    pub fn rule_for(&self, action: &str) -> Option<PermissionRule> {
        self.rules.get(action).copied()
    }

    /// Every saved rule, sorted by action name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, PermissionRule)> + '_ {
        self.rules.iter().map(|(name, rule)| (name.as_str(), *rule))
    }

    /// Sets or removes the rule for `action` in this copy. The caller checks the name and saves.
    pub(crate) fn set(&mut self, action: &str, rule: Option<PermissionRule>) {
        match rule {
            Some(rule) => {
                self.rules.insert(action.to_string(), rule);
            }
            None => {
                self.rules.remove(action);
            }
        }
    }

    /// The file contents for these rules. Fails when a name or a count is not allowed.
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        validate_rules(&self.rules)?;
        let file = RulesFile {
            version: RULES_VERSION,
            rules: self.rules.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&file)
            .map_err(|err| format!("the rules could not be written: {err}"))?;
        if bytes.len() as u64 > MAX_RULES_FILE_BYTES {
            return Err("the rules file would be too large".to_string());
        }
        Ok(bytes)
    }

    /// Writes these rules to the settings file. The file is created private (0600).
    pub(crate) fn save_to(&self, bytes: &[u8]) -> io::Result<()> {
        let Some(path) = self.path.as_deref() else {
            return Err(io::Error::other("no permission rules file is set"));
        };
        write_atomic(path, bytes, FileModePolicy::Private)
    }
}

fn read_rules(path: &Path) -> Result<BTreeMap<String, PermissionRule>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(_) => {
            return Err(
                "The permission rules file could not be read, so no rules are used.".into(),
            );
        }
    };
    if !meta.file_type().is_file() {
        return Err(
            "The permission rules file is not a regular file, so no rules are used.".into(),
        );
    }
    if meta.len() > MAX_RULES_FILE_BYTES {
        return Err("The permission rules file is too large, so no rules are used.".into());
    }
    let file = File::open(path).map_err(|_| {
        "The permission rules file could not be read, so no rules are used.".to_string()
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_RULES_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| {
            "The permission rules file could not be read, so no rules are used.".to_string()
        })?;
    if bytes.len() as u64 > MAX_RULES_FILE_BYTES {
        return Err("The permission rules file is too large, so no rules are used.".into());
    }
    let parsed: RulesFile = serde_json::from_slice(&bytes).map_err(|err| {
        format!("The permission rules file is not valid ({err}), so no rules are used.")
    })?;
    if parsed.version != RULES_VERSION {
        return Err(
            "The permission rules file has an unknown version, so no rules are used.".into(),
        );
    }
    validate_rules(&parsed.rules)
        .map_err(|reason| format!("The permission rules file was not used: {reason}."))?;
    Ok(parsed.rules)
}

/// Every name must be a canonical action name, and each rule must fit the action's risk class.
/// One bad entry rejects the whole file, so nothing from it is applied.
fn validate_rules(rules: &BTreeMap<String, PermissionRule>) -> Result<(), String> {
    if rules.len() > MAX_RULES {
        return Err(format!("more than {MAX_RULES} rules"));
    }
    for (name, rule) in rules {
        let Some(def) = find_action(name) else {
            return Err(format!("it names an unknown action, {name}"));
        };
        if def.name != name {
            return Err(format!(
                "use the action name, not the tool name, for {name}"
            ));
        }
        if !rule.applies_to(def.risk) {
            return Err(format!(
                "{} can only apply to an edit action, and {name} is not one",
                rule.label()
            ));
        }
    }
    Ok(())
}
