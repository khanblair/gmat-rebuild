//! Headless window tests for the unapplied-values prompt. Picking another resource while the
//! panel holds typed values asks Apply, Discard or Cancel. Cancel keeps the shown resource and
//! its typed text. Discard and Apply select the picked resource.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_pane::PaneState;
use crate::shell::MainWindow;

const TWO_WITH_SMA: &str =
    "Create Spacecraft Sat;\nSat.SMA = 7000;\nCreate Spacecraft Other;\nBeginMissionSequence;\n";

/// Pumps frames until `check` is true, or fails after five seconds.
fn wait_until(cx: &mut VisualTestContext, mut check: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if check(cx) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the resource window"
        );
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_mission<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, TWO_WITH_SMA).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let config = env.config(env.mission_a.clone(), Arc::clone(&launcher));
    open_window(cx, config)
}

/// Waits until the tree lists both resources and the script pane is ready.
fn wait_for_tree(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    wait_until(cx, |cx| {
        let pane_ready = cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state().clone());
        pane_ready == PaneState::Ready && tree_count(cx, shell) == 2
    });
}

fn tree_count(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> usize {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.read(cx).resources().len()
    })
}

/// The resource the panel shows.
fn shown(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.read(cx).form().resource().to_owned()
    })
}

/// The resource the tree has selected.
fn tree_selected(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Option<String> {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.read(cx).selected().map(str::to_owned)
    })
}

/// The SMA field's value in the panel.
fn sma_value(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Option<String> {
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        let panel = panel.read(cx);
        let form = panel.form();
        let index = form.index_of("SMA")?;
        Some(form.field(index)?.value().to_owned())
    })
}

fn select_in_tree(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, name: &str) {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select(name, cx));
    });
}

/// Shows Sat and types a value into its SMA field without applying it.
fn type_sma_on_sat(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    select_in_tree(cx, shell, "Sat");
    wait_until(cx, |cx| shown(cx, shell) == "Sat");
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "7100", cx);
        });
    });
}

fn file_text(env: &LiveEnv) -> String {
    fs::read_to_string(&env.mission_a).expect("read mission")
}

#[gpui_kit::test]
fn cancel_keeps_the_shown_resource_and_its_typed_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("unsaved-cancel");
    let (shell, cx) = open_mission(cx, &env);
    wait_for_tree(cx, &shell);
    type_sma_on_sat(cx, &shell);

    select_in_tree(cx, &shell, "Other");
    wait_until(cx, |cx| cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    wait_until(cx, |cx| tree_selected(cx, &shell).as_deref() == Some("Sat"));

    assert_eq!(shown(cx, &shell), "Sat");
    assert_eq!(sma_value(cx, &shell).as_deref(), Some("7100"));
    assert_eq!(file_text(&env), TWO_WITH_SMA, "the file must not change");
}

#[gpui_kit::test]
fn discard_reverts_the_typed_text_and_selects_the_pick(cx: &mut TestAppContext) {
    let env = LiveEnv::new("unsaved-discard");
    let (shell, cx) = open_mission(cx, &env);
    wait_for_tree(cx, &shell);
    type_sma_on_sat(cx, &shell);

    select_in_tree(cx, &shell, "Other");
    wait_until(cx, |cx| cx.has_pending_prompt());
    cx.simulate_prompt_answer("Discard");
    wait_until(cx, |cx| shown(cx, &shell) == "Other");

    assert_eq!(tree_selected(cx, &shell).as_deref(), Some("Other"));
    assert_eq!(file_text(&env), TWO_WITH_SMA, "the file must not change");
}

#[gpui_kit::test]
fn apply_writes_the_typed_text_and_then_selects_the_pick(cx: &mut TestAppContext) {
    let env = LiveEnv::new("unsaved-apply");
    let (shell, cx) = open_mission(cx, &env);
    wait_for_tree(cx, &shell);
    type_sma_on_sat(cx, &shell);

    select_in_tree(cx, &shell, "Other");
    wait_until(cx, |cx| cx.has_pending_prompt());
    cx.simulate_prompt_answer("Apply");
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 7100"));
    wait_until(cx, |cx| shown(cx, &shell) == "Other");

    assert_eq!(tree_selected(cx, &shell).as_deref(), Some("Other"));
}

#[gpui_kit::test]
fn a_refusal_for_another_resource_stays_off_the_shown_fields(cx: &mut TestAppContext) {
    let env = LiveEnv::new("unsaved-other-refusal");
    let (shell, cx) = open_mission(cx, &env);
    wait_for_tree(cx, &shell);
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select("Sat", cx));
    });
    wait_until(cx, |cx| sma_value(cx, &shell).is_some());

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let op = crate::resource_ops::WriteOp::Set {
                name: "Other".to_owned(),
                field: "SMA".to_owned(),
                value: "1".to_owned(),
            };
            this.refuse_writes(&[op], "not now".to_owned(), cx);
        });
    });

    cx.update(|_, cx| {
        let book = &shell.read(cx).resource_book;
        assert_eq!(
            book.panel.read(cx).form().error_count(),
            0,
            "Sat is not at fault"
        );
        assert_eq!(
            book.item_errors.get("Other").map(String::as_str),
            Some("SMA: not now")
        );
    });
}
