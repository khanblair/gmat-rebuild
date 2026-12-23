//! Routes the app's actions, from keys and menu items, to the main window. Kept apart from
//! `shell.rs`, which is at the file limit.

use std::path::PathBuf;

use app_core::help_page_for;
use gpui_kit::{App, Context, Div, InteractiveElement as _, Stateful, Window};

use crate::actions::{
    CloseOverlay, CloseTab, FocusAgentPanel, FocusLeftPanel, FocusMessagesPanel, FocusWorkArea,
    MinimizeWindow, NewMission, NextTab, OpenHelp, OpenMission, OpenProviderSettings, OpenRecent,
    OpenSettings, PauseRun, PrevTab, Quit, RunMission, SaveScript, StopRun, ToggleAgentPanel,
    ToggleLeftPanel, ToggleMessagesPanel, ZoomWindow,
};
use crate::documents::DocKind;
use crate::panels::settings_overlay::SettingsSection;
use crate::panels::work_area::WorkTab;
use crate::shell::MainWindow;
use crate::shell_editor_actions;

/// Attaches the window's action handlers to its root element.
pub(crate) fn bind(root: Stateful<Div>, cx: &mut Context<MainWindow>) -> Stateful<Div> {
    let root = root
        .on_action(cx.listener(|this, _: &Quit, w, cx| this.request_quit(w, cx)))
        .on_action(cx.listener(|this, _: &OpenMission, w, cx| this.open_mission_dialog(w, cx)))
        .on_action(cx.listener(|this, _: &NewMission, w, cx| this.new_mission_action(w, cx)))
        .on_action(cx.listener(|this, _: &SaveScript, w, cx| this.save_from_toolbar(w, cx)))
        .on_action(cx.listener(|this, _: &OpenSettings, w, cx| this.settings_action(w, cx)))
        .on_action(
            cx.listener(|this, _: &OpenProviderSettings, w, cx| {
                this.provider_settings_action(w, cx)
            }),
        )
        .on_action(cx.listener(|this, action: &OpenRecent, w, cx| {
            this.request_open_mission(PathBuf::from(&action.path), w, cx)
        }))
        .on_action(cx.listener(|this, _: &RunMission, w, cx| this.run_from_window(w, cx)))
        .on_action(cx.listener(|this, _: &PauseRun, _, cx| this.pause_action(cx)))
        .on_action(cx.listener(|this, _: &StopRun, _, cx| this.stop_run(cx)))
        .on_action(cx.listener(|this, _: &OpenHelp, w, cx| this.open_context_help(w, cx)))
        .on_action(cx.listener(|this, _: &ToggleLeftPanel, w, cx| this.toggle_left_panel(w, cx)))
        .on_action(cx.listener(|this, _: &ToggleAgentPanel, w, cx| this.toggle_agent_panel(w, cx)))
        .on_action(
            cx.listener(|this, _: &ToggleMessagesPanel, w, cx| this.toggle_messages_panel(w, cx)),
        )
        .on_action(cx.listener(|this, _: &FocusLeftPanel, w, cx| this.focus_left(w, cx)))
        .on_action(cx.listener(|this, _: &FocusWorkArea, w, cx| this.focus_work(w, cx)))
        .on_action(cx.listener(|this, _: &FocusAgentPanel, w, cx| this.focus_agent(w, cx)))
        .on_action(cx.listener(|this, _: &FocusMessagesPanel, w, cx| this.focus_messages(w, cx)))
        .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_doc(true, cx)))
        .on_action(cx.listener(|this, _: &PrevTab, _, cx| this.step_doc(false, cx)))
        .on_action(cx.listener(|this, _: &CloseTab, w, cx| this.close_tab_action(w, cx)))
        .on_action(cx.listener(|this, _: &CloseOverlay, w, cx| this.close_overlay(w, cx)))
        .on_action(cx.listener(|_, _: &MinimizeWindow, w, _| w.minimize_window()))
        .on_action(cx.listener(|_, _: &ZoomWindow, w, _| w.zoom_window()));
    shell_editor_actions::bind(root, cx)
}

impl MainWindow {
    /// True while another dialog or overlay is open. New mission and Settings do nothing then.
    pub(crate) fn dialog_open(&self) -> bool {
        self.provider_settings_open || self.help.open || self.script_prompt_open
    }

