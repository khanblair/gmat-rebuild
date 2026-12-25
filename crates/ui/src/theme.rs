//! Loads the embedded theme from `assets/themes/app.json` and keeps it in sync
//! with the system light/dark appearance.

use std::borrow::Cow;
use std::rc::Rc;

use gpui_kit::{
    App, Global, Hsla, Window,
    component::{Theme, ThemeConfig, ThemeMode, ThemeSet, try_parse_color},
};
use serde::Deserialize;

use crate::tokens::{MOTION_FAST, MOTION_MEDIUM, MOTION_SLOW};

/// Raw contents of `assets/themes/app.json`, embedded at compile time.
pub const THEME_JSON: &str = include_str!("../../../assets/themes/app.json");

/// IBM Plex font files, embedded at compile time. The family names are set in
/// `assets/themes/app.json`.
const EMBEDDED_FONTS: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/ibm-plex/IBMPlexSans-Regular.ttf"),
    include_bytes!("../../../assets/fonts/ibm-plex/IBMPlexSans-Medium.ttf"),
    include_bytes!("../../../assets/fonts/ibm-plex/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/ibm-plex/IBMPlexMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/ibm-plex/IBMPlexMono-Medium.ttf"),
];

const LIGHT_THEME_NAME: &str = "GMAT Light";
const DARK_THEME_NAME: &str = "GMAT Dark";

/// Errors returned while loading the embedded theme file or fonts.
#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("failed to parse embedded theme file: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("failed to load embedded fonts: {0}")]
    Font(String),
    #[error("missing theme entry: {0}")]
    MissingTheme(&'static str),
    #[error("missing color key {key} in theme {theme}")]
    MissingColor {
        theme: &'static str,
        key: &'static str,
    },
    #[error("invalid color value {value} for {theme}.{key}: {reason}")]
    InvalidColor {
        theme: &'static str,
        key: &'static str,
        value: String,
        reason: String,
    },
}

#[derive(Debug, Deserialize)]
struct ExtraFile {
    gmat: ExtraThemes,
}

#[derive(Debug, Deserialize)]
struct ExtraThemes {
    light: ExtraColors,
    dark: ExtraColors,
}

#[derive(Debug, Deserialize)]
struct ExtraColors {
    space: String,
    ground: String,
    ok_bg: String,
    warn_bg: String,
    err_bg: String,
}

/// Colors stored outside `gpui-kit`'s standard theme struct, still loaded from
/// `assets/themes/app.json`.
#[derive(Debug, Clone, Copy)]
pub struct AppExtraColors {
    /// Background of the 3D view.
    pub space: Hsla,
    /// Window background behind the rounded panels.
    pub ground: Hsla,
    /// Tinted backgrounds of success, warning and error blocks.
    pub ok_bg: Hsla,
    pub warn_bg: Hsla,
    pub err_bg: Hsla,
}

impl Global for AppExtraColors {}

impl AppExtraColors {
    /// Reads the active theme's extra colors from the application state.
    pub fn global(cx: &App) -> Option<&Self> {
        cx.try_global::<Self>()
    }
}

struct ParsedThemeBundle {
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
    light_extra: AppExtraColors,
    dark_extra: AppExtraColors,
    light_row_active: Hsla,
    dark_row_active: Hsla,
}

impl Global for ParsedThemeBundle {}

fn parse_color_field(
    theme: &'static str,
    key: &'static str,
    value: &str,
) -> Result<Hsla, ThemeError> {
    try_parse_color(value).map_err(|err| ThemeError::InvalidColor {
        theme,
        key,
        value: value.to_owned(),
        reason: err.to_string(),
    })
}

fn find_theme(themes: &[ThemeConfig], name: &'static str) -> Result<ThemeConfig, ThemeError> {
    themes
        .iter()
        .find(|theme| theme.name.as_ref() == name)
        .cloned()
        .ok_or(ThemeError::MissingTheme(name))
}

fn parse_extra(theme: &'static str, raw: &ExtraColors) -> Result<AppExtraColors, ThemeError> {
    Ok(AppExtraColors {
        space: parse_color_field(theme, "space", &raw.space)?,
        ground: parse_color_field(theme, "ground", &raw.ground)?,
        ok_bg: parse_color_field(theme, "ok_bg", &raw.ok_bg)?,
        warn_bg: parse_color_field(theme, "warn_bg", &raw.warn_bg)?,
        err_bg: parse_color_field(theme, "err_bg", &raw.err_bg)?,
    })
}

