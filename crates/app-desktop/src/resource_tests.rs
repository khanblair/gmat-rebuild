//! Headless window tests for the Resources tree and the property panel. Each tree action
//! changes the mission file through the resource actions, a form edit does too, a form edit is
//! refused while the script has unsaved text, and an action error shows on its resource.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use app_core::engine_catalog::CatalogError;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use ui::components::{FieldChange, ResourceGroup, ResourcePanelEvent, ResourceTreeEvent};

use crate::resource_catalog::CatalogState;
use crate::resource_events::CatalogLoad;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_pane::PaneState;
use crate::shell::MainWindow;

mod apply_checks;
mod apply_hold;

const MISSION: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";
const TWO: &str = "Create Spacecraft Sat;\nCreate Spacecraft Other;\nBeginMissionSequence;\n";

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
    text: &str,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, text).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let config = env.config(env.mission_a.clone(), Arc::clone(&launcher));
    open_window(cx, config)
}

/// Waits until the tree lists `count` resources and the script pane is ready.
fn wait_for_tree(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, count: usize) {
    wait_until(cx, |cx| {
        let pane_ready = cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state().clone());
        pane_ready == PaneState::Ready && tree_names(cx, shell).len() == count
    });
}

fn tree_names(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Vec<String> {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.read(cx)
            .resources()
            .iter()
            .map(|item| item.name.clone())
            .collect()
    })
}

fn tree_error(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    name: &str,
) -> Option<String> {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.read(cx)
            .resources()
            .iter()
            .find(|item| item.name == name)
            .and_then(|item| item.error.clone())
    })
}

/// The panel's field value, or its error, for the named field.
fn panel_field(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    field: &str,
) -> Option<(String, Option<String>)> {
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        let panel = panel.read(cx);
        let form = panel.form();
        let index = form.index_of(field)?;
        let found = form.field(index)?;
        Some((found.value().to_owned(), found.error().map(str::to_owned)))
    })
}

fn panel_resource(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.read(cx).form().resource().to_owned()
    })
}

fn select_in_tree(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, name: &str) {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select(name, cx));
    });
}

fn send_tree(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, event: ResourceTreeEvent) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.on_tree_event(event, window, cx));
    });
}

fn editor_text(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

fn set_editor_text(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, text: &str) {
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    });
}

fn file_text(env: &LiveEnv) -> String {
    fs::read_to_string(&env.mission_a).expect("read mission")
}

#[gpui_kit::test]
fn selecting_a_resource_shows_its_fields_in_the_panel(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-select");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);

    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    let (value, error) = panel_field(cx, &shell, "SMA").expect("the SMA field");
    assert_eq!(value, "7000");
    assert_eq!(error, None);
}

#[gpui_kit::test]
fn reselecting_a_loaded_resource_keeps_its_fields_on_screen(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-reselect");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    // The select event starts a refresh. The page must not switch to its loading state.
    select_in_tree(cx, &shell, "Sat");
    let loading = cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.read(cx).form().is_loading()
    });
    assert!(!loading, "refreshing the shown resource keeps its fields");
    let (value, _) = panel_field(cx, &shell, "SMA").expect("the SMA field");
    assert_eq!(value, "7000");
}

#[gpui_kit::test]
fn adding_a_spacecraft_writes_it_to_the_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-add");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);

    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| {
            tree.choose_add(ResourceGroup::Spacecraft, "Spacecraft", cx);
        });
    });
    wait_until(cx, |_| {
        file_text(&env).contains("Create Spacecraft Spacecraft1")
    });
    wait_for_tree(cx, &shell, 2);
}

#[gpui_kit::test]
fn cloning_a_resource_writes_a_copy_to_the_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-clone");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);

    select_in_tree(cx, &shell, "Sat");
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.clone_selected(cx));
    });
    wait_until(cx, |_| file_text(&env).contains("Create Spacecraft Sat1"));
    wait_for_tree(cx, &shell, 2);
}

#[gpui_kit::test]
fn renaming_a_resource_changes_its_name_in_the_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-rename");
    let (shell, cx) = open_mission(cx, &env, TWO);
    wait_for_tree(cx, &shell, 2);

    select_in_tree(cx, &shell, "Other");
    cx.update(|window, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.start_rename(window, cx));
    });
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.commit_rename("Renamed", cx));
    });
    wait_until(cx, |_| {
        file_text(&env).contains("Create Spacecraft Renamed")
    });
    wait_for_tree(cx, &shell, 2);
}

#[gpui_kit::test]
fn deleting_a_resource_removes_it_from_the_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-delete");
    let (shell, cx) = open_mission(cx, &env, TWO);
    wait_for_tree(cx, &shell, 2);

    select_in_tree(cx, &shell, "Other");
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| {
            tree.request_delete(cx);
            tree.confirm_delete(cx);
        });
    });
    wait_until(cx, |_| !file_text(&env).contains("Other"));
    wait_for_tree(cx, &shell, 1);
}

