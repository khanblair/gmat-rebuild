//! Offers text kept during a system quit when its mission opens again.

use std::path::PathBuf;

use gpui_kit::{App, BackgroundExecutor, Context, PromptLevel, Window};

use super::{
    LoadedText, PaneState, SaveIntent, ScriptPane, Source,
    io::{SaveOutcome, run_save},
    merge_intent, recovery,
};

pub(super) fn run_save_and_clear(source: &Source, old_text: String, text: String) -> SaveOutcome {
    let mut outcome = run_save(&source.session, &source.path, old_text, text);
    if let SaveOutcome::Saved {
        recovery_warning, ..
    } = &mut outcome
        && let Some(path) = source.recovery_file.as_ref()
    {
        *recovery_warning = recovery::clear(path).err();
    }
    outcome
}

async fn clear_on_background(bg: &BackgroundExecutor, path: PathBuf) -> Result<(), String> {
    bg.spawn(async move { recovery::clear(&path) }).await
}

impl ScriptPane {
    pub(super) fn clear_recovery_then_finish(
        &mut self,
        path: Option<PathBuf>,
        intent: SaveIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = path else {
            self.save_error = None;
            self.finish_save(intent, true, cx);
            return;
        };
        self.saving = true;
        let bg = cx.background_executor().clone();
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let warning = clear_on_background(&bg, path).await.err();
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_clean_save(intent, warning, window, cx);
            });
        }));
    }

    fn finish_clean_save(
        &mut self,
        intent: SaveIntent,
        warning: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        self.task = None;
        self.save_error = warning
            .map(|_| "Script saved, but saved recovery text could not be cleared.".to_string());
        if let Some(next) = self.queued.take() {
            let next = merge_intent(Some(next), Some(intent)).unwrap_or(next);
            self.save(next, window, cx);
        } else {
            self.finish_save(intent, true, cx);
        }
    }

    /// Text that must survive a system quit, paired with its private recovery file.
    pub(crate) fn recovery_snapshot(&self, cx: &App) -> Option<(PathBuf, PathBuf, String)> {
        if !self.is_dirty(cx) {
            return None;
        }
        let source = self.source.as_ref()?;
        Some((
            source.recovery_file.clone()?,
            source.file.clone(),
            self.editor.read(cx).text(cx).to_string(),
        ))
    }

    pub(super) fn apply_loaded(
        &mut self,
        generation: u64,
        loaded: (Result<LoadedText, String>, Result<Option<String>, String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        let (result, recovery_text) = loaded;
        match result {
            Ok(loaded) => {
                self.disk_text = loaded.text.clone();
                self.digest = Some(loaded.digest);
                self.editor
                    .update(cx, |editor, cx| editor.set_text(&loaded.text, window, cx));
                match recovery_text {
                    Ok(Some(recovered)) => self.offer_recovery(generation, recovered, window, cx),
                    Ok(None) => self.state = PaneState::Ready,
                    Err(_) => {
                        self.save_error = Some(
                            "Could not read saved script text. The mission is open.".to_string(),
                        );
                        self.state = PaneState::Ready;
                    }
                }
            }
            Err(message) => {
                self.disk_text.clear();
                self.digest = None;
                self.editor
                    .update(cx, |editor, cx| editor.set_text("", window, cx));
                self.state = PaneState::Failed(message);
            }
        }
        self.refresh_sync(window, cx);
        if self.state == PaneState::Ready {
            self.start_watch(window, cx);
        }
        cx.notify();
    }

    fn offer_recovery(
        &mut self,
        generation: u64,
        recovered: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reply = window.prompt(
            PromptLevel::Warning,
            "Restore unsaved script text?",
            Some(
                "The app kept unsaved text from the last quit. Restore it or use the mission file.",
            ),
            &["Restore", "Use file"],
            cx,
        );
        let path = self
            .source
            .as_ref()
            .and_then(|source| source.recovery_file.clone());
        cx.spawn_in(window, async move |this, cx| {
            let choice = reply.await.ok();
            if choice == Some(1)
                && let Some(path) = path
            {
                let bg = cx.background_executor().clone();
                let _ = clear_on_background(&bg, path).await;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_recovery_choice((generation, choice, recovered), window, cx);
            });
        })
        .detach();
    }

    fn finish_recovery_choice(
        &mut self,
        reply: (u64, Option<usize>, String),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (generation, choice, recovered) = reply;
        if self.generation != generation {
            return;
        }
        if choice == Some(0) {
            self.editor
                .update(cx, |editor, cx| editor.set_text(&recovered, window, cx));
        }
        self.state = PaneState::Ready;
        self.refresh_sync(window, cx);
        self.start_watch(window, cx);
        cx.emit(super::ScriptPaneEvent::RecoveryResolved);
        cx.notify();
    }
}
