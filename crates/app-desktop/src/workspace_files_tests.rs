//! Tests for the workspace folder rules, the Files list, and opening a listed file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::run_config::RunAppConfig;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_pane::PaneState;
use crate::shell::MainWindow;
use crate::workspace_actions::{WorkspaceBook, checked_folder};
use crate::workspace_files::{
    MAX_DEPTH, MAX_FILES, OpenTarget, check_workspace_folder, is_listed_name, list_workspace_files,
    non_runnable_reason, opens_in_script_tab, python_relative_path, relative_to_root,
    resolve_open_target,
};

const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gmat-workspace-files-{}-{name}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch folder");
    fs::canonicalize(&dir).expect("canonical scratch folder")
}

fn write(path: &Path) {
    fs::create_dir_all(path.parent().expect("parent")).expect("create folders");
    fs::write(path, "x\n").expect("write file");
}

#[test]
fn the_folder_rule_refuses_root_home_and_the_folders_above_home() {
    let home = scratch("rule").join("home");
    let home_path = Some(home.as_path());
    let above = home.parent().expect("parent");
    assert!(check_workspace_folder(Path::new("/"), home_path).is_err());
    assert!(check_workspace_folder(&home, home_path).is_err());
    assert!(check_workspace_folder(above, home_path).is_err());
    assert!(check_workspace_folder(&home.join("Documents"), None).is_err());
    assert!(check_workspace_folder(&home.join("Documents"), home_path).is_ok());
    let message = check_workspace_folder(&home, home_path).expect_err("refused");
    assert!(message.contains("home folder"), "says why: {message}");
}

#[test]
fn choosing_the_root_folder_as_workspace_is_refused() {
    assert!(checked_folder(Path::new("/")).is_err());
}

#[test]
fn listing_keeps_script_gmf_and_py_and_skips_hidden_and_links() {
    let root = scratch("list");
    write(&root.join("a.script"));
    write(&root.join("B.GMF"));
    write(&root.join("c.py"));
    write(&root.join("notes.txt"));
    write(&root.join(".hidden.script"));
    write(&root.join(".gmat-rebuild/run.script"));
    write(&root.join("sub/d.script"));
    write(&root.join("sub/deep/e/keep.script"));
    write(&root.join("sub/deep/e/f/too-deep.script"));
    let outside = scratch("list-outside");
    write(&outside.join("x.script"));
    std::os::unix::fs::symlink(outside.join("x.script"), root.join("link.script"))
        .expect("file link");
    std::os::unix::fs::symlink(&outside, root.join("linked-folder")).expect("folder link");

    let listing = list_workspace_files(&root, MAX_DEPTH).expect("list");
    assert_eq!(
        listing.files,
        vec![
            "B.GMF",
            "a.script",
            "c.py",
            "sub/d.script",
            "sub/deep/e/keep.script"
        ]
    );
    assert!(!listing.truncated);
    let top = list_workspace_files(&root, 0).expect("list top level");
    assert_eq!(top.files, vec!["B.GMF", "a.script", "c.py"]);
    assert!(list_workspace_files(&root.join("missing"), MAX_DEPTH).is_err());
}

#[test]
fn listing_stops_at_the_file_limit_and_says_so() {
    let root = scratch("limit");
    for ix in 0..=MAX_FILES {
        write(&root.join(format!("f{ix:04}.script")));
    }
    let listing = list_workspace_files(&root, 0).expect("list");
    assert_eq!(listing.files.len(), MAX_FILES);
    assert!(listing.truncated);
}

#[test]
fn a_path_is_kept_only_when_it_is_plain_and_inside_the_root() {
    let root = Path::new("/work/root");
    assert_eq!(
        relative_to_root(root, Path::new("/work/root/sub/x.script")).as_deref(),
        Some("sub/x.script")
    );
    assert_eq!(
        relative_to_root(root, Path::new("/work/other/x.script")),
        None
    );
    assert_eq!(relative_to_root(root, root), None);
    assert_eq!(
        relative_to_root(root, Path::new("/work/root/../x.script")),
        None
    );
}

