//! Tests verifying `assets/themes/app.json` covers every token in
//! `docs/ui-tokens.md` and meets the contrast rules.

use std::collections::BTreeSet;

use gpui_kit::component::{ThemeConfig, ThemeMode, ThemeSet};
use serde_json::Value;

use crate::{contrast::contrast_ratio, theme::THEME_JSON};

struct TokenSpec {
    name: &'static str,
    theme_key: &'static str,
    light: &'static str,
    dark: &'static str,
}

const REQUIRED_COLOR_TOKENS: &[TokenSpec] = &[
    TokenSpec {
        name: "bg",
        theme_key: "background",
        light: "#FFFFFF",
        dark: "#16191D",
    },
    TokenSpec {
        name: "text",
        theme_key: "foreground",
        light: "#1B1F23",
        dark: "#E6E8EB",
    },
    TokenSpec {
        name: "surface-side",
        theme_key: "sidebar.background",
        light: "#FFFFFF",
        dark: "#16191D",
    },
    TokenSpec {
        name: "surface-muted",
        theme_key: "muted.background",
        light: "#F3F4F6",
        dark: "#1E2328",
    },
    TokenSpec {
        name: "text-muted",
        theme_key: "muted.foreground",
        light: "#525B66",
        dark: "#A0AAB5",
    },
    TokenSpec {
        name: "line",
        theme_key: "border",
        light: "#E3E6EA",
        dark: "#2C3238",
    },
    TokenSpec {
        name: "line-control",
        theme_key: "input.border",
        light: "#868E98",
        dark: "#69737E",
    },
    TokenSpec {
        name: "accent",
        theme_key: "primary.background",
        light: "#0B6B75",
        dark: "#4DB8C2",
    },
    TokenSpec {
        name: "accent",
        theme_key: "ring",
        light: "#0B6B75",
        dark: "#4DB8C2",
    },
    TokenSpec {
        name: "accent",
        theme_key: "link",
        light: "#0B6B75",
        dark: "#4DB8C2",
    },
    TokenSpec {
        name: "accent",
        theme_key: "caret",
        light: "#0B6B75",
        dark: "#4DB8C2",
    },
    TokenSpec {
        name: "accent-hover",
        theme_key: "primary.hover.background",
        light: "#095C65",
        dark: "#63C3CC",
    },
    TokenSpec {
        name: "accent-press",
        theme_key: "primary.active.background",
        light: "#084F57",
        dark: "#3AA6B0",
    },
    TokenSpec {
        name: "on-accent",
        theme_key: "primary.foreground",
        light: "#FFFFFF",
        dark: "#062326",
    },
    TokenSpec {
        name: "row-active",
        theme_key: "list.active.background",
        light: "#E0F0F2",
        dark: "#1F3B40",
    },
    TokenSpec {
        name: "selection",
        theme_key: "selection.background",
        light: "#0B6B752E",
        dark: "#4DB8C242",
    },
    TokenSpec {
        name: "success",
        theme_key: "success.background",
        light: "#256D2B",
        dark: "#6CC070",
    },
    TokenSpec {
        name: "warning",
        theme_key: "warning.background",
        light: "#8A5300",
        dark: "#E0A94A",
    },
    TokenSpec {
        name: "danger",
        theme_key: "danger.background",
        light: "#B3261E",
        dark: "#F2837B",
    },
    TokenSpec {
        name: "info",
        theme_key: "info.background",
        light: "#2F5F96",
        dark: "#8AB4E8",
    },
    TokenSpec {
        name: "scrim",
        theme_key: "overlay",
        light: "#1B1F2361",
        dark: "#0000008C",
    },
    TokenSpec {
        name: "chart.1",
        theme_key: "chart.1",
        light: "#00629B",
        dark: "#56B4E9",
    },
    TokenSpec {
        name: "chart.2",
        theme_key: "chart.2",
        light: "#B34F00",
        dark: "#E69F00",
    },
    TokenSpec {
        name: "chart.3",
        theme_key: "chart.3",
        light: "#007A5A",
        dark: "#2FBF95",
    },
    TokenSpec {
        name: "chart.4",
        theme_key: "chart.4",
        light: "#A34E7C",
        dark: "#E08BB8",
    },
    TokenSpec {
        name: "chart.5",
        theme_key: "chart.5",
        light: "#806000",
        dark: "#F0E442",
    },
    TokenSpec {
        name: "chart.grid",
        theme_key: "chart.grid",
        light: "#E3E6EA",
        dark: "#2C3238",
    },
    TokenSpec {
        name: "ground",
        theme_key: "title_bar.background",
        light: "#ECEEF1",
        dark: "#0E1114",
    },
    TokenSpec {
        name: "ground",
        theme_key: "status_bar.background",
        light: "#ECEEF1",
        dark: "#0E1114",
    },
];

/// Syntax colors that are not also interface tokens: comment and string, light then dark.
const SYNTAX_ONLY_COLORS: [(&str, &str); 2] = [("#5E6772", "#98A2AD"), ("#806000", "#E0C25A")];

const EXTRA_SPACE_LIGHT: &str = "#05070A";
const EXTRA_SPACE_DARK: &str = "#05070A";

fn raw_theme_json() -> Value {
    serde_json::from_str(THEME_JSON).expect("valid JSON")
}

fn find_raw_theme<'a>(root: &'a Value, mode: &str) -> &'a Value {
    root["themes"]
        .as_array()
        .expect("themes array")
        .iter()
        .find(|theme| theme["mode"].as_str() == Some(mode))
        .unwrap_or_else(|| panic!("missing {mode} theme"))
}

