//! Theme and shared components.

#![forbid(unsafe_code)]

pub mod components;
pub mod contrast;
pub mod icons;
pub mod kit;
pub mod theme;
pub mod tokens;

#[cfg(test)]
mod theme_tests;

pub use theme::{
    AppExtraColors, THEME_JSON, ThemeError, apply_theme_mode, init_theme, sync_system_theme,
};
pub use tokens::WindowTier;
