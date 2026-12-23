//! The macOS menu bar. Every toolbar action is a menu item, and each item calls the same handler
//! as its key or toolbar control.

use std::path::Path;

use gpui_kit::{
    Menu, MenuItem, OsAction,
    component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo},
};

use ui::components::{
    CommandAppend, CommandDelete, CommandInsertAfter, CommandInsertBefore, CommandMoveDown,
    CommandMoveUp, CommandRename, CommandSummary, ResourceAdd, ResourceClone, ResourceDelete,
    ResourceRename, ScriptComment, ScriptComplete, ScriptFind, ScriptGoToLine, ScriptIndent,
    ScriptNextProblem, ScriptOutdent, ScriptSaveAndSync,
};

use crate::actions::{
    CloseOverlay, CloseTab, FocusAgentPanel, FocusLeftPanel, FocusMessagesPanel, MinimizeWindow,
    NewMission, NextTab, OpenHelp, OpenMission, OpenProviderSettings, OpenRecent, OpenSettings,
    PauseRun, PrevTab, Quit, RunMission, SaveScript, ShowScriptChanges, StopRun, ToggleAgentPanel,
    ToggleLeftPanel, ToggleMessagesPanel, ZoomWindow,
};

/// The menu bar for the given recent mission paths, newest first.
pub fn menus(recent: &[String]) -> Vec<Menu> {
    vec![
        Menu::new("GMAT").items([
            MenuItem::action("Settings...", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Quit GMAT", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Mission", NewMission),
            MenuItem::action("Open...", OpenMission),
            MenuItem::submenu(Menu::new("Open Recent").items(recent_items(recent))),
            MenuItem::separator(),
            MenuItem::action("Save", SaveScript),
            MenuItem::action("Close Tab", CloseTab),
        ]),
        Menu::new("Edit").items(edit_items()),
        Menu::new("View").items([
            MenuItem::action("Show or Hide Left Panel", ToggleLeftPanel),
            MenuItem::action("Show or Hide Agent Panel", ToggleAgentPanel),
            MenuItem::action("Show or Hide Messages", ToggleMessagesPanel),
            MenuItem::separator(),
            MenuItem::action("Focus Left Panel", FocusLeftPanel),
            MenuItem::action("Focus Agent Panel", FocusAgentPanel),
            MenuItem::action("Focus Messages", FocusMessagesPanel),
            MenuItem::separator(),
            MenuItem::action("Next Tab", NextTab),
            MenuItem::action("Previous Tab", PrevTab),
            MenuItem::action("Close Overlay", CloseOverlay),
        ]),
        Menu::new("Mission").items([
            MenuItem::action("Run", RunMission),
            MenuItem::action("Pause or Resume", PauseRun),
            MenuItem::action("Stop", StopRun),
        ]),
        Menu::new("Agent").items([
            MenuItem::action("Show or Hide Agent Panel", ToggleAgentPanel),
            MenuItem::action("Provider Settings...", OpenProviderSettings),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", MinimizeWindow),
            MenuItem::action("Zoom", ZoomWindow),
        ]),
        Menu::new("Help").items([MenuItem::action("GMAT Help", OpenHelp)]),
    ]
}

/// One menu item per recent mission. The item carries the full path.
fn recent_items(recent: &[String]) -> Vec<MenuItem> {
    recent
        .iter()
        .map(|path| MenuItem::action(recent_label(path), OpenRecent { path: path.clone() }))
        .collect()
}

/// File name and folder name, so two missions with one name can be told apart.
fn recent_label(path: &str) -> String {
    let path = Path::new(path);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("mission");
    match path
        .parent()
        .and_then(Path::file_name)
        .and_then(|folder| folder.to_str())
    {
        Some(folder) => format!("{name} ({folder})"),
        None => name.to_owned(),
    }
}

/// The Edit menu: text editing first, then the tree actions after a separator.
fn edit_items() -> Vec<MenuItem> {
    vec![
        MenuItem::os_action("Undo", Undo, OsAction::Undo),
        MenuItem::os_action("Redo", Redo, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action("Cut", Cut, OsAction::Cut),
        MenuItem::os_action("Copy", Copy, OsAction::Copy),
        MenuItem::os_action("Paste", Paste, OsAction::Paste),
        MenuItem::separator(),
        MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        MenuItem::separator(),
        MenuItem::action("Add Resource", ResourceAdd),
        MenuItem::action("Clone Resource", ResourceClone),
        MenuItem::action("Rename Resource", ResourceRename),
        MenuItem::action("Delete Resource", ResourceDelete),
        MenuItem::separator(),
        MenuItem::action("Append Command", CommandAppend),
        MenuItem::action("Insert Command Before", CommandInsertBefore),
        MenuItem::action("Insert Command After", CommandInsertAfter),
        MenuItem::action("Rename Command", CommandRename),
        MenuItem::action("Delete Command", CommandDelete),
        MenuItem::action("Move Command Up", CommandMoveUp),
        MenuItem::action("Move Command Down", CommandMoveDown),
        MenuItem::action("Show Command Summary", CommandSummary),
        MenuItem::separator(),
        MenuItem::action("Find...", ScriptFind),
        MenuItem::action("Go to Line...", ScriptGoToLine),
        MenuItem::action("Comment or Uncomment", ScriptComment),
        MenuItem::action("Indent", ScriptIndent),
        MenuItem::action("Outdent", ScriptOutdent),
        MenuItem::action("Complete", ScriptComplete),
        MenuItem::action("Next Problem", ScriptNextProblem),
        MenuItem::action("Save and Sync", ScriptSaveAndSync),
        MenuItem::action("Show Changes", ShowScriptChanges),
    ]
}
