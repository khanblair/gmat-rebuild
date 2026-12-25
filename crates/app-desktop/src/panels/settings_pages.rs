//! The sections of the Settings screen, built from the window state at render time. A control
//! that changes a setting calls back into the main window, which applies and saves the change.
//! This file has the appearance, editor, agent and shortcuts sections and picks the one to draw.

use std::rc::Rc;

use agent::SessionConfig;
use gpui_kit::{
    Action, AnyElement, App, Context, InteractiveElement as _, IntoElement, Keystroke,
    ParentElement as _, SharedString, Styled as _, Window,
    component::{ActiveTheme as _, checkbox::Checkbox, h_flex, kbd::Kbd, v_flex},
    div, px,
};
use ui::components::ThinkingEffort;
use ui::icons::Glyph;
use ui::kit::{Segment, segmented};

use super::settings_about::about_page;
use super::settings_access::{permissions_page, providers_page};
use super::settings_controls::{Choose, Dropdown, dropdown, hint, row, row_hint, rows};
use super::settings_data::{data_page, updates_page};
use super::settings_engine::engine_page;
use super::settings_overlay::SettingsSection;
use crate::actions::{
    CloseTab, NewMission, OpenHelp, OpenMission, OpenSettings, RunMission, SaveScript, StopRun,
    ToggleAgentPanel, ToggleLeftPanel, ToggleMessagesPanel,
};
use crate::shell::MainWindow;
use crate::ui_settings::{FONT_SIZES, NewChatMode, ScriptNameDisplay, ThemeChoice};

/// Width of the dropdowns of the Agent section.
const DROPDOWN_WIDTH: f32 = 220.0;

/// The content of one section.
pub(crate) fn section_body(
    view: &MainWindow,
    section: SettingsSection,
    window: &Window,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    match section {
        SettingsSection::Appearance => appearance_page(view, cx),
        SettingsSection::Editor => editor_page(view, cx),
        SettingsSection::Agent => agent_page(view, cx),
        SettingsSection::Providers => providers_page(view),
        SettingsSection::Permissions => permissions_page(view, cx),
        SettingsSection::GmatEngine => engine_page(view, cx),
        SettingsSection::Shortcuts => shortcuts_page(window, cx),
        SettingsSection::Data => data_page(view, cx),
        SettingsSection::Updates => updates_page(view, cx),
        SettingsSection::About => about_page(view, cx),
    }
}

/// Theme and density.
fn appearance_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let shell = cx.entity().downgrade();
    let themes = vec![
        Segment::new(ThemeChoice::System.label()).icon(Glyph::Monitor),
        Segment::new(ThemeChoice::Light.label()).icon(Glyph::Sun),
        Segment::new(ThemeChoice::Dark.label()).icon(Glyph::Moon),
    ];
    let theme_ix = ThemeChoice::ALL
        .iter()
        .position(|choice| *choice == view.resource_book.theme)
        .unwrap_or(0);
    let theme_shell = shell.clone();
    let theme = segmented(
        "settings-theme",
        themes,
        theme_ix,
        move |ix, _, cx| {
            if let Some(choice) = ThemeChoice::ALL.get(ix).copied() {
                let _ = theme_shell.update(cx, |this, cx| this.set_theme_choice(choice, cx));
            }
        },
        cx,
    )
    .into_any_element();
    let density = segmented(
        "settings-density",
        vec![Segment::new("Comfortable"), Segment::new("Compact")],
        usize::from(view.settings.prefs.compact),
        move |ix, _, cx| {
            let _ = shell.update(cx, |this, cx| {
                this.change_settings(|prefs| prefs.compact = ix == 1, cx);
            });
        },
        cx,
    )
    .into_any_element();
    rows()
        .child(row("Theme", theme))
        .child(row("Density", density))
        .child(row_hint(
            "System follows the macOS appearance. Compact makes outline rows 22 px high.",
            cx,
        ))
        .into_any_element()
}

/// The script editor's font size and line numbers, and the field script names.
fn editor_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let shell = cx.entity().downgrade();
    let size_ix = FONT_SIZES
        .iter()
        .position(|size| *size == view.settings.prefs.font_size)
        .unwrap_or(1);
    let size_shell = shell.clone();
    let sizes = segmented(
        "settings-font-size",
        FONT_SIZES
            .iter()
            .map(|size| Segment::new(format!("{size} px")))
            .collect(),
        size_ix,
        move |ix, _, cx| {
            if let Some(size) = FONT_SIZES.get(ix).copied() {
                let _ = size_shell.update(cx, |this, cx| {
                    this.change_settings(|prefs| prefs.font_size = size, cx);
                });
            }
        },
        cx,
    )
    .into_any_element();
    let numbers_shell = shell.clone();
    let numbers = Checkbox::new("settings-line-numbers")
        .checked(view.settings.prefs.line_numbers)
        .label("Show line numbers in the script editor")
        .on_click(move |on, _, cx| {
            let on = *on;
            let _ = numbers_shell.update(cx, |this, cx| {
                this.change_settings(|prefs| prefs.line_numbers = on, cx);
            });
        });
    let names = [ScriptNameDisplay::Always, ScriptNameDisplay::OnHover];
    let script_names = segmented(
        "settings-script-names",
        vec![Segment::new("Always"), Segment::new("On hover")],
        usize::from(view.resource_book.script_names == ScriptNameDisplay::OnHover),
        move |ix, _, cx| {
            if let Some(choice) = names.get(ix).copied() {
                let _ = shell.update(cx, |this, cx| this.set_script_name_display(choice, cx));
            }
        },
        cx,
    )
    .into_any_element();
    rows()
        .child(row("Script font size", sizes))
        .child(row("Line numbers", numbers))
        .child(row("Field script names", script_names))
        .child(row_hint(
            "Script names such as Sat.SMA show under each form label, or only when you point \
             at the label.",
            cx,
        ))
        .into_any_element()
}