/// Adds the embedded IBM Plex fonts to the text system, so the theme's family
/// names resolve without any font installed on the Mac.
fn load_fonts(cx: &App) -> Result<(), ThemeError> {
    let fonts = EMBEDDED_FONTS
        .iter()
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    cx.text_system()
        .add_fonts(fonts)
        .map_err(|err| ThemeError::Font(err.to_string()))
}

fn load_bundle() -> Result<ParsedThemeBundle, ThemeError> {
    let theme_set: ThemeSet = serde_json::from_str(THEME_JSON)?;
    let extra: ExtraFile = serde_json::from_str(THEME_JSON)?;

    let light = find_theme(&theme_set.themes, LIGHT_THEME_NAME)?;
    let dark = find_theme(&theme_set.themes, DARK_THEME_NAME)?;

    let light_row_raw = light
        .colors
        .list_active
        .as_deref()
        .ok_or(ThemeError::MissingColor {
            theme: LIGHT_THEME_NAME,
            key: "list.active.background",
        })?;
    let dark_row_raw = dark
        .colors
        .list_active
        .as_deref()
        .ok_or(ThemeError::MissingColor {
            theme: DARK_THEME_NAME,
            key: "list.active.background",
        })?;

    let light_row_active =
        parse_color_field(LIGHT_THEME_NAME, "list.active.background", light_row_raw)?;
    let dark_row_active =
        parse_color_field(DARK_THEME_NAME, "list.active.background", dark_row_raw)?;
    let light_extra = parse_extra(LIGHT_THEME_NAME, &extra.gmat.light)?;
    let dark_extra = parse_extra(DARK_THEME_NAME, &extra.gmat.dark)?;

    Ok(ParsedThemeBundle {
        light: Rc::new(light),
        dark: Rc::new(dark),
        light_extra,
        dark_extra,
        light_row_active,
        dark_row_active,
    })
}

/// Initializes the app theme from the embedded `assets/themes/app.json` and
/// applies the current system appearance.
///
/// Call this after `gpui_kit::init(cx)`.
pub fn init_theme(cx: &mut App) -> Result<(), ThemeError> {
    load_fonts(cx)?;
    let bundle = load_bundle()?;
    let light = bundle.light.clone();
    let dark = bundle.dark.clone();

    cx.set_global(bundle);
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
        theme.focus_ring = true;
    });

    sync_system_theme(None, cx);
    Ok(())
}

/// Follows the current window or system light/dark appearance.
pub fn sync_system_theme(window: Option<&mut Window>, cx: &mut App) {
    let mode: ThemeMode = window
        .as_ref()
        .map(|window| window.appearance())
        .unwrap_or_else(|| cx.window_appearance())
        .into();
    apply_theme_mode(mode, window, cx);
}

/// Switches to `mode`, keeping our exact un-clamped `row-active` color, motion
/// timings, and extra colors in step with `assets/themes/app.json`.
pub fn apply_theme_mode(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    Theme::change(mode, window, cx);

    let Some(bundle) = cx.try_global::<ParsedThemeBundle>() else {
        return;
    };
    let (row_active, extra) = if mode.is_dark() {
        (bundle.dark_row_active, bundle.dark_extra)
    } else {
        (bundle.light_row_active, bundle.light_extra)
    };

    cx.set_global(extra);
    Theme::update(cx, |theme| {
        // `gpui-component` caps `list.active.background` and `table.active.background`
        // at alpha 0.2 when applying JSON configs. Restore the exact token value.
        theme.colors.list_active = row_active;
        theme.colors.table_active = row_active;
        theme.tokens.list_active = row_active.into();
        theme.tokens.table_active = row_active.into();
        theme.focus_ring = true;
        theme.motion.duration_fast = MOTION_FAST;
        theme.motion.duration_normal = MOTION_MEDIUM;
        theme.motion.duration_slow = MOTION_SLOW;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_themes_name_the_ibm_plex_families() {
        let theme_set: ThemeSet = serde_json::from_str(THEME_JSON).expect("embedded theme parses");
        for name in [LIGHT_THEME_NAME, DARK_THEME_NAME] {
            let theme = find_theme(&theme_set.themes, name).expect("theme is present");
            assert_eq!(
                theme.font_family.as_deref(),
                Some("IBM Plex Sans"),
                "{name}"
            );
            assert_eq!(
                theme.mono_font_family.as_deref(),
                Some("IBM Plex Mono"),
                "{name}"
            );
        }
    }
}
