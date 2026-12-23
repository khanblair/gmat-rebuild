//! New mission: the system save panel picks the file, the starter script is written there, and
//! the mission opens through the same path as Open, so unsaved script text is asked about the
//! same way.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use app_core::actions::check_workspace_root;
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

/// The home folder from `HOME`, canonical when it exists.
pub(crate) fn current_home() -> Option<PathBuf> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)?;
    Some(fs::canonicalize(&home).unwrap_or(home))
}

/// Refuses a folder the workspace rule does not allow: `/`, the home folder, any folder above
/// it, or every folder when there is no home folder. `folder` must be canonical.
pub(crate) fn folder_refusal(folder: &Path, home: Option<&Path>) -> Result<(), String> {
    check_workspace_root(folder, home).map_err(|_| {
        format!(
            "Cannot save in {}: choose a folder inside your home folder, such as Documents. The home folder and the folders above it are not allowed.",
            folder.display()
        )
    })
}

/// Checks the folder a chosen file would be written in. Run it before anything is written.
pub(crate) fn check_save_folder(dest: &Path) -> Result<(), String> {
    let parent = dest
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let folder = fs::canonicalize(parent)
        .map_err(|err| format!("Could not save ({}): {err}.", dest.display()))?;
    folder_refusal(&folder, current_home().as_deref())
}

/// Where a save panel starts, for an explicit home folder. The open mission's folder comes
/// first when the rule allows it, then `Documents` inside the home folder, then the home folder.
pub(crate) fn save_start_folder_for(open_folder: Option<&Path>, home: Option<&Path>) -> PathBuf {
    if let Some(folder) = open_folder.filter(|folder| folder_refusal(folder, home).is_ok()) {
        return folder.to_path_buf();
    }
    match home {
        Some(home) => {
            let documents = home.join("Documents");
            if documents.is_dir() {
                documents
            } else {
                home.to_path_buf()
            }
        }
        None => PathBuf::from("/"),
    }
}

/// Where a save panel starts, for the current home folder.
pub(crate) fn save_start_folder(open_folder: Option<PathBuf>) -> PathBuf {
    save_start_folder_for(open_folder.as_deref(), current_home().as_deref())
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
        let open_folder = self
            .runner
            .as_ref()
            .and_then(|runner| runner.mission_file_path())
            .and_then(|file| file.parent().map(Path::to_path_buf));
        let folder = save_start_folder(open_folder);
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
                .spawn(async move {
                    check_save_folder(&job)
                        .and_then(|()| write_starter_script(&job))
                        .map(|()| job)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match written {
                Ok(path) => this.request_open_mission(path, window, cx),
                Err(message) => this.show_runner_error(message, cx),
            });
        })
        .detach();
    }
}
