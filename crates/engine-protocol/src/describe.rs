//! Payloads for the `describe` answer: creatable resource types, their fields and command names.
//!
//! The host sends one `describe` frame per resource type and per block of command
//! names, then a `summary` frame, then `end`. Each frame stays far below the frame limit.

use serde::{Deserialize, Serialize};

/// One part of a `describe` answer, tagged by `kind` on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DescribeFrame {
    /// One creatable resource type with its fields.
    ResourceType(ResourceTypeFrame),
    /// A block of mission command names.
    Commands(CommandsFrame),
    /// Last part before `end`: which lists were cut short and how many types were skipped.
    Summary(DescribeSummaryFrame),
}

/// A creatable resource type, as reported by the engine's factory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceTypeFrame {
    pub name: String,
    /// Fields the engine reported, capped by the host at 1,000 entries.
    pub fields: Vec<ResourceField>,
    /// True when the host stopped listing fields at its cap.
    pub fields_truncated: bool,
    /// Fields the engine would not report (name or type unreadable). They are counted, never invented.
    pub skipped_fields: u64,
}

/// One field of a resource type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceField {
    pub name: String,
    /// The engine's type name for the field, for example `Real` or `String`.
    #[serde(rename = "type")]
    pub field_type: String,
    /// None when the engine did not report it, for example for Spacecraft element names.
    pub read_only: Option<bool>,
    /// The value a newly created object of this type holds, as GMAT writes it in a script.
    /// None when the engine gives no value, or the value is longer than the host's cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The engine's own list of values for an enumerated field, in the engine's order. Empty
    /// when the engine gives none, or when the host left the list out for going over its cap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The engine's unit for the field, for example `kg`. None when the engine gives none,
    /// or the host left it out as a placeholder or over its length cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// A block of mission command names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandsFrame {
    pub names: Vec<String>,
}

/// Closing part of a `describe` answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DescribeSummaryFrame {
    /// True when the host stopped listing resource types at its cap of 1,000.
    pub resource_types_truncated: bool,
    /// True when the host stopped listing commands at its cap of 1,000.
    pub commands_truncated: bool,
    /// Resource types the engine listed but could not create, so they have no fields.
    pub skipped_types: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_type_round_trips_with_wire_names() {
        let frame = DescribeFrame::ResourceType(ResourceTypeFrame {
            name: "Spacecraft".to_owned(),
            fields: vec![ResourceField {
                name: "SMA".to_owned(),
                field_type: "Real".to_owned(),
                read_only: Some(false),
                default: None,
                choices: Vec::new(),
                unit: None,
            }],
            fields_truncated: false,
            skipped_fields: 2,
        });
        let text = serde_json::to_string(&frame).unwrap();
        assert!(text.contains("\"kind\":\"resource-type\""), "{text}");
        assert!(text.contains("\"type\":\"Real\""), "{text}");
        let back: DescribeFrame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, frame);
    }

    #[test]
    fn unreported_read_only_round_trips_as_null() {
        let text = "{\"kind\":\"resource-type\",\"name\":\"Spacecraft\",\"fields\":[{\"name\":\"SMA\",\"type\":\"Real\",\"read_only\":null}],\"fields_truncated\":false,\"skipped_fields\":0}";
        let frame: DescribeFrame = serde_json::from_str(text).unwrap();
        let DescribeFrame::ResourceType(resource) = &frame else {
            panic!("expected a resource-type part: {frame:?}");
        };
        assert_eq!(resource.fields[0].read_only, None);
        let back = serde_json::to_string(&frame).unwrap();
        assert!(back.contains("\"read_only\":null"), "{back}");
        let again: DescribeFrame = serde_json::from_str(&back).unwrap();
        assert_eq!(again, frame);
    }

    #[test]
    fn default_round_trips_with_and_without_a_value() {
        let with_default = ResourceField {
            name: "DryMass".to_owned(),
            field_type: "Real".to_owned(),
            read_only: Some(false),
            default: Some("850".to_owned()),
            choices: Vec::new(),
            unit: None,
        };
        let text = serde_json::to_string(&with_default).unwrap();
        assert!(text.contains("\"default\":\"850\""), "{text}");
        let back: ResourceField = serde_json::from_str(&text).unwrap();
        assert_eq!(back, with_default);

        let without = ResourceField {
            name: "SMA".to_owned(),
            field_type: "Real".to_owned(),
            read_only: None,
            default: None,
            choices: Vec::new(),
            unit: None,
        };
        let text = serde_json::to_string(&without).unwrap();
        assert!(!text.contains("default"), "{text}");
        let back: ResourceField = serde_json::from_str(&text).unwrap();
        assert_eq!(back, without);
    }

    #[test]
    fn field_without_default_key_reads_as_none() {
        let text = "{\"name\":\"DateFormat\",\"type\":\"String\",\"read_only\":false}";
        let field: ResourceField = serde_json::from_str(text).unwrap();
        assert_eq!(field.default, None);
        let text = "{\"name\":\"DateFormat\",\"type\":\"String\",\"read_only\":false,\"default\":\"TAIModJulian\"}";
        let field: ResourceField = serde_json::from_str(text).unwrap();
        assert_eq!(field.default.as_deref(), Some("TAIModJulian"));
    }

    #[test]
    fn choices_are_optional_on_the_wire() {
        let text = "{\"name\":\"ErrorControl\",\"type\":\"Enumeration\",\"read_only\":false}";
        let field: ResourceField = serde_json::from_str(text).unwrap();
        assert!(field.choices.is_empty(), "{field:?}");
        assert!(!serde_json::to_string(&field).unwrap().contains("choices"));

        let text = "{\"name\":\"SPADSRPInterpolationMethod\",\"type\":\"Enumeration\",\"read_only\":false,\"choices\":[\"Bilinear\",\"Bicubic\"]}";
        let field: ResourceField = serde_json::from_str(text).unwrap();
        assert_eq!(field.choices, ["Bilinear", "Bicubic"]);
        let back: ResourceField =
            serde_json::from_str(&serde_json::to_string(&field).unwrap()).unwrap();
        assert_eq!(back, field);
    }

    #[test]
    fn unit_is_optional_on_the_wire() {
        let text = "{\"name\":\"Pressure\",\"type\":\"Real\",\"read_only\":false,\"unit\":\"kPa\"}";
        let field: ResourceField = serde_json::from_str(text).unwrap();
        assert_eq!(field.unit.as_deref(), Some("kPa"));
        let back: ResourceField =
            serde_json::from_str(&serde_json::to_string(&field).unwrap()).unwrap();
        assert_eq!(back, field);

        let text = "{\"name\":\"SMA\",\"type\":\"Real\",\"read_only\":false}";
        let field: ResourceField = serde_json::from_str(text).unwrap();
        assert_eq!(field.unit, None);
        assert!(!serde_json::to_string(&field).unwrap().contains("unit"));
    }

    #[test]
    fn commands_and_summary_use_kind_tags() {
        let commands = serde_json::to_string(&DescribeFrame::Commands(CommandsFrame {
            names: vec!["Propagate".to_owned()],
        }))
        .unwrap();
        assert!(commands.starts_with("{\"kind\":\"commands\""), "{commands}");
        let summary = DescribeFrame::Summary(DescribeSummaryFrame {
            resource_types_truncated: true,
            commands_truncated: false,
            skipped_types: 3,
        });
        let text = serde_json::to_string(&summary).unwrap();
        assert!(text.starts_with("{\"kind\":\"summary\""), "{text}");
        let back: DescribeFrame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, summary);
    }
}