#[gpui_kit::test]
fn a_field_edit_writes_the_value_through_the_action(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-field");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "7100", cx);
            panel.apply(cx);
        });
    });
    wait_until(cx, |_| file_text(&env).contains("Sat.SMA = 7100"));
    wait_until(cx, |cx| editor_text(cx, &shell) == file_text(&env));
}

#[gpui_kit::test]
fn the_footer_says_form_modified_until_the_value_is_applied(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-footer");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "7100", cx);
        });
    });
    cx.run_until_parked();
    cx.update(|window, _| {
        assert_eq!(window.find("sb-sync").label(), Some("Form modified"));
    });
}

#[gpui_kit::test]
fn a_field_edit_is_refused_while_the_editor_has_unsaved_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-refuse");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    let typed = format!("{MISSION}// typed, not saved\n");
    set_editor_text(cx, &shell, &typed);
    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "7100", cx);
            panel.apply(cx);
        });
    });
    wait_until(cx, |cx| {
        panel_field(cx, &shell, "SMA")
            .and_then(|(_, error)| error)
            .is_some()
    });
    let (_, error) = panel_field(cx, &shell, "SMA").expect("the SMA field");
    assert!(error.unwrap_or_default().contains("unsaved text"));
    assert_eq!(file_text(&env), MISSION, "the file must not change");
    assert_eq!(editor_text(cx, &shell), typed, "the typed text must stay");
}

#[gpui_kit::test]
fn an_action_error_shows_on_its_resource(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-error");
    let (shell, cx) = open_mission(cx, &env, TWO);
    wait_for_tree(cx, &shell, 2);

    // The tree checks names itself, so send the event directly to reach the action's refusal.
    send_tree(
        cx,
        &shell,
        ResourceTreeEvent::Rename {
            name: "Sat".to_string(),
            new_name: "Other".to_string(),
        },
    );
    wait_until(cx, |cx| tree_error(cx, &shell, "Sat").is_some());
    let message = tree_error(cx, &shell, "Sat").unwrap_or_default();
    assert!(
        message.contains("already a resource named Other"),
        "{message}"
    );
    assert_eq!(file_text(&env), TWO, "the file must not change");
}

#[gpui_kit::test]
fn a_field_write_from_the_old_mission_is_refused(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-old-form");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    // The mission changes and Apply is pressed before the new mission's detail read lands.
    let error = cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.resource_mission_changed(cx);
            let change = FieldChange {
                name: "SMA".to_string(),
                value: "7100".to_string(),
            };
            let event = ResourcePanelEvent::Apply {
                resource: "Sat".to_string(),
                changes: vec![change],
            };
            this.on_panel_event(event, window, cx);
            let panel = this.resource_book.panel.read(cx);
            let form = panel.form();
            form.index_of("SMA")
                .and_then(|index| form.field(index))
                .and_then(|field| field.error().map(str::to_owned))
        })
    });
    let message = error.unwrap_or_default();
    assert!(message.contains("another mission"), "{message}");
    settle(cx);
    assert_eq!(file_text(&env), MISSION, "the file must not change");
}

#[gpui_kit::test]
fn a_catalog_answer_from_the_old_mission_is_dropped(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-old-catalog");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);

    // The answer belongs to the mission before the change, so it must not be stored.
    let (still_not_loaded, no_task) = cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let epoch = this.resource_book.mission_epoch;
            this.resource_mission_changed(cx);
            let answer = Err(CatalogError::NotConfigured);
            this.apply_catalog(CatalogLoad { epoch, answer }, window, cx);
            (
                matches!(this.resource_book.catalog, CatalogState::NotLoaded),
                this.resource_book.catalog_task.is_none(),
            )
        })
    });
    assert!(still_not_loaded, "a stale answer must not set the catalog");
    assert!(no_task, "the old catalog task must be dropped");
}

#[gpui_kit::test]
fn a_late_catalog_answer_keeps_unapplied_edits(cx: &mut TestAppContext) {
    let env = LiveEnv::new("resource-late-catalog");
    let (shell, cx) = open_mission(cx, &env, MISSION);
    wait_for_tree(cx, &shell, 1);
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    cx.update(|_, cx| {
        let panel = shell.read(cx).resource_book.panel.clone();
        panel.update(cx, |panel, cx| {
            let index = panel.form().index_of("SMA").expect("SMA field");
            panel.set_field_text(index, "7100", cx);
        });
    });
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let epoch = this.resource_book.mission_epoch;
            let answer = Err(CatalogError::NotConfigured);
            this.apply_catalog(CatalogLoad { epoch, answer }, window, cx);
        });
    });
    // Let any detail read that the answer might start finish before the value is checked.
    for _ in 0..20 {
        settle(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    let value = panel_field(cx, &shell, "SMA").map(|(value, _)| value);
    assert_eq!(value.as_deref(), Some("7100"), "the typed value must stay");
}