/// The mode of new chats, the thinking effort and rows, and the limits of one turn.
fn agent_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let shell = cx.entity().downgrade();
    let mode_shell = shell.clone();
    let mode_ix = NewChatMode::ALL
        .iter()
        .position(|mode| *mode == view.settings.prefs.new_chat_mode)
        .unwrap_or(0);
    let choose_mode: Choose = Rc::new(move |ix, _, cx| {
        if let Some(mode) = NewChatMode::ALL.get(ix).copied() {
            let _ = mode_shell.update(cx, |this, cx| {
                this.change_settings(|prefs| prefs.new_chat_mode = mode, cx);
            });
        }
    });
    let modes = dropdown(
        Dropdown {
            id: "settings-new-chat-mode",
            name: "Mode for new chats",
            options: NewChatMode::ALL
                .iter()
                .map(|mode| SharedString::from(mode.label()))
                .collect(),
            selected: mode_ix,
            width: DROPDOWN_WIDTH,
        },
        choose_mode,
    );
    let effort = effort_dropdown(view, cx);
    let thinking = Checkbox::new("settings-thinking-rows")
        .checked(view.settings.prefs.thinking_rows)
        .label("Show the collapsed thinking row in the chat")
        .on_click(move |on, _, cx| {
            let on = *on;
            let _ = shell.update(cx, |this, cx| {
                this.change_settings(|prefs| prefs.thinking_rows = on, cx);
            });
        });
    rows()
        .child(row("Mode for new chats", modes))
        .child(row_hint(
            "Ask puts each new chat, and the first one at start, back in Ask mode. Bypass is \
             never chosen here.",
            cx,
        ))
        .child(row("Thinking effort", effort))
        .child(row("Thinking rows", thinking))
        .child(row(
            "Limits per turn",
            div().pt(px(4.0)).child(turn_limits()),
        ))
        .into_any_element()
}

/// The saved effort, which the chat box's menu also shows and changes.
fn effort_dropdown(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let shell = cx.entity().downgrade();
    let menu = view.agent_panel().read(cx).thinking_menu().clone();
    let current = menu.read(cx).effort();
    let choose: Choose = Rc::new(move |ix, _, cx| {
        if let Some(effort) = ThinkingEffort::ALL.get(ix).copied() {
            let _ = shell.update(cx, |this, cx| this.choose_thinking_effort(effort, cx));
        }
    });
    let spec = Dropdown {
        id: "settings-thinking-effort",
        name: "Thinking effort",
        options: ThinkingEffort::ALL
            .iter()
            .map(|effort| SharedString::from(effort.label()))
            .collect(),
        selected: ThinkingEffort::ALL
            .iter()
            .position(|effort| *effort == current)
            .unwrap_or(0),
        width: DROPDOWN_WIDTH,
    };
    dropdown(spec, choose).into_any_element()
}

/// The limits the agent session really runs with.
fn turn_limits() -> String {
    let config = SessionConfig::default();
    let mut limits = vec![format!("{} tool calls", config.max_tool_calls)];
    if let Some(time) = config.max_wall_time {
        limits.push(format!("{} minutes", time.as_secs() / 60));
    }
    if let Some(tokens) = config.max_total_tokens {
        limits.push(format!("{} tokens", grouped(tokens)));
    }
    format!(
        "{}. Time spent waiting for your approval does not count.",
        limits.join(", ")
    )
}

/// A number with commas between groups of three digits.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// One row per common action that has a key. Keys are read from the live keymap.
fn shortcuts_page(window: &Window, cx: &App) -> AnyElement {
    let actions: [(&'static str, &dyn Action); 11] = [
        ("New mission", &NewMission),
        ("Open mission", &OpenMission),
        ("Save script", &SaveScript),
        ("Run mission", &RunMission),
        ("Stop run", &StopRun),
        ("Close tab", &CloseTab),
        ("Show or hide the left panel", &ToggleLeftPanel),
        ("Show or hide the agent panel", &ToggleAgentPanel),
        ("Show or hide the messages panel", &ToggleMessagesPanel),
        ("Settings", &OpenSettings),
        ("Help", &OpenHelp),
    ];
    let list = actions.into_iter().filter_map(|(label, action)| {
        binding_of(window, action).map(|stroke| shortcut_row(label, stroke, cx))
    });
    rows()
        .child(hint("These keys are fixed in this version.", cx))
        .child(
            v_flex()
                .id("settings-keys")
                .w_full()
                .gap(px(8.0))
                .children(list),
        )
        .into_any_element()
}

/// The first key bound to an action, or `None` when the action has no key.
fn binding_of(window: &Window, action: &dyn Action) -> Option<Keystroke> {
    let bindings = window.bindings_for_action(action);
    let first = bindings.first()?;
    first.keystrokes().first().map(|key| key.inner().clone())
}

/// One action's name on the left and its key on the right.
fn shortcut_row(label: &'static str, stroke: Keystroke, cx: &App) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .min_w_0()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(Kbd::new(stroke))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{grouped, turn_limits};

    #[test]
    fn large_numbers_are_grouped() {
        assert_eq!(grouped(5), "5");
        assert_eq!(grouped(1_000), "1,000");
        assert_eq!(grouped(1_000_000), "1,000,000");
    }

    #[test]
    fn the_limits_shown_are_the_session_defaults() {
        assert_eq!(
            turn_limits(),
            "50 tool calls, 10 minutes, 1,000,000 tokens. Time spent waiting for your approval \
             does not count."
        );
    }
}
