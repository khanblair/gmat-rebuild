//! Watches the open mission's file for changes made by another program (the agent, an MCP
//! client, an editor). The stat check runs off the interface thread every second. The text is
//! read through the script action only when the stat changed.

use std::time::Duration;

use gpui_kit::{AsyncWindowContext, BackgroundExecutor, Context, WeakEntity, Window};

use super::io::{FileStamp, LoadedText, file_stamp, read_script};
use super::{ScriptPane, Source};
use crate::script_pane::PaneState;

/// How often the file stamp is checked while a mission is open.
const WATCH_INTERVAL: Duration = Duration::from_secs(1);

/// One check of the watch loop. Returns `false` when the pane is gone and the loop must stop.
async fn watch_tick(
    this: &WeakEntity<ScriptPane>,
    bg: &BackgroundExecutor,
    source: &Source,
    last: &mut Option<FileStamp>,
    cx: &mut AsyncWindowContext,
) -> bool {
    bg.timer(WATCH_INTERVAL).await;
    let Ok(busy) = this.update(cx, |this, _| this.saving) else {
        return false;
    };
    // A save in flight owns the file; its own write is not an outside change.
    if busy {
        return true;
    }
    let file = source.file.clone();
    let stamp = bg.spawn(async move { file_stamp(&file) }).await;
    if stamp == *last {
        return true;
    }
    *last = stamp;
    let session = source.session.clone();
    let path = source.path.clone();
    let read = bg.spawn(async move { read_script(&session, &path) }).await;
    this.update_in(cx, |this, window, cx| this.apply_watched(read, window, cx))
        .is_ok()
}

impl ScriptPane {
    /// Starts the watch loop for the open mission. Replacing or dropping `watch_task` stops it.
    pub(super) fn start_watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        let bg = cx.background_executor().clone();
        self.watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            let file = source.file.clone();
            let mut last: Option<FileStamp> = bg.spawn(async move { file_stamp(&file) }).await;
            while watch_tick(&this, &bg, &source, &mut last, cx).await {}
        }));
    }

    /// Applies a changed file. An unmodified editor reloads. A modified one shows the
    /// unsynchronized state and keeps both texts until the user chooses.
    fn apply_watched(
        &mut self,
        read: Result<LoadedText, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(loaded) = read else {
            return;
        };
        match self.state {
            PaneState::Ready if self.digest.as_deref() == Some(loaded.digest.as_str()) => {}
            PaneState::Ready if self.is_dirty(cx) => {
                self.changed_disk_text = Some(loaded.text);
                self.changed_disk_digest = Some(loaded.digest);
                self.state = PaneState::Unsynchronized;
                self.refresh_sync(window, cx);
                cx.notify();
            }
            PaneState::Ready => {
                self.disk_text = loaded.text.clone();
                self.digest = Some(loaded.digest);
                self.editor
                    .update(cx, |editor, cx| editor.set_text(&loaded.text, window, cx));
                self.refresh_sync(window, cx);
                cx.notify();
            }
            PaneState::Unsynchronized => {
                self.changed_disk_text = Some(loaded.text);
                self.changed_disk_digest = Some(loaded.digest);
                self.refresh_diff(window, cx);
                cx.notify();
            }
            PaneState::Empty | PaneState::Loading | PaneState::Failed(_) => {}
        }
    }
}
