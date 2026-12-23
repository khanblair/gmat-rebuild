//! New mission: the system save panel picks the file, the starter script is written there, and
//! the mission opens through the same path as Open, so unsaved script text is asked about the
//! same way.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};

use crate::script_gate::AfterConfirm;
use crate::shell::MainWindow;

/// The starter script stock GMAT loads and runs: one spacecraft, one force model, one
/// propagator, one report and one `Propagate`.
pub const STARTER_SCRIPT: &str = include_str!("../tests/fixtures/new_mission.script");
/// Name the save panel suggests.
pub const SUGGESTED_NAME: &str = "New Mission.script";

/// Adds `.script` when the chosen name is not a `.script` or `.gmf` file, so the mission opens.
pub fn mission_path_for_choice(path: PathBuf) -> PathBuf {
    let allowed = path.extension().is_some_and(|ext| {
        let ext = ext.to_string_lossy();
        ext.eq_ignore_ascii_case("script") || ext.eq_ignore_ascii_case("gmf")
    });
    if allowed {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".script");
    PathBuf::from(name)
}

/// Writes the starter script to `path`, replacing a file the save panel let the user overwrite.
/// A link or a folder at `path` is refused.
pub fn write_starter_script(path: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(format!(
            "Cannot write the new mission: {} is not a plain file.",
            path.display()
        ));
    }
    fs::write(path, STARTER_SCRIPT).map_err(|err| {
        format!(
            "Could not write the new mission ({}): {err}.",
            path.display()
        )
    })
}

/// The folder the save panel starts in: the open mission's folder, else the home folder.
fn start_folder(open_mission: Option<PathBuf>) -> PathBuf {
    open_mission
        .and_then(|file| file.parent().map(Path::to_path_buf))
        .or_else(|| env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"))
}

impl MainWindow {
    /// New mission from the toolbar. Unsaved script text is asked about first; the save panel
    /// opens only once that prompt is answered (`AfterConfirm::NewMission`).
    pub fn new_mission_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        if self.runner.is_none() {
            self.set_notice("New mission is not available yet.", cx);
            return;
        }
        if self.confirm_script_change(AfterConfirm::NewMission, window, cx) {
            self.show_new_mission_panel(window, cx);
        }
    }

    /// Shows the system save panel for a new mission. The file is written only after the
    /// panel returns a path.
    pub(crate) fn show_new_mission_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        let open_mission = self
            .runner
            .as_ref()
            .and_then(|runner| runner.mission_file_path());
        let folder = start_folder(open_mission);
        let receiver = cx.prompt_for_new_path(&folder, Some(SUGGESTED_NAME));
        cx.spawn_in(window, async move |this, cx| {
            let reply = receiver.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.handle_new_mission_reply(reply, window, cx)
            });
        })
        .detach();
    }

    fn handle_new_mission_reply(
        &mut self,
        reply: Result<gpui_kit::Result<Option<PathBuf>>, impl std::fmt::Display>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_actions_blocked() {
            return;
        }
        match reply {
            Ok(Ok(Some(path))) => {
                self.create_new_mission(mission_path_for_choice(path), window, cx);
            }
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(err)) => {
                self.show_runner_error(format!("Could not open save dialog: {err}."), cx);
            }
        }
    }

    /// Writes the starter script off the interface thread, then opens it through the open path.
    /// The unsaved-text check has already run before the save panel opened.
    fn create_new_mission(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let job = path.clone();
            let written = bg
                .spawn(async move { write_starter_script(&job).map(|()| job) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match written {
                Ok(path) => this.request_open_mission(path, window, cx),
                Err(message) => this.show_runner_error(message, cx),
            });
        })
        .detach();
    }
}
