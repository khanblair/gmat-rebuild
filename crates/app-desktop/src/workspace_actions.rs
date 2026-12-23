//! Window actions for the workspace folder: Open folder, the Files list, and opening a listed
//! file. Opening a folder does not change the open mission. Opening a listed file goes through
//! the same unsaved-text gate as Open.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, PathPromptOptions, Task, Window};

use crate::new_mission::current_home;
use crate::shell::MainWindow;
use crate::workspace_files::{
    FileListing, LINK_NOTICE, MAX_DEPTH, PYTHON_NO_MISSION_NOTICE, PYTHON_OUTSIDE_NOTICE,
    TAB_OUTSIDE_NOTICE, check_workspace_folder, is_python_name, list_workspace_files,
    opens_in_script_tab, python_relative_path, script_relative_path,
};

/// The workspace folder the user opened, and the Files list read from it.
#[derive(Default)]
pub(crate) struct WorkspaceBook {
    /// The folder the user opened. `None` until one is opened: the list then shows the open
    /// mission's own folder, top level only.
    pub(crate) root: Option<PathBuf>,
    /// The files last listed. `None` when there is no folder or the listing failed.
    pub(crate) listing: Option<FileListing>,
    /// Why the folder was refused, or why the listing failed.
    pub(crate) error: Option<String>,
    /// Counts listing requests. A reply from an older request is dropped.
    generation: u64,
    /// Counts folder checks. Only the newest pick may set the folder.
    folder_generation: u64,
    list_task: Option<Task<()>>,
}

pub(crate) struct TabCheckContext {
    pub(crate) workspace: PathBuf,
    pub(crate) mission: Option<PathBuf>,
    pub(crate) epoch: Option<u64>,
}

impl WorkspaceBook {
    /// Starts a folder check and returns its generation.
    pub(crate) fn next_folder_check(&mut self) -> u64 {
        self.folder_generation = self.folder_generation.wrapping_add(1);
        self.folder_generation
    }

    /// True when `generation` is the newest folder check. An older check's reply is dropped.
    pub(crate) fn is_newest_folder_check(&self, generation: u64) -> bool {
        self.folder_generation == generation
    }
}

/// True when `path` is a link. Uses the link's own metadata. A path that cannot be read is not
/// a link here: opening it reports the error.
pub(crate) fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The `/`-separated path of a file that opens in a Script tab, inside the workspace folder. A
/// link is refused, and so is a file outside the folder or one that cannot be found. Runs off
/// the interface thread.
fn tab_target(workspace: &Path, path: &Path) -> Result<(PathBuf, String), &'static str> {
    if is_link(path) {
        return Err(LINK_NOTICE);
    }
    let is_python = is_python_name(&path.to_string_lossy());
    let outside = if is_python {
        PYTHON_OUTSIDE_NOTICE
    } else {
        TAB_OUTSIDE_NOTICE
    };
    let file = std::fs::canonicalize(path).map_err(|_| outside)?;
    let root = std::fs::canonicalize(workspace).map_err(|_| outside)?;
    let rel = if is_python {
        python_relative_path(&root, &file)
    } else {
        script_relative_path(&root, &file)
    };
    rel.map(|rel| (file, rel)).ok_or(outside)
}

/// Checks a chosen folder off the interface thread: it must exist, and the workspace rule must
/// allow it. Returns the canonical folder.
pub(crate) fn checked_folder(folder: &Path) -> Result<PathBuf, String> {
    let canonical = std::fs::canonicalize(folder)
        .map_err(|err| format!("Could not open {}: {err}.", folder.display()))?;
    check_workspace_folder(&canonical, current_home().as_deref())?;
    Ok(canonical)
}

impl MainWindow {
    /// The folder the Files list shows: the opened folder, else the open mission's folder.
    pub(crate) fn files_folder(&self) -> Option<PathBuf> {
        self.workspace.root.clone().or_else(|| {
            self.runner
                .as_ref()?
                .mission_file_path()?
                .parent()
                .map(Path::to_path_buf)
        })
    }

