//! Keyboard actions and key bindings for the main desktop window.

use gpui_kit::{Action, App, KeyBinding, actions};

actions!(
    gmat_shell,
    [
        Quit,
        ToggleLeftPanel,
        ToggleAgentPanel,
        ToggleMessagesPanel,
        FocusLeftPanel,
        FocusWorkArea,
        FocusAgentPanel,
        FocusMessagesPanel,
        NextTab,
        PrevTab,
        CloseTab,
        CloseOverlay,
        OpenMission,
        RunMission,
        StopRun,
        OpenHelp,
        NewMission,
        SaveScript,
        ShowScriptChanges,
        OpenSettings,
        OpenProviderSettings,
        PauseRun,
        MinimizeWindow,
        ZoomWindow,
    ]
);

/// Opens one recent mission. The Open Recent menu makes one per file, so the path travels in
/// the action.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(no_json)]
pub struct OpenRecent {
    pub path: String,
}

/// Registers the default keyboard shortcuts for the desktop shell.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewMission, None),
        KeyBinding::new("cmd-s", SaveScript, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-o", OpenMission, None),
        KeyBinding::new("cmd-r", RunMission, None),
        KeyBinding::new("cmd-.", StopRun, None),
        KeyBinding::new("f1", OpenHelp, None),
        KeyBinding::new("cmd-b", ToggleLeftPanel, None),
        KeyBinding::new("cmd-shift-a", ToggleAgentPanel, None),
        KeyBinding::new("cmd-j", ToggleMessagesPanel, None),
        KeyBinding::new("cmd-1", FocusLeftPanel, None),
        KeyBinding::new("cmd-2", FocusWorkArea, None),
        KeyBinding::new("cmd-3", FocusAgentPanel, None),
        KeyBinding::new("cmd-4", FocusMessagesPanel, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("escape", CloseOverlay, Some("MainWindow")),
    ]);
    ui::components::bind_script_editor_keys(cx);
}