#[test]
fn a_nested_file_keeps_the_opened_folder_as_its_workspace() {
    let root = scratch("nested");
    write(&root.join("sub/x.script"));
    let with_folder = resolve_open_target(&OpenTarget {
        path: root.join("sub/x.script"),
        root: Some(root.clone()),
    })
    .expect("resolve with folder");
    assert_eq!(with_folder.workspace, root);
    assert_eq!(with_folder.relative_path, "sub/x.script");
    assert_eq!(with_folder.display_name, "x.script");

    let without = resolve_open_target(&OpenTarget {
        path: root.join("sub/x.script"),
        root: None,
    })
    .expect("resolve without folder");
    assert_eq!(without.workspace, root.join("sub"));
    assert_eq!(without.relative_path, "x.script");
}

#[test]
fn a_link_in_the_folder_to_a_file_outside_it_is_refused() {
    let root = scratch("link-out");
    let outside = scratch("link-out-outside");
    write(&outside.join("x.script"));
    std::os::unix::fs::symlink(outside.join("x.script"), root.join("link.script"))
        .expect("file link");
    let refused = resolve_open_target(&OpenTarget {
        path: root.join("link.script"),
        root: Some(root.clone()),
    });
    assert!(
        refused.is_err(),
        "a link out of the opened folder is refused"
    );
}

#[test]
fn a_file_outside_the_opened_folder_opens_with_its_own_folder() {
    let root = scratch("outside-root");
    let outside = scratch("outside-file");
    write(&outside.join("x.script"));
    let mission = resolve_open_target(&OpenTarget {
        path: outside.join("x.script"),
        root: Some(root),
    })
    .expect("resolve file outside the folder");
    assert_eq!(mission.workspace, outside);
    assert_eq!(mission.relative_path, "x.script");
}

#[test]
fn an_older_folder_check_does_not_replace_a_newer_one() {
    let mut book = WorkspaceBook::default();
    let first = book.next_folder_check();
    let second = book.next_folder_check();
    assert!(
        !book.is_newest_folder_check(first),
        "older check is dropped"
    );
    assert!(book.is_newest_folder_check(second), "newest check is kept");
}

#[test]
fn only_script_and_gmf_open_in_the_script_tab_and_gmf_cannot_run() {
    assert!(opens_in_script_tab("a.script"));
    assert!(opens_in_script_tab("a.gmf"));
    assert!(!opens_in_script_tab("a.py"));
    assert!(is_listed_name("a.py"));
    assert!(!is_listed_name("a.txt"));
    assert!(non_runnable_reason(Some("Mission.gmf")).is_some());
    assert!(non_runnable_reason(Some("Mission.script")).is_none());
    assert!(non_runnable_reason(None).is_none());
}

/// Puts the window on the folder of mission B, so its files are listed.
fn list_folder_of_b(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, env: &LiveEnv) {
    let folder = fs::canonicalize(env.mission_b.parent().expect("beta folder")).expect("canon");
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.workspace.root = Some(folder);
            this.workspace_refresh(cx);
        });
    });
    settle(cx);
}

#[gpui_kit::test]
fn choosing_a_listed_file_asks_about_unsaved_text_first(cx: &mut TestAppContext) {
    let env = LiveEnv::new("ws-list-gate");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    list_folder_of_b(cx, &shell, &env);

    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    settle(cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_listed_file("Beta.script".to_owned(), window, cx)
        });
    });
    settle(cx);

    assert!(cx.has_pending_prompt(), "the window asks before it leaves");
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    let name = cx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned));
    assert_eq!(name.as_deref(), Some("Alpha.script"), "mission kept");
}

#[test]
fn a_python_file_is_relative_to_the_workspace_only_inside_it() {
    let root = scratch("py-rel");
    let inside = root.join("sub/helper.py");
    let outside = root.parent().expect("parent").join("outside-helper.py");
    write(&inside);
    assert_eq!(
        python_relative_path(&root, &inside).as_deref(),
        Some("sub/helper.py")
    );
    assert_eq!(python_relative_path(&root, &outside), None);
    assert_eq!(python_relative_path(&root, &root.join("a.script")), None);
}

