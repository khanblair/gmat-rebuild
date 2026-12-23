//! Window answers to a proposed plan.

use app_core::permissions::PermissionMode as CoreMode;
use gpui_kit::{TestAppContext, VisualTestContext};
use ui::components::{AgentPanelEvent, ConversationItem, PermissionMode, PlanRequest, PlanStatus};

use crate::agent_window_support::{Script, open_mission_window};
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, pump_until};

fn plan_window<'a>(
    cx: &'a mut TestAppContext,
    label: &str,
) -> (
    LiveEnv,
    gpui_kit::Entity<crate::shell::MainWindow>,
    &'a mut VisualTestContext,
) {
    let (env, shell, cx) = open_mission_window(
        cx,
        label,
        Some(Script::provider(Vec::new())),
        ScriptedLauncher::new(FakePlan::Complete),
    );
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(
                &AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Plan,
                },
                cx,
            );
        })
    });
    pump_until(cx, &shell, |this| {
        this.open_mission_session()
            .and_then(|session| session.mode().ok())
            == Some(CoreMode::Plan)
    });
    let session = cx.update(|_, cx| shell.read(cx).open_mission_session().expect("session"));
    session
        .agent_handle()
        .propose_plan("Check the orbit")
        .expect("propose");
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.agent.items.push(ConversationItem::Plan(PlanRequest {
                id: "p".into(),
                text: "Check the orbit".into(),
                status: PlanStatus::Waiting,
            }));
            this.agent_render(cx);
        })
    });
    (env, shell, cx)
}

#[gpui_kit::test]
fn approving_a_plan_moves_the_window_and_core_to_ask(cx: &mut TestAppContext) {
    let (_env, shell, cx) = plan_window(cx, "plan-approve-window");
    cx.update(|_, cx| shell.update(cx, |this, cx| this.agent_plan_answer("p", true, cx)));
    pump_until(cx, &shell, |this| {
        this.open_mission_session()
            .and_then(|session| session.mode().ok())
            == Some(CoreMode::Ask)
    });
    cx.update(|_, cx| assert_eq!(shell.read(cx).agent.mode, PermissionMode::Ask));
}

#[gpui_kit::test]
fn keeping_a_plan_stays_in_plan_mode(cx: &mut TestAppContext) {
    let (_env, shell, cx) = plan_window(cx, "plan-keep-window");
    cx.update(|_, cx| shell.update(cx, |this, cx| this.agent_plan_answer("p", false, cx)));
    pump_until(cx, &shell, |this| {
        this.open_mission_session()
            .and_then(|session| session.pending_plan().ok())
            .flatten()
            .is_none()
    });
    cx.update(|_, cx| assert_eq!(shell.read(cx).agent.mode, PermissionMode::Plan));
}
