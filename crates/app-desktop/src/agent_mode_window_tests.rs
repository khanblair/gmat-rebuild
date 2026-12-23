//! Mode changes must reach the core in the user's order.

use app_core::permissions::PermissionMode as CoreMode;
use gpui_kit::TestAppContext;
use ui::components::{AgentPanelEvent, PermissionMode};

use crate::agent_window_support::{Script, open_mission_window};
use crate::run_test_support::{FakePlan, ScriptedLauncher, pump_until};

#[gpui_kit::test]
fn two_quick_mode_changes_keep_the_last_choice(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-mode-order",
        Some(Script::provider(Vec::new())),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(
                &AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::ReadOnly,
                },
                cx,
            );
            this.on_agent_panel_event(
                &AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Auto,
                },
                cx,
            );
        })
    });
    pump_until(cx, &shell, |this| {
        this.open_mission_session()
            .and_then(|session| session.mode().ok())
            == Some(CoreMode::Auto)
    });
    cx.update(|_, cx| assert_eq!(shell.read(cx).agent.mode, PermissionMode::Auto));
}
