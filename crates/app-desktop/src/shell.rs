//! Main desktop window shell assembling all panels and handling window tiers.

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Task, Window,
    component::{ActiveTheme as _, h_resizable, resizable_panel, v_flex, v_resizable},
    div, px,
};
use ui::{
    components::{
        AgentPanel, AgentPanelEvent, MessageList, MessageListState, OutputTree, OutputTreeState,
        ProviderSettings, ReportViewer, RunStatus, RunToolbarFocus,
    },
    tokens::{
        AGENT_PANEL_DEFAULT_WIDTH, AGENT_PANEL_MAX_WIDTH, AGENT_PANEL_MIN_WIDTH,
        LEFT_PANEL_DEFAULT_WIDTH, LEFT_PANEL_MAX_WIDTH, LEFT_PANEL_MIN_WIDTH,
        MESSAGES_PANEL_DEFAULT_HEIGHT, MESSAGES_PANEL_MAX_HEIGHT, MESSAGES_PANEL_MIN_HEIGHT,
        WindowTier,
    },
};

use crate::resource_book::ResourceBook;
use crate::script_gate::AfterConfirm;
use crate::script_pane::ScriptPane;
use crate::{
    actions::{
        CloseOverlay, FocusAgentPanel, FocusLeftPanel, FocusMessagesPanel, FocusWorkArea, NextTab,
        OpenMission, PrevTab, Quit, RunMission, StopRun, ToggleAgentPanel, ToggleLeftPanel,
        ToggleMessagesPanel,
    },
    agent_chat::AgentChat,
    agent_wiring::LiveTurn,
    mcp_wiring::McpState,
    output_wiring::OutputState,
    panels::{
        agent_panel::{render_agent_overlay, render_agent_panel},
        left_panel::render_left_panel,
        messages_panel::render_messages_panel,
        settings_overlay::render_settings_overlay,
        status_bar::render_status_bar,
        toolbar::render_toolbar,
        work_area::{WorkTab, render_work_area},
    },
    plots::PlotWorkspace,
    provider_settings_wiring::ProviderSettingsWiring,
    run_controller::RunController,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompactSide {
    None,
    Left,
    Agent,
}

/// Root view of the desktop application.
pub struct MainWindow {
    left_visible: bool,
    agent_visible: bool,
    messages_visible: bool,
    compact_side: CompactSide,
    pub(crate) active_tab: WorkTab,
    notice: Option<&'static str>,
    last_tier: WindowTier,
    left_focus: FocusHandle,
    work_focus: FocusHandle,
    agent_focus: FocusHandle,
    messages_focus: FocusHandle,
    pub(crate) output_tree: Entity<OutputTree>,
    pub(crate) output: OutputState,
    pub(crate) message_list: Entity<MessageList>,
    pub(crate) report_viewer: Option<Entity<ReportViewer>>,
    pub(crate) script_pane: Entity<ScriptPane>,
    pub(crate) resource_book: ResourceBook,
    pub(crate) plot_workspace: Entity<PlotWorkspace>,
    /// What to do after a save the unsaved-text prompt asked for succeeds.
    pub(crate) script_after_save: Option<AfterConfirm>,
    pub(crate) script_prompt_open: bool,
    /// The window this shell is shown in, kept from the last render. Controls with no window
    /// argument use it to reach the window.
    pub(crate) window_handle: Option<gpui_kit::AnyWindowHandle>,
    pub(crate) run_status: RunStatus,
    pub(crate) open_focus: FocusHandle,
    run_toolbar_focus: RunToolbarFocus,
    pub(crate) runner: Option<RunController>,
    pub(crate) agent_panel: Entity<AgentPanel>,
    pub(crate) provider_settings: Entity<ProviderSettings>,
    pub(crate) provider_wiring: Entity<ProviderSettingsWiring>,
    pub(crate) provider_settings_open: bool,
    pub(crate) agent: AgentChat,
    pub(crate) agent_live: Option<LiveTurn>,
    pub(crate) agent_generation: u64,
    pub(crate) agent_start_task: Option<Task<()>>,
    pub(crate) agent_card_task: Option<Task<()>>,
    pub(crate) mcp: McpState,
    #[cfg(test)]
    pub(crate) agent_entries: Vec<crate::panels::agent_panel::AgentEntryView>,
    _agent_panel_sub: Subscription,
    _provider_settings_sub: Subscription,
    _appearance_sub: Subscription,
    _script_sub: Subscription,
}

impl EventEmitter<AgentPanelEvent> for MainWindow {}

impl MainWindow {
    /// Creates the main window state and subscribes to system appearance changes.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        ui::sync_system_theme(Some(window), cx);
        let appearance_sub = window.observe_window_appearance(|window, cx| {
            ui::sync_system_theme(Some(window), cx);
        });
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        let output_tree = cx.new(|cx| OutputTree::new(OutputTreeState::Empty, cx));
        let output = OutputState::new(&output_tree, window, cx);
        let message_list = cx.new(|cx| MessageList::new(MessageListState::Empty, cx));
        let agent_panel = Self::build_agent_panel(tier, window, cx);
        let provider_settings = cx.new(|cx| ProviderSettings::new(window, cx));
        let provider_wiring = ProviderSettingsWiring::install(&provider_settings, window, cx);
        let agent_panel_sub = Self::subscribe_agent_panel(&agent_panel, cx);
        let provider_settings_sub = Self::subscribe_provider_close(&provider_settings, window, cx);
        let work_focus = Self::initial_work_focus(window, cx);
        let (script_pane, script_sub) = Self::build_script_pane(window, cx);
        Self {
            left_visible: true,
            agent_visible: true,
            messages_visible: true,
            compact_side: CompactSide::None,
            active_tab: WorkTab::Script,
            notice: None,
            last_tier: tier,
            left_focus: cx.focus_handle(),
            work_focus,
            agent_focus: agent_panel.read(cx).panel_focus().clone(),
            messages_focus: cx.focus_handle(),
            output_tree,
            output,
            message_list,
            report_viewer: None,
            script_pane,
            resource_book: ResourceBook::new(window, cx),
            plot_workspace: cx.new(PlotWorkspace::new),
            script_after_save: None,
            script_prompt_open: false,
            window_handle: None,
            run_status: RunStatus::idle(),
            open_focus: cx.focus_handle(),
            run_toolbar_focus: RunToolbarFocus::new(cx),
            runner: None,
            agent_panel,
            provider_settings,
            provider_wiring,
            provider_settings_open: false,
            agent: AgentChat::new(),
            agent_live: None,
            agent_generation: 0,
            agent_start_task: None,
            agent_card_task: None,
            mcp: McpState::default(),
            #[cfg(test)]
            agent_entries: Vec::new(),
            _agent_panel_sub: agent_panel_sub,
            _provider_settings_sub: provider_settings_sub,
            _appearance_sub: appearance_sub,
            _script_sub: script_sub,
        }
    }

    fn initial_work_focus(window: &mut Window, cx: &mut Context<Self>) -> FocusHandle {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        focus
    }

    pub fn left_panel_open(&self) -> bool {
        if self.last_tier == WindowTier::Compact {
            self.compact_side == CompactSide::Left
        } else {
            self.left_visible
        }
    }

    pub fn agent_panel_open(&self) -> bool {
        if self.last_tier == WindowTier::Compact {
            self.compact_side == CompactSide::Agent
        } else {
            self.agent_visible
        }
    }

    pub fn messages_visible(&self) -> bool {
        self.messages_visible
    }

    pub fn active_tab(&self) -> WorkTab {
        self.active_tab
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    pub fn left_focus(&self) -> &FocusHandle {
        &self.left_focus
    }

    pub fn work_focus(&self) -> &FocusHandle {
        &self.work_focus
    }

    pub fn messages_focus(&self) -> &FocusHandle {
        &self.messages_focus
    }

    pub fn output_tree(&self) -> &Entity<OutputTree> {
        &self.output_tree
    }

    pub fn message_list(&self) -> &Entity<MessageList> {
        &self.message_list
    }

    pub fn report_viewer(&self) -> Option<&Entity<ReportViewer>> {
        self.report_viewer.as_ref()
    }

    pub(crate) fn plot_workspace(&self) -> &Entity<PlotWorkspace> {
        &self.plot_workspace
    }

    pub fn run_status(&self) -> &RunStatus {
        &self.run_status
    }

    pub fn run_toolbar_focus(&self) -> &RunToolbarFocus {
        &self.run_toolbar_focus
    }

    pub fn agent_panel(&self) -> &Entity<AgentPanel> {
        &self.agent_panel
    }

    pub fn provider_settings(&self) -> &Entity<ProviderSettings> {
        &self.provider_settings
    }

    pub fn provider_settings_open(&self) -> bool {
        self.provider_settings_open
    }

    #[cfg(test)]
    pub fn agent_entries(&self) -> &[crate::panels::agent_panel::AgentEntryView] {
        &self.agent_entries
    }

    pub(crate) fn dismiss_or_toggle_agent_with(
        window: &mut Window,
    ) -> impl FnOnce(&mut Self, &mut Context<Self>) + '_ {
        move |this, cx| {
            if this.last_tier == WindowTier::Compact {
                this.close_overlay(window, cx);
            } else {
                this.toggle_agent_panel(window, cx);
            }
        }
    }

    pub fn set_notice(&mut self, message: &'static str, cx: &mut Context<Self>) {
        self.notice = Some(message);
        cx.notify();
    }

    pub fn set_active_tab(&mut self, tab: WorkTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    pub fn toggle_left_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = if self.compact_side == CompactSide::Left {
                self.work_focus.focus(window, cx);
                CompactSide::None
            } else {
                self.left_focus.focus(window, cx);
                CompactSide::Left
            };
        } else {
            self.left_visible = !self.left_visible;
            if self.left_visible {
                self.left_focus.focus(window, cx);
            } else {
                self.work_focus.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_agent_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = if self.compact_side == CompactSide::Agent {
                self.work_focus.focus(window, cx);
                CompactSide::None
            } else {
                self.agent_focus.focus(window, cx);
                CompactSide::Agent
            };
        } else {
            self.agent_visible = !self.agent_visible;
            if self.agent_visible {
                self.agent_focus.focus(window, cx);
            } else {
                self.work_focus.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_messages_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.messages_visible = !self.messages_visible;
        if self.messages_visible {
            self.messages_focus.focus(window, cx);
        } else {
            self.work_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.provider_settings_open {
            self.close_provider_settings(window, cx);
        } else if self.compact_side != CompactSide::None {
            self.compact_side = CompactSide::None;
            self.work_focus.focus(window, cx);
            cx.notify();
        }
    }

    fn focus_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = CompactSide::Left;
        } else {
            self.left_visible = true;
        }
        self.left_focus.focus(window, cx);
        cx.notify();
    }

    fn focus_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.work_focus.focus(window, cx);
        cx.notify();
    }

    fn focus_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = CompactSide::Agent;
        } else {
            self.agent_visible = true;
        }
        self.agent_focus.focus(window, cx);
        cx.notify();
    }

    fn focus_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.messages_visible = true;
        self.messages_focus.focus(window, cx);
        cx.notify();
    }

    fn render_center(
        &mut self,
        wide: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let work = render_work_area(self, wide, window, cx);
        let messages = render_messages_panel(self, window, cx);

        v_resizable("center-vertical-split")
            .child(resizable_panel().child(work))
            .child(
                resizable_panel()
                    .size(px(MESSAGES_PANEL_DEFAULT_HEIGHT))
                    .size_range(px(MESSAGES_PANEL_MIN_HEIGHT)..px(MESSAGES_PANEL_MAX_HEIGHT))
                    .fixed()
                    .visible(self.messages_visible)
                    .child(messages),
            )
    }

    fn render_body(
        &mut self,
        tier: WindowTier,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = tier == WindowTier::Compact;
        let wide = tier == WindowTier::Wide;
        let show_left = if compact {
            self.compact_side == CompactSide::Left
        } else {
            self.left_visible
        };
        let show_agent_docked = !compact && self.agent_visible;
        let show_agent_overlay = compact && self.compact_side == CompactSide::Agent;
        if self.agent_panel.read(cx).is_overlay() != compact {
            self.agent_panel.update(cx, |panel, cx| {
                panel.set_overlay(compact, cx);
            });
        }

        let row = h_resizable("main-horizontal-split")
            .child(
                resizable_panel()
                    .size(px(LEFT_PANEL_DEFAULT_WIDTH))
                    .size_range(px(LEFT_PANEL_MIN_WIDTH)..px(LEFT_PANEL_MAX_WIDTH))
                    .fixed()
                    .visible(show_left)
                    .child(render_left_panel(self, compact, window, cx)),
            )
            .child(resizable_panel().child(self.render_center(wide, window, cx)))
            .child(
                resizable_panel()
                    .size(px(AGENT_PANEL_DEFAULT_WIDTH))
                    .size_range(px(AGENT_PANEL_MIN_WIDTH)..px(AGENT_PANEL_MAX_WIDTH))
                    .fixed()
                    .visible(show_agent_docked)
                    .child(render_agent_panel(self, window, cx)),
            );

        let overlay = show_agent_overlay.then(|| render_agent_overlay(self, window, cx));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(row)
            .children(overlay)
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        self.last_tier = tier;
        self.window_handle = Some(window.window_handle());
        let bg = cx.theme().background;
        let fg = cx.theme().foreground;

        let show_settings = self.provider_settings_open;

        v_flex()
            .id("main-window")
            .relative()
            .key_context("MainWindow")
            .size_full()
            .bg(bg)
            .text_color(fg)
            .on_action(cx.listener(|this, _: &Quit, w, cx| this.request_quit(w, cx)))
            .on_action(cx.listener(|this, _: &OpenMission, w, cx| this.open_mission_dialog(w, cx)))
            .on_action(
                cx.listener(|this, _: &RunMission, window, cx| this.run_from_window(window, cx)),
            )
            .on_action(cx.listener(|this, _: &StopRun, _, cx| this.stop_run(cx)))
            .on_action(
                cx.listener(|this, _: &ToggleLeftPanel, w, cx| this.toggle_left_panel(w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleAgentPanel, w, cx| this.toggle_agent_panel(w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleMessagesPanel, w, cx| {
                    this.toggle_messages_panel(w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &FocusLeftPanel, w, cx| this.focus_left(w, cx)))
            .on_action(cx.listener(|this, _: &FocusWorkArea, w, cx| this.focus_work(w, cx)))
            .on_action(cx.listener(|this, _: &FocusAgentPanel, w, cx| this.focus_agent(w, cx)))
            .on_action(
                cx.listener(|this, _: &FocusMessagesPanel, w, cx| this.focus_messages(w, cx)),
            )
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                this.set_active_tab(this.active_tab.next(), cx)
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                this.set_active_tab(this.active_tab.prev(), cx)
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, w, cx| this.close_overlay(w, cx)))
            .child(render_toolbar(self, window, cx))
            .child(self.render_body(tier, window, cx))
            .child(render_status_bar(self, tier, window, cx))
            .children(show_settings.then(|| render_settings_overlay(self, window, cx)))
    }
}
