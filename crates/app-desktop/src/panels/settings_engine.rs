//! The GMAT engine section of Settings: the engine in use, the GMAT folder and the engine
//! plugins. A plugin that is turned off is left out of the startup file the engine hosts write.

use std::fs;
use std::path::Path;

use gpui_kit::{
    AnyElement, App, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _,
    component::{
        ActiveTheme as _, Disableable as _, button::Button, checkbox::Checkbox, h_flex, v_flex,
    },
    div, px,
};
use ui::icons::Glyph;

use super::settings_controls::{hint, mono, row, row_hint, rows};
use super::settings_overlay::EngineView;
use crate::gmat_install::SUPPORTED_VERSION;
use crate::shell::MainWindow;

/// The engine's startup file, under the engine folder.
const STARTUP_FILE: &str = "bin/gmat_startup_file.txt";
/// Most of the startup file that is read.
const STARTUP_LIMIT: u64 = 1024 * 1024;

/// The names on the startup file's `PLUGIN` lines, in file order and each once. The name is the
/// last part of the path on the line, as `engine-host/plugins_off.hpp` reads it.
pub(crate) fn startup_plugins(engine: &Path) -> Vec<String> {
    let path = engine.join(STARTUP_FILE);
    let readable =
        fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() <= STARTUP_LIMIT);
    if !readable {
        return Vec::new();
    }
    fs::read(&path).map_or_else(
        |_| Vec::new(),
        |bytes| plugin_names(&String::from_utf8_lossy(&bytes)),
    )
}

fn plugin_names(startup: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in startup.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !key.starts_with("PLUGIN") {
            continue;
        }
        let value = value.trim_matches([' ', '\t', '\r']);
        let name = value.rsplit('/').next().unwrap_or(value);
        if !name.is_empty() && !name.contains(',') && !names.iter().any(|seen| seen == name) {
            names.push(name.to_owned());
        }
    }
    names
}

pub(crate) fn engine_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let engine = &view.settings.engine;
    rows()
        .child(row("Engine", engine_block(view, engine, cx)))
        .child(row("GMAT data folder", folder_block(view, engine, cx)))
        .child(row("Plugins", plugin_block(view, cx)))
        .child(row_hint(
            "A change applies to the next run, check and script reading. A mission that needs \
             a plugin you turn off does not load.",
            cx,
        ))
        .into_any_element()
}

/// The GMAT release, the paths of the engine in use and the result of checking them.
fn engine_block(
    view: &MainWindow,
    engine: &EngineView,
    cx: &mut Context<MainWindow>,
) -> gpui_kit::Div {
    let version = view
        .engine_version()
        .unwrap_or(SUPPORTED_VERSION)
        .to_owned();
    let folder = engine
        .engine
        .clone()
        .unwrap_or_else(|| "Not set".to_owned());
    let host = engine.host.clone().unwrap_or_else(|| "Not set".to_owned());
    let muted = cx.theme().muted_foreground;
    let (glyph, color, word) = match &engine.status {
        None => (Glyph::Spin, muted, "Checking...".to_owned()),
        Some(Ok(())) => (
            Glyph::Ok,
            cx.theme().success,
            "Engine and host found".to_owned(),
        ),
        Some(Err(reason)) => (Glyph::Err, cx.theme().danger, reason.clone()),
    };
    v_flex()
        .w_full()
        .gap(px(4.0))
        .pt(px(4.0))
        .child(div().child(format!("GMAT {version}")))
        .child(mono(format!("GMAT folder: {folder}"), cx).text_color(muted))
        .child(mono(format!("Engine host: {host}"), cx).text_color(muted))
        .child(status_line(glyph, color, word, cx))
}

/// An icon and a line of text in one color.
fn status_line(glyph: Glyph, color: Hsla, word: String, cx: &App) -> gpui_kit::Div {
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(5.0))
        .text_color(color)
        .child(div().flex_shrink_0().pt(px(2.0)).child(glyph.icon(13.0)))
        .child(hint(word, cx).flex_1().text_color(color))
}

