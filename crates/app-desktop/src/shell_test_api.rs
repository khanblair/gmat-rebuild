//! Test-only state setters for `MainWindow`, kept separate to stay under the file limit.

use gpui_kit::{AppContext as _, Context, Window};
use ui::components::{
    AgentConversationState, AgentPanelState, MessageListState, OutputTreeState,
    ProviderSettingsState, ReportViewer, ReportViewerState, RunStatus,
};

use crate::{panels::work_area::WorkTab, shell::MainWindow};

impl MainWindow {
    pub fn set_run_status(&mut self, status: RunStatus, cx: &mut Context<Self>) {
        self.run_status = status;
        cx.notify();
    }

    pub fn set_agent_state(&mut self, state: AgentPanelState, cx: &mut Context<Self>) {
        self.agent_panel.update(cx, |panel, cx| {
            panel.set_entries_state(state, cx);
        });
        self.sync_agent_entries(cx);
        cx.notify();
    }

    pub fn set_agent_conversation_state(
        &mut self,
        state: AgentConversationState,
        cx: &mut Context<Self>,
    ) {
        self.agent_panel.update(cx, |panel, cx| {
            panel.set_conversation_state(state, cx);
        });
        self.sync_agent_entries(cx);
        cx.notify();
    }

    fn sync_agent_entries(&mut self, cx: &gpui_kit::App) {
        self.agent_entries = self
            .agent_panel
            .read(cx)
            .entry_views()
            .iter()
            .map(|entry| match entry {
                ui::components::AgentEntryView::ToolCall(e) => {
                    ui::components::AgentEntryView::ToolCall(e.clone())
                }
                ui::components::AgentEntryView::Approval(e) => {
                    ui::components::AgentEntryView::Approval(e.clone())
                }
            })
            .collect();
    }

    pub fn set_output_state(&mut self, state: OutputTreeState, cx: &mut Context<Self>) {
        self.output_tree.update(cx, |tree, cx| {
            tree.set_state(state, cx);
        });
    }

    pub fn set_messages_state(&mut self, state: MessageListState, cx: &mut Context<Self>) {
        self.message_list.update(cx, |list, cx| {
            list.set_state(state, cx);
        });
    }

    pub fn set_provider_settings_state(
        &mut self,
        state: ProviderSettingsState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.provider_settings.update(cx, |settings, cx| {
            settings.set_state(state, window, cx);
        });
        cx.notify();
    }

    pub fn open_report(
        &mut self,
        state: ReportViewerState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(viewer) = &self.report_viewer {
            viewer.update(cx, |viewer, cx| {
                viewer.set_state(state, window, cx);
            });
        } else {
            let viewer = cx.new(|cx| ReportViewer::new(state, window, cx));
            self.report_viewer = Some(viewer);
        }
        self.active_tab = WorkTab::Report;
        cx.notify();
    }
}