    /// Open folder from the toolbar. The chosen folder becomes the Files list's folder.
    pub(crate) fn open_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_actions_blocked() {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let reply = receiver.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.handle_folder_reply(reply, window, cx)
            });
        })
        .detach();
    }

    fn handle_folder_reply(
        &mut self,
        reply: Result<gpui_kit::Result<Option<Vec<PathBuf>>>, impl std::fmt::Display>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_actions_blocked() {
            return;
        }
        match reply {
            Ok(Ok(Some(mut paths))) => {
                if let Some(folder) = paths.pop() {
                    self.check_chosen_folder(folder, window, cx);
                }
            }
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(err)) => {
                self.show_runner_error(format!("Could not open folder dialog: {err}."), cx);
            }
        }
    }

    fn check_chosen_folder(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.workspace.next_folder_check();
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let checked = bg.spawn(async move { checked_folder(&folder) }).await;
            let _ = this.update_in(cx, |this, _, cx| {
                this.finish_open_folder(generation, checked, cx)
            });
        })
        .detach();
    }

    fn finish_open_folder(
        &mut self,
        generation: u64,
        checked: Result<PathBuf, String>,
        cx: &mut Context<Self>,
    ) {
        if !self.workspace.is_newest_folder_check(generation) {
            return;
        }
        match checked {
            Ok(folder) => {
                self.workspace.root = Some(folder);
                self.workspace.error = None;
                self.workspace_refresh(cx);
            }
            Err(message) => {
                self.workspace.error = Some(message);
                cx.notify();
            }
        }
    }

    /// Lists the files again off the interface thread. A reply from an older request is dropped.
    pub(crate) fn workspace_refresh(&mut self, cx: &mut Context<Self>) {
        self.workspace.generation = self.workspace.generation.wrapping_add(1);
        let generation = self.workspace.generation;
        let Some(folder) = self.files_folder() else {
            self.workspace.listing = None;
            self.workspace.list_task = None;
            cx.notify();
            return;
        };
        // Without an opened folder only the mission's own folder is listed, so a listed file
        // always opens in that same folder.
        let depth = if self.workspace.root.is_some() {
            MAX_DEPTH
        } else {
            0
        };
        let bg = cx.background_executor().clone();
        self.workspace.list_task = Some(cx.spawn(async move |this, cx| {
            let listed = bg
                .spawn(async move { list_workspace_files(&folder, depth) })
                .await;
            let _ = this.update(cx, |this, cx| this.finish_listing(generation, listed, cx));
        }));
    }

    fn finish_listing(
        &mut self,
        generation: u64,
        listed: Result<FileListing, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.workspace.generation {
            return;
        }
        self.workspace.list_task = None;
        match listed {
            Ok(listing) => {
                self.workspace.listing = Some(listing);
                self.workspace.error = None;
            }
            Err(message) => {
                self.workspace.listing = None;
                self.workspace.error = Some(message);
            }
        }
        cx.notify();
    }

    /// A file chosen in the Files list. `.script` and `.gmf` files open through the same gate
    /// as Open. A `.py` file shows in the Script tab beside the open mission.
    pub(crate) fn open_listed_file(
        &mut self,
        rel: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_actions_blocked() {
            return;
        }
        let Some(folder) = self.files_folder() else {
            return;
        };
        if is_python_name(&rel) {
            self.open_listed_tab(folder.join(rel), window, cx);
            return;
        }
        if !opens_in_script_tab(&rel) {
            return;
        }
        let path = folder.join(rel);
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let (link, path) = bg.spawn(async move { (is_link(&path), path) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.open_checked_file(link, path, window, cx)
            });
        })
        .detach();
    }

    /// A `.py` file chosen in the Files list. It must sit inside the open mission's workspace
    /// folder, which is checked off the interface thread. With no mission open, the window says so.
    fn open_listed_tab(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = self.mission_workspace() else {
            self.set_notice(PYTHON_NO_MISSION_NOTICE, cx);
            return;
        };
        let check = TabCheckContext {
            workspace: workspace.clone(),
            mission: self
                .runner
                .as_ref()
                .and_then(|runner| runner.mission_file_path()),
            epoch: self.runner.as_ref().map(|runner| runner.generation),
        };
        let checked_workspace = workspace.clone();
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let checked = bg
                .spawn(async move { tab_target(&checked_workspace, &path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_tab_check(&check, checked, window, cx)
            });
        })
        .detach();
    }

    /// Opens the checked `.py` file in its own tab. No text is dropped, so no prompt is needed.
    pub(crate) fn finish_tab_check(
        &mut self,
        check: &TabCheckContext,
        checked: Result<(PathBuf, String), &'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mission_workspace().as_deref() != Some(check.workspace.as_path())
            || self
                .runner
                .as_ref()
                .and_then(|runner| runner.mission_file_path())
                .as_deref()
                != check.mission.as_deref()
            || self.runner.as_ref().map(|runner| runner.generation) != check.epoch
        {
            return;
        }
        match checked {
            Ok((file, rel)) if check.workspace.join(&rel) == file => {
                self.open_script_file(rel, window, cx);
            }
            Ok(_) => {}
            Err(message) => self.set_notice(message, cx),
        }
    }

    /// The Edit control on a listed file. It opens the file in its own Script tab and leaves the
    /// open mission as it is. A `.py` file opens the same way when it is chosen.
    pub(crate) fn edit_listed_file(
        &mut self,
        rel: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !is_python_name(&rel) && !opens_in_script_tab(&rel) {
            return;
        }
        let Some(folder) = self.files_folder() else {
            return;
        };
        self.open_listed_tab(folder.join(rel), window, cx);
    }

    fn open_checked_file(
        &mut self,
        link: bool,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if link {
            self.set_notice(LINK_NOTICE, cx);
        } else {
            self.request_open_mission(path, window, cx);
        }
    }
}