/// The user's own GMAT install, or why there is none, and the folder button. While the folder
/// and the plugins cannot change, the reason is under the button.
fn folder_block(
    view: &MainWindow,
    engine: &EngineView,
    cx: &mut Context<MainWindow>,
) -> gpui_kit::Div {
    let reason = view.engine_change_block();
    let shell = cx.entity().downgrade();
    let install = if engine.install_found {
        let data = format!("Found GMAT {SUPPORTED_VERSION} data (planetary_ephem, gravity)");
        v_flex()
            .w_full()
            .gap(px(6.0))
            .child(mono(engine.install.clone(), cx))
            .child(status_line(Glyph::Ok, cx.theme().success, data, cx))
    } else {
        let reason = engine.install.clone();
        status_line(Glyph::Err, cx.theme().danger, reason, cx)
    };
    let choose = Button::new("settings-choose-gmat")
        .outline()
        .label("Choose folder")
        .accessibility_label("Choose GMAT folder")
        .disabled(reason.is_some())
        .on_click(move |_, _, cx| {
            let _ = shell.update(cx, |this, cx| this.choose_gmat_folder(cx));
        });
    v_flex()
        .w_full()
        .items_start()
        .gap(px(6.0))
        .pt(px(4.0))
        .child(install)
        .child(choose)
        .children(reason.map(|reason| hint(reason, cx)))
}

fn plugin_block(view: &MainWindow, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    let list = v_flex().w_full().gap(px(8.0)).pt(px(4.0));
    if view.settings.engine.plugins.is_empty() {
        let text = match view.settings.engine.status {
            None => "Reading the startup file...",
            _ => "The engine's startup file lists no plugins, or it cannot be read.",
        };
        return list.child(hint(text, cx));
    }
    let blocked = view.gmat_choice_blocked();
    let boxes: Vec<AnyElement> = view
        .settings
        .engine
        .plugins
        .iter()
        .map(|name| plugin_box(view, name, blocked, cx))
        .collect();
    list.children(boxes)
}

fn plugin_box(
    view: &MainWindow,
    name: &str,
    blocked: bool,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let shell = cx.entity().downgrade();
    let on = !view
        .settings
        .prefs
        .plugins_off
        .iter()
        .any(|off| off == name);
    let plugin = name.to_owned();
    div()
        .id(gpui_kit::ElementId::Name(
            format!("settings-plugin-row-{name}").into(),
        ))
        .font_family(cx.theme().mono_font_family.clone())
        .child(
            Checkbox::new(gpui_kit::ElementId::Name(
                format!("settings-plugin-{name}").into(),
            ))
            .checked(on)
            .disabled(blocked)
            .label(name.to_owned())
            .on_click(move |on, _, cx| {
                let (on, plugin) = (*on, plugin.clone());
                let _ = shell.update(cx, |this, cx| this.set_plugin_enabled(&plugin, on, cx));
            }),
        )
        .into_any_element()
}

impl MainWindow {
    /// Turns an engine plugin on or off, saves the choice and tells the session, so the next
    /// run, check and script reading use it.
    pub(crate) fn set_plugin_enabled(&mut self, name: &str, on: bool, cx: &mut Context<Self>) {
        if self.gmat_choice_blocked() {
            // The page is drawn again, with the reason under the folder button.
            cx.notify();
            return;
        }
        let name = name.to_owned();
        self.change_settings(
            |prefs| {
                prefs.plugins_off.retain(|off| *off != name);
                if !on {
                    prefs.plugins_off.push(name);
                }
            },
            cx,
        );
        app_core::set_plugins_off(&self.settings.prefs.plugins_off);
        self.rebuild_session(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::plugin_names;

    #[test]
    fn only_uncommented_plugin_lines_name_plugins() {
        let startup = "PLUGIN          = ../plugins/libDataInterface\n\
                       #PLUGIN         = ../plugins/libCommented\n\
                       \x20PLUGIN         = ../plugins/libIndented\n\
                       PLUGIN = ../plugins/thinksys/libTLEPropagator \r\n\
                       OUTPUT_PATH     = ../output/\n\
                       PLUGIN = ../other/libDataInterface\n\
                       PLUGIN_EXTRA = libPlain\n\
                       PLUGIN = ../plugins/a,b\n\
                       PLUGIN =\n";
        assert_eq!(
            plugin_names(startup),
            ["libDataInterface", "libTLEPropagator", "libPlain"]
        );
    }
}
