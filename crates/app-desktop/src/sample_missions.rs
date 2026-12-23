//! Sample missions: the `.script` files in the engine's `samples` folder, listed with the
//! tutorials first and searched by name. Opening one asks where to save a copy with the system
//! save panel, writes only that copy, then opens it through the same path as Open, so unsaved
//! script text is asked about the same way. The engine folder is only read.

use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};

use crate::new_mission::{check_save_folder, mission_path_for_choice, save_start_folder};
use crate::shell::MainWindow;

/// The folder inside the engine folder that holds the sample missions.
const SAMPLES_FOLDER: &str = "samples";
/// File name prefix of the tutorials. They are listed before the other samples.
const TUTORIAL_PREFIX: &str = "Tut_";

/// One sample mission in the engine's samples folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleEntry {
    /// The file name, such as `Tut_Achieve.script`.
    pub file_name: String,
    /// True for a tutorial (a name that starts with `Tut_`).
    pub tutorial: bool,
}

/// The samples folder of an engine folder.
pub fn samples_dir(engine_dir: &Path) -> PathBuf {
    engine_dir.join(SAMPLES_FOLDER)
}

/// True when the name ends in `.script`.
fn has_script_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("script"))
}

/// Lists the `.script` files directly in `dir`. Folders and links are left out. Tutorials come
/// first; each group is sorted by name, without regard to case.
pub fn list_samples(dir: &Path) -> Result<Vec<SampleEntry>, String> {
    let entries = fs::read_dir(dir).map_err(|err| {
        format!(
            "Could not read the sample missions ({}): {err}.",
            dir.display()
        )
    })?;
    let mut samples: Vec<SampleEntry> = entries
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.file_name().into_string().ok()?;
            let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
            if !is_file || !has_script_extension(&file_name) {
                return None;
            }
            Some(SampleEntry {
                tutorial: file_name.starts_with(TUTORIAL_PREFIX),
                file_name,
            })
        })
        .collect();
    samples.sort_by_cached_key(|sample| {
        (
            !sample.tutorial,
            sample.file_name.to_lowercase(),
            sample.file_name.clone(),
        )
    });
    Ok(samples)
}

/// The samples whose file name holds every word of `query`, without regard to case. An empty
/// query gives every sample. The order of `samples` is kept.
pub fn search_samples(samples: &[SampleEntry], query: &str) -> Vec<SampleEntry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    samples
        .iter()
        .filter(|sample| {
            let name = sample.file_name.to_lowercase();
            words.iter().all(|word| name.contains(word.as_str()))
        })
        .cloned()
        .collect()
}

/// The path of one sample in `dir`. The name must be a plain `.script` file name, and a regular
/// file (not a link) must exist under it.
pub fn sample_path(dir: &Path, file_name: &str) -> Result<PathBuf, String> {
    let plain = !file_name.is_empty()
        && !file_name.contains(['/', '\\'])
        && file_name != "."
        && file_name != "..";
    let path = dir.join(file_name);
    // symlink_metadata does not follow a link, so a link is not a sample.
    let is_sample = plain
        && has_script_extension(file_name)
        && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
    if is_sample {
        Ok(path)
    } else {
        Err(format!("{file_name} is not a sample mission."))
    }
}

/// Copies the sample at `source` to `dest`. `dest` must not be inside one of the `protected`
/// folders (the engine folder and the GMAT install), and it must not be a link or a folder. The
/// sample is read where it is; only `dest` is written.
pub fn copy_sample(source: &Path, protected: &[PathBuf], dest: &Path) -> Result<(), String> {
    let protected = protected
        .iter()
        .map(|folder| {
            fs::canonicalize(folder)
                .map_err(|err| format!("Could not read the GMAT folder: {err}."))
        })
        .collect::<Result<Vec<PathBuf>, String>>()?;
    let parent = match dest.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let parent = fs::canonicalize(parent)
        .map_err(|err| format!("Could not save the copy ({}): {err}.", dest.display()))?;
    if protected.iter().any(|folder| parent.starts_with(folder)) {
        return Err(
            "The copy cannot go in the engine or GMAT folder. Choose another folder.".to_owned(),
        );
    }
    if let Ok(meta) = fs::symlink_metadata(dest)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(format!(
            "Cannot write the copy: {} is not a plain file.",
            dest.display()
        ));
    }
    let bytes = fs::read(source)
        .map_err(|err| format!("Could not read the sample ({}): {err}.", source.display()))?;
    fs::write(dest, bytes)
        .map_err(|err| format!("Could not save the copy ({}): {err}.", dest.display()))
}

/// What a copy needs once the user has picked a path.
struct SampleRequest {
    source: PathBuf,
    /// The folders the copy must not go in: the engine folder and the GMAT install.
    protected: Vec<PathBuf>,
}

impl MainWindow {
    /// Closes the help overlay, then shows the save panel for a copy of the sample `file_name`.
    /// Nothing is written until the panel returns a path.
    pub(crate) fn sample_copy_dialog(
        &mut self,
        file_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_actions_blocked() {
            return;
        }
        let Some((dir, protected)) = self
            .runner
            .as_ref()
            .and_then(|runner| Some((runner.samples_folder()?, runner.protected_folders())))
        else {
            self.set_notice("Sample missions are not available yet.", cx);
            return;
        };
        let source = match sample_path(&dir, &file_name) {
            Ok(source) => source,
            Err(message) => {
                self.show_runner_error(message, cx);
                return;
            }
        };
        self.close_help(window, cx);
        let receiver = cx.prompt_for_new_path(&save_start_folder(None), Some(file_name.as_str()));
        let request = SampleRequest { source, protected };
        cx.spawn_in(window, async move |this, cx| {
            let reply = receiver.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.handle_sample_copy_reply(reply, request, window, cx)
            });
        })
        .detach();
    }

    fn handle_sample_copy_reply(
        &mut self,
        reply: Result<gpui_kit::Result<Option<PathBuf>>, impl std::fmt::Display>,
        request: SampleRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.run_actions_blocked() {
            return;
        }
        match reply {
            Ok(Ok(Some(path))) => {
                self.write_sample_copy(request, mission_path_for_choice(path), window, cx);
            }
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(err)) => {
                self.show_runner_error(format!("Could not open save dialog: {err}."), cx);
            }
        }
    }

    /// Writes the copy off the interface thread, then opens it.
    fn write_sample_copy(
        &mut self,
        request: SampleRequest,
        dest: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let job = dest.clone();
            let written = bg
                .spawn(async move {
                    check_save_folder(&job)
                        .and_then(|()| copy_sample(&request.source, &request.protected, &job))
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