#[gpui_kit::test]
fn choosing_a_python_file_shows_its_text_and_saving_writes_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("ws-list-py");
    let dir_a = env.mission_a.parent().expect("alpha folder").to_path_buf();
    fs::write(dir_a.join("helper.py"), "print('one')\n").expect("write python file");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_listed_file("helper.py".to_owned(), window, cx)
        });
    });
    settle(cx);

    let path = cx.update(|_, cx| shell.read(cx).script_pane.read(cx).source().map(|s| s.path));
    assert_eq!(
        path.as_deref(),
        Some("helper.py"),
        "the python file is shown"
    );
    let shown = cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    });
    assert_eq!(shown, "print('one')\n");
    assert!(!cx.has_pending_prompt());
    let name = cx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned));
    assert_eq!(
        name.as_deref(),
        Some("Alpha.script"),
        "the mission does not change"
    );

    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            editor.set_text("print('two')\n", window, cx)
        });
    });
    settle(cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.save_from_toolbar(window, cx));
    });
    settle(cx);

    let on_disk = fs::read_to_string(dir_a.join("helper.py")).expect("read python file");
    assert_eq!(on_disk, "print('two')\n", "saving writes the python file");
    let name = cx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned));
    assert_eq!(name.as_deref(), Some("Alpha.script"));
}

fn canonical_audit(mut config: RunAppConfig) -> RunAppConfig {
    let audit = config.audit_path.as_ref().expect("audit path");
    let parent = fs::canonicalize(audit.parent().expect("audit folder")).expect("canonical folder");
    config.audit_path = Ok(parent.join("audit.jsonl"));
    config
}

fn wait_until(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if ready(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "python file did not settle");
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui_kit::test]
fn unsaved_python_text_survives_a_quit_and_is_offered_again(cx: &mut TestAppContext) {
    let env = LiveEnv::new("ws-list-py-recovery");
    let dir_a = env.mission_a.parent().expect("alpha folder").to_path_buf();
    fs::write(dir_a.join("helper.py"), "print('one')\n").expect("write python file");
    let new_config = || {
        canonical_audit(env.config(
            env.mission_a.clone(),
            ScriptedLauncher::new(FakePlan::Complete),
        ))
    };

    let (shell, vcx) = open_window(cx, new_config());
    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_listed_file("helper.py".to_owned(), window, cx)
        });
    });
    settle(vcx);
    vcx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            editor.set_text("print('two')\n", window, cx)
        });
    });
    settle(vcx);
    let file = vcx
        .update(|_, cx| {
            shell
                .read(cx)
                .script_pane
                .read(cx)
                .source()
                .and_then(|source| source.recovery_file)
        })
        .expect("python file has a recovery file");

    let quit = cx.update(|cx| shell.update(cx, |shell, cx| shell.begin_app_quit(cx)));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !file.exists() {
        assert!(Instant::now() < deadline, "python recovery was not written");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(quit);
    assert_eq!(
        fs::read_to_string(dir_a.join("helper.py")).expect("python file"),
        "print('one')\n",
        "the quit does not write the python file"
    );

    open_again_and_restore(cx, new_config());
}

/// Opens the mission in a new window, opens the `.py` file, and answers "Restore" to the offer.
fn open_again_and_restore(cx: &mut TestAppContext, config: RunAppConfig) {
    let (next, vcx) = open_window(cx, config);
    wait_until(vcx, |cx| {
        cx.update(|_, cx| next.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    vcx.update(|window, cx| {
        next.update(cx, |this, cx| {
            this.open_listed_file("helper.py".to_owned(), window, cx)
        });
    });
    wait_until(vcx, |cx| cx.has_pending_prompt());
    vcx.simulate_prompt_answer("Restore");
    wait_until(vcx, |cx| {
        cx.update(|_, cx| next.read(cx).script_pane.read(cx).state() == &PaneState::Ready)
    });
    let text = vcx.update(|_, cx| {
        let pane = next.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    });
    assert_eq!(
        text, "print('two')\n",
        "the recovered python text is offered"
    );
}
