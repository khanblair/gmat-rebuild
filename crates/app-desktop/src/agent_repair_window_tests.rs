//! The P1-09 window test: the agent repairs a seeded error in a mission script. A scripted
//! provider reads the script, edits the error and starts the run. The fix shows its diff on
//! the approval card, the user allows it, and the file is repaired. The run then starts
//! through the fake launcher after the pre-run check passes. Nothing touches the network.

use std::fs;
use std::sync::Arc;

use app_core::actions::MINIMAL_MISSION_SCRIPT;
use app_core::run_check::CleanChecker;
use gpui_kit::TestAppContext;
use providers::Provider;
use serde_json::json;
use ui::components::{AgentTurnState, ApprovalDecision, DiffContent, TurnEnd};

use crate::agent_window_support::{Script, approval_card, call, decide, edit_script, reply, send};
use crate::agent_wiring::AgentProviderOverride;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, pump_until};

/// The error seeded into the mission script, and its fix.
const SEEDED: &str = "Create Spacecrat Sat;";
const FIXED: &str = "Create Spacecraft Sat;";

fn repair_provider() -> Arc<dyn Provider> {
    Script::provider(vec![
        reply(
            "",
            vec![call("c1", "script_read", json!({ "path": "Alpha.script" }))],
        ),
        reply(
            "",
            vec![call(
                "c2",
                "script_edit",
                json!({ "path": "Alpha.script", "old_text": SEEDED, "new_text": FIXED }),
            )],
        ),
        reply(
            "",
            vec![call("c3", "run_start", json!({ "path": "Alpha.script" }))],
        ),
        reply("The script is repaired and the run started.", Vec::new()),
    ])
}

#[gpui_kit::test]
fn agent_repairs_a_seeded_script_error_after_the_user_allows_the_fix(cx: &mut TestAppContext) {
    let env = LiveEnv::new("agent-repair");
    let broken = MINIMAL_MISSION_SCRIPT.replace(FIXED, SEEDED);
    assert_ne!(broken, MINIMAL_MISSION_SCRIPT, "the error is seeded");
    fs::write(&env.mission_a, &broken).expect("seed the error");

    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(AgentProviderOverride(repair_provider())));
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let mut config = env.config(env.mission_a.clone(), launcher.clone());
    config.run_checker = Some(Arc::new(CleanChecker));
    let (shell, cx) = open_window(cx, config);

    send(&shell, cx, "repair the script and run it");
    pump_until(cx, &shell, |this| approval_card(this).is_some());
    let fix = cx
        .update(|_, cx| approval_card(shell.read(cx)))
        .expect("approval card for the fix");
    match &fix.diff {
        DiffContent::Text { before, after } => {
            assert!(before.contains(SEEDED), "diff shows the seeded error");
            assert!(after.contains(FIXED), "diff shows the fix");
        }
        other => panic!("expected a text diff, got {other:?}"),
    }
    assert!(
        edit_script(&env).contains(SEEDED),
        "the file is unchanged until the user allows the fix"
    );

    let fix_id = fix.id.clone();
    decide(&shell, cx, &fix_id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.agent.pending_id().is_some_and(|id| id != fix_id)
    });
    let run_id = cx.update(|_, cx| {
        shell
            .read(cx)
            .agent
            .pending_id()
            .expect("approval for the run")
            .to_owned()
    });
    decide(&shell, cx, &run_id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });

    let script = edit_script(&env);
    assert!(script.contains(FIXED), "the script is repaired");
    assert!(!script.contains(SEEDED), "the seeded error is gone");
    assert_eq!(launcher.launches(), 1, "the repaired script ran once");
}
