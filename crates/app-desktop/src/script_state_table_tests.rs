//! Table test for the script sync states. Each row starts from one state with unsaved text and
//! runs one action that can replace or drop the editor text. The unsaved text must survive in the
//! editor or on disk, and an action that asks the user must open its prompt.

use std::fs;
use std::time::{Duration, Instant};

use gpui_kit::{TestAppContext, VisualTestContext};

use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_pane::PaneState;
use crate::shell::MainWindow;

const ORIGINAL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";
const NEWER: &str = "Create Spacecraft Newer;\nBeginMissionSequence;\n";

/// The sync state a row starts from. Both hold unsaved editor text.
#[derive(Debug, Clone, Copy)]
enum Start {
    /// The editor text differs from the file, and the file is unchanged.
    Dirty,
    /// The editor text differs from the file, and the file changed on disk too.
    Unsynchronized,
}

/// An action that can replace or drop the script text.
#[derive(Debug, Clone, Copy)]
enum Action {
    /// Opening another mission from the mission list.
    OpenOtherMission,
    /// Closing the main window.
    CloseWindow,
    /// Quitting the app.
    Quit,
    /// The Run control, which saves first.
    RunFromWindow,
    /// A reload of the open mission into the pane.
    PaneOpen,
}

fn wait_until(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if ready(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "script did not settle");
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn editor_text(cx: &mut VisualTestContext, shell: &gpui_kit::Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

fn apply(
    action: Action,
    env: &LiveEnv,
    shell: &gpui_kit::Entity<MainWindow>,
    vcx: &mut VisualTestContext,
) {
    vcx.update(|window, cx| match action {
        Action::OpenOtherMission => shell.update(cx, |shell, cx| {
            shell.request_open_mission(env.mission_b.clone(), window, cx)
        }),
        Action::CloseWindow => {
            shell.update(cx, |shell, cx| {
                shell.handle_window_should_close(window, cx);
            });
        }
        Action::Quit => {
            let _quit = shell.update(cx, |shell, cx| shell.begin_app_quit(cx));
        }
        Action::RunFromWindow => {
            shell.update(cx, |shell, cx| shell.run_from_window(window, cx));
        }
        Action::PaneOpen => {
            let pane = shell.read(cx).script_pane.clone();
            let source = pane.read(cx).source().expect("source");
            pane.update(cx, |pane, cx| pane.open(source, window, cx));
        }
    });
}

/// Runs one row. `prompt` says whether the action must open the unsaved-text prompt.
fn check_row(cx: &mut TestAppContext, start: Start, action: Action, prompt: bool) {
    let label = format!("sync-{start:?}-{action:?}").to_lowercase();
    let env = LiveEnv::new(&label);
    fs::write(&env.mission_a, ORIGINAL).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    wait_until(vcx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    if let Start::Unsynchronized = start {
        settle(vcx);
        fs::write(&env.mission_a, NEWER).expect("external write");
        wait_until(vcx, |cx| {
            cx.update(|_, cx| {
                shell.read(cx).script_pane.read(cx).state() == &PaneState::Unsynchronized
            })
        });
    }

    apply(action, &env, &shell, vcx);
    settle(vcx);

    let text = editor_text(vcx, &shell);
    let disk = fs::read_to_string(&env.mission_a).expect("mission on disk");
    assert!(
        text == EDITED || disk == EDITED,
        "{label}: unsaved text lost; editor {text:?}, disk {disk:?}"
    );
    let prompted = vcx.update(|_, cx| shell.read(cx).script_prompt_open);
    assert_eq!(prompted, prompt, "{label}: prompt open");
}

/// One table row: a test named `$name` that starts from `Start::$start`, runs `Action::$action`
/// and expects the prompt to be open when `$prompt` is true.
macro_rules! sync_row {
    ($name:ident, $start:ident, $action:ident, $prompt:expr) => {
        #[gpui_kit::test]
        fn $name(cx: &mut TestAppContext) {
            check_row(cx, Start::$start, Action::$action, $prompt);
        }
    };
}

sync_row!(dirty_open_mission_asks, Dirty, OpenOtherMission, true);
sync_row!(dirty_close_window_asks, Dirty, CloseWindow, true);
sync_row!(dirty_quit_keeps_text, Dirty, Quit, false);
sync_row!(dirty_run_saves_first, Dirty, RunFromWindow, false);
sync_row!(dirty_pane_open_refused, Dirty, PaneOpen, false);
sync_row!(unsync_open_asks, Unsynchronized, OpenOtherMission, true);
sync_row!(unsync_close_window_asks, Unsynchronized, CloseWindow, true);
sync_row!(unsync_quit_keeps_text, Unsynchronized, Quit, false);
sync_row!(unsync_run_keeps_text, Unsynchronized, RunFromWindow, false);
sync_row!(unsync_pane_open_refused, Unsynchronized, PaneOpen, false);