    /// New mission from the menu or the key. Refused while another dialog is open.
    pub(crate) fn new_mission_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_open() {
            return;
        }
        self.new_mission_dialog(window, cx);
    }

    /// Close Tab from the menu or the key: closes the focused tab, as its close button does.
    /// Refused while another dialog is open.
    pub(crate) fn close_tab_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_open() {
            return;
        }
        let focused = self.documents.focused();
        if let Some((kind, key)) = focused.map(|tab| (tab.kind, tab.key.clone())) {
            self.close_doc(kind, &key, window, cx);
        }
    }

    /// Settings from the menu or the key: opens the Appearance page. Refused while another dialog
    /// is open.
    pub(crate) fn settings_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_open() {
            return;
        }
        self.open_settings_dialog(SettingsSection::Appearance, window, cx);
    }

    /// "Provider Settings..." in the Agent menu: opens the Providers page. Refused while another
    /// dialog is open.
    pub(crate) fn provider_settings_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_open() {
            return;
        }
        self.open_provider_settings(window, cx);
    }

    /// Pause from the menu. The item resumes a run that is already paused, as the toolbar's
    /// control does.
    pub(crate) fn pause_action(&mut self, cx: &mut Context<Self>) {
        let resume = self.run_status.phase.is_paused();
        self.pause_or_resume_run(!resume, cx);
    }

    /// Help from F1 or the Help menu. It opens the page of the focused part, or the index, as
    /// a help button does. The keyboard goes to the help search: the overlay covers the part
    /// that had it, so typing must not reach that part.
    pub(crate) fn open_context_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.focused_help_page(window, cx) {
            Some(page) => self.open_help_page(&page, window, cx),
            None => self.open_help_index(window, cx),
        }
    }

    /// The help page of the part that has focus, or `None` for the index.
    pub(crate) fn focused_help_page(&self, window: &Window, cx: &App) -> Option<String> {
        // The command panel is inside the Mission section, so it is checked before the section.
        if self
            .mission_book
            .panel
            .read(cx)
            .focus_handle()
            .contains_focused(window, cx)
        {
            let panel = self.mission_book.panel.read(cx);
            return Some(help_page_for(panel.command_type()).to_owned());
        }
        // The sidebar's one search box sits above the sections. Its help is the Resources page, as
        // the Resources search's was.
        if self.part_focus.outline.search_focused(window, cx) {
            return Some("ResourceTree".to_owned());
        }
        // Each section's root covers its tree, search field and filters.
        if self.mission_book.section_focus.contains_focused(window, cx) {
            return Some("MissionTree".to_owned());
        }
        if self
            .resource_book
            .section_focus
            .contains_focused(window, cx)
        {
            return Some("ResourceTree".to_owned());
        }
        if self.part_focus.output.contains_focused(window, cx) {
            return Some("Output".to_owned());
        }
        // The Plot pane of the wide split, whichever tab is the main one.
        if self.part_focus.plot.contains_focused(window, cx) {
            return Some("XYPlot".to_owned());
        }
        // The work area and the parts inside it. Without a mission open, help is the index.
        let work = self.work_focus();
        if !work.contains_focused(window, cx) || self.mission_name().is_none() {
            return None;
        }
        // The summary tab has its own GMAT page. It shows where the script view does.
        if self
            .documents
            .focused()
            .is_some_and(|tab| tab.kind == DocKind::Command)
        {
            return Some("CommandSummary".to_owned());
        }
        match self.active_tab() {
            WorkTab::Script => Some("ScriptEditor".to_owned()),
            WorkTab::Plot => Some("XYPlot".to_owned()),
            WorkTab::Report => Some("Output".to_owned()),
            WorkTab::Resource => self.resource_form_page(cx),
        }
    }

    /// The help page of the resource selected in the tree, by its type name.
    fn resource_form_page(&self, cx: &App) -> Option<String> {
        let name = self.resource_book.tree.read(cx).selected()?.to_owned();
        let record = self.resource_book.record(&name)?;
        Some(help_page_for(&record.type_name).to_owned())
    }

    /// Rebuilds the menu bar when the recent missions shown have changed.
    pub(crate) fn sync_app_menus(&mut self, cx: &mut Context<Self>) {
        let shown: Vec<String> = self
            .recent_missions_shown()
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        if shown == self.menu_recent {
            return;
        }
        cx.set_menus(crate::app_menu::menus(&shown));
        self.menu_recent = shown;
    }
}