fn assert_contrast_at_least(label: &str, fg: &str, bg: &str, min_ratio: f64) {
    let ratio = contrast_ratio(fg, bg).expect("valid hex pair");
    assert!(
        ratio >= min_ratio,
        "{label}: {fg} on {bg} contrast {ratio:.2}:1 is below {min_ratio:.1}:1"
    );
}

#[test]
fn theme_file_parses_as_gpui_kit_theme_set() {
    let set: ThemeSet = serde_json::from_str(THEME_JSON).expect("valid ThemeSet");
    assert_eq!(set.themes.len(), 2);
    assert!(
        set.themes
            .iter()
            .any(|theme| theme.mode == ThemeMode::Light)
    );
    assert!(set.themes.iter().any(|theme| theme.mode == ThemeMode::Dark));
}

#[test]
fn both_themes_declare_every_required_token() {
    let root = raw_theme_json();
    let light = find_raw_theme(&root, "light");
    let dark = find_raw_theme(&root, "dark");

    for spec in REQUIRED_COLOR_TOKENS {
        assert_eq!(
            light["colors"][spec.theme_key].as_str(),
            Some(spec.light),
            "light token {} ({})",
            spec.name,
            spec.theme_key
        );
        assert_eq!(
            dark["colors"][spec.theme_key].as_str(),
            Some(spec.dark),
            "dark token {} ({})",
            spec.name,
            spec.theme_key
        );
    }

    assert_eq!(
        root["gmat"]["light"]["space"].as_str(),
        Some(EXTRA_SPACE_LIGHT)
    );
    assert_eq!(
        root["gmat"]["dark"]["space"].as_str(),
        Some(EXTRA_SPACE_DARK)
    );
}

#[test]
fn theme_file_uses_only_known_gpui_kit_color_keys() {
    let root = raw_theme_json();
    for theme in root["themes"].as_array().expect("themes array") {
        let declared = theme["colors"].as_object().expect("colors object");
        let parsed_config: ThemeConfig =
            serde_json::from_value(theme.clone()).expect("valid ThemeConfig");
        let parsed_value = serde_json::to_value(&parsed_config.colors).expect("serialize colors");
        let parsed_map = parsed_value.as_object().expect("serialized colors object");

        let unknown: Vec<&str> = declared
            .keys()
            .filter(|key| parsed_map.get(key.as_str()).is_none_or(Value::is_null))
            .map(String::as_str)
            .collect();
        assert!(
            unknown.is_empty(),
            "{} declares unknown color keys: {unknown:?}",
            theme["name"]
        );
    }
}

#[test]
fn theme_colors_satisfy_contrast_rules() {
    let root = raw_theme_json();
    for mode in ["light", "dark"] {
        let theme = find_raw_theme(&root, mode);
        let colors = &theme["colors"];
        let get = |key: &str| colors[key].as_str().expect("color token");

        let bg = get("background");
        let text = get("foreground");
        let side = get("sidebar.background");
        let muted = get("muted.background");
        let text_muted = get("muted.foreground");
        let row_active = get("list.active.background");
        let accent = get("primary.background");
        let on_accent = get("primary.foreground");
        let line_control = get("input.border");

        for (surface_name, surface) in [
            ("bg", bg),
            ("surface-side", side),
            ("surface-muted", muted),
            ("row-active", row_active),
        ] {
            assert_contrast_at_least(
                &format!("{mode} text on {surface_name}"),
                text,
                surface,
                4.5,
            );
            assert_contrast_at_least(
                &format!("{mode} text-muted on {surface_name}"),
                text_muted,
                surface,
                4.5,
            );
        }

        assert_contrast_at_least(
            &format!("{mode} on-accent on accent"),
            on_accent,
            accent,
            4.5,
        );
        assert_contrast_at_least(&format!("{mode} accent on bg"), accent, bg, 4.5);
        assert_contrast_at_least(&format!("{mode} line-control on bg"), line_control, bg, 3.0);

        for key in [
            "success.background",
            "warning.background",
            "danger.background",
            "info.background",
        ] {
            let status_fg = get(&key.replace(".background", ".foreground"));
            assert_eq!(status_fg, bg, "{mode} {key} text must use bg");
            assert_contrast_at_least(&format!("{mode} bg on {key}"), status_fg, get(key), 4.5);
        }

        for key in ["chart.1", "chart.2", "chart.3", "chart.4", "chart.5"] {
            assert_contrast_at_least(&format!("{mode} {key} on bg"), get(key), bg, 5.2);
        }
    }
}

fn collect_hex_values(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::String(text) if text.starts_with('#') => {
            out.insert(text.to_ascii_uppercase());
        }
        Value::Array(items) => {
            for item in items {
                collect_hex_values(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_hex_values(item, out);
            }
        }
        _ => {}
    }
}

#[test]
fn theme_file_contains_no_off_palette_hex_values() {
    let root = raw_theme_json();
    for (mode, space) in [("light", EXTRA_SPACE_LIGHT), ("dark", EXTRA_SPACE_DARK)] {
        let mut allowed: BTreeSet<String> = ["#00000000", space]
            .into_iter()
            .map(str::to_owned)
            .collect();
        for spec in REQUIRED_COLOR_TOKENS {
            let hex = if mode == "light" {
                spec.light
            } else {
                spec.dark
            };
            allowed.insert(hex.to_owned());
        }
        for (light, dark) in SYNTAX_ONLY_COLORS {
            allowed.insert((if mode == "light" { light } else { dark }).to_owned());
        }

        let mut found = BTreeSet::new();
        collect_hex_values(find_raw_theme(&root, mode), &mut found);
        let unexpected: Vec<&String> = found.difference(&allowed).collect();
        assert!(
            unexpected.is_empty(),
            "{mode} theme contains hex values outside ui-tokens.md: {unexpected:?}"
        );
    }
}
