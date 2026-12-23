//! Mission tree events change the script through the window.

use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use ui::components::{CommandPanelEvent, MissionTreeEvent};

use crate::{
    run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle},
    shell::MainWindow,
};

const MISSION: &str = "Create Spacecraft Sat;\nCreate Propagator Prop;\nBeginMissionSequence;\nPropagate P1(Sat) {Sat.ElapsedSecs = 60};\nPropagate P2(Sat) {Sat.ElapsedSecs = 120};\n";

fn open<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, MISSION).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    open_window(cx, env.config(env.mission_a.clone(), Arc::clone(&launcher)))
}

fn wait(cx: &mut VisualTestContext, mut check: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if check(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "mission window timed out");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ready(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    wait(cx, |cx| {
        cx.update(|_, cx| {
            let window = shell.read(cx);
            window.mission_book.listing.commands.len() == 2
                && !window.resource_book.records.is_empty()
        })
    });
}

fn text(env: &LiveEnv) -> String {
    fs::read_to_string(&env.mission_a).expect("mission text")
}

fn send(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, event: MissionTreeEvent) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.on_mission_tree_event(event, window, cx))
    });
}

fn select(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, path: &[usize]) {
    cx.update(|_, cx| {
        let tree = shell.read(cx).mission_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select(path, cx));
    });
}

#[gpui_kit::test]
fn select_shows_the_command_in_the_panel(cx: &mut TestAppContext) {
    let env = LiveEnv::new("mission-select");
    let (shell, cx) = open(cx, &env);
    ready(cx, &shell);
    select(cx, &shell, &[1]);
    wait(cx, |cx| {
        cx.update(|_, cx| {
            shell
                .read(cx)
                .mission_book
                .panel
                .read(cx)
                .command()
                .command_type()
                == "Propagate"
        })
    });
}

#[gpui_kit::test]
fn append_and_insert_events_write_complete_commands(cx: &mut TestAppContext) {
    let env = LiveEnv::new("mission-insert");
    let (shell, cx) = open(cx, &env);
    ready(cx, &shell);
    send(
        cx,
        &shell,
        MissionTreeEvent::Append {
            type_name: "Propagate".into(),
        },
    );
    wait(cx, |_| text(&env).matches("Propagate").count() == 3);
    send(
        cx,
        &shell,
        MissionTreeEvent::InsertBefore {
            path: vec![1],
            type_name: "Propagate".into(),
        },
    );
    wait(cx, |_| text(&env).matches("Propagate").count() == 4);
    send(
        cx,
        &shell,
        MissionTreeEvent::InsertAfter {
            path: vec![0],
            type_name: "Propagate".into(),
        },
    );
    wait(cx, |_| text(&env).matches("Propagate").count() == 5);
}

#[gpui_kit::test]
fn rename_move_and_delete_events_write_the_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("mission-edits");
    let (shell, cx) = open(cx, &env);
    ready(cx, &shell);
    send(
        cx,
        &shell,
        MissionTreeEvent::Rename {
            path: vec![0],
            new_name: "Trip".into(),
        },
    );
    wait(cx, |_| text(&env).contains("Propagate Trip(Sat)"));
    send(
        cx,
        &shell,
        MissionTreeEvent::Move {
            path: vec![0],
            up: false,
        },
    );
    wait(cx, |_| {
        text(&env).find("P2(Sat)") < text(&env).find("Trip(Sat)")
    });
    send(cx, &shell, MissionTreeEvent::Delete { path: vec![1] });
    wait(cx, |_| !text(&env).contains("Trip(Sat)"));
}

#[gpui_kit::test]
fn field_edit_updates_the_script_and_unsaved_text_refuses_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("mission-field");
    let (shell, cx) = open(cx, &env);
    ready(cx, &shell);
    select(cx, &shell, &[0]);
    let changed = "Propagate P1(Sat) {Sat.ElapsedSecs = 90};";
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.on_command_panel_event(
                CommandPanelEvent::StatementChanged {
                    command_type: "Propagate".into(),
                    old_statement: "Propagate P1(Sat) {Sat.ElapsedSecs = 60};".into(),
                    new_statement: changed.into(),
                },
                window,
                cx,
            )
        })
    });
    wait(cx, |_| text(&env).contains(changed));
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text("unsaved text", window, cx));
    });
    let before = text(&env);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.on_command_panel_event(
                CommandPanelEvent::StatementChanged {
                    command_type: "Propagate".into(),
                    old_statement: changed.into(),
                    new_statement: "Propagate P1(Sat) {Sat.ElapsedSecs = 100};".into(),
                },
                window,
                cx,
            )
        })
    });
    wait(cx, |cx| {
        cx.update(|_, cx| !shell.read(cx).mission_book.errors.is_empty())
    });
    assert_eq!(text(&env), before);
}

#[gpui_kit::test]
fn action_error_appears_on_the_command(cx: &mut TestAppContext) {
    let env = LiveEnv::new("mission-error");
    let (shell, cx) = open(cx, &env);
    ready(cx, &shell);
    send(
        cx,
        &shell,
        MissionTreeEvent::Rename {
            path: vec![0],
            new_name: "x; Report 0".into(),
        },
    );
    wait(cx, |cx| {
        cx.update(|_, cx| !shell.read(cx).mission_book.errors.is_empty())
    });
    assert_eq!(text(&env), MISSION);
}
