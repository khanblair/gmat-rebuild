//! "Show changes" in the script pane. The editor text is compared with the file text the
//! pane holds: the saved file, or the changed file on disk when the state is
//! unsynchronized. The diff is built on a background thread and trimmed before DiffView
//! shows it, so a large script does not stall the window.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Styled, Task,
    Window,
    component::{ActiveTheme as _, v_flex},
    div,
};
use ui::components::{DiffLine, DiffLineKind, DiffView, LineDiff, compute_line_diff};

use super::{PaneState, ScriptPane};

/// Unchanged lines kept on each side of a changed line.
const CONTEXT_LINES: usize = 3;
/// Most diff rows sent to DiffView.
const MAX_SHOWN_ROWS: usize = 2_000;
const DIFF_ID: &str = "script-diff";

/// The "Show changes" panel: whether it is open, and the last finished comparison.
#[derive(Default)]
pub(crate) struct DiffPanel {
    pub(super) open: bool,
    pub(super) result: Option<DiffResult>,
    pub(super) task: Option<Task<()>>,
}

/// A finished comparison. `view` is `None` when the two texts are the same.
pub(crate) struct DiffResult {
    view: Option<Entity<DiffView>>,
    note: Option<String>,
}

/// A diff ready to show: the trimmed lines, the note about trimming, and the line count
/// before trimming (shown in the DiffView summary).
struct Prepared {
    diff: LineDiff,
    note: Option<String>,
    total: usize,
}

/// Keeps each changed line with up to `CONTEXT_LINES` unchanged lines on either side.
/// Returns the kept lines and whether any line was dropped.
fn near_changes(diff: LineDiff) -> (LineDiff, bool) {
    let count = diff.lines.len();
    let mut keep = vec![false; count];
    for (ix, line) in diff.lines.iter().enumerate() {
        if line.kind != DiffLineKind::Unchanged {
            let end = (ix + CONTEXT_LINES + 1).min(count);
            keep[ix.saturating_sub(CONTEXT_LINES)..end].fill(true);
        }
    }
    let dropped = keep.contains(&false);
    let lines: Vec<DiffLine> = diff
        .lines
        .into_iter()
        .zip(keep)
        .filter_map(|(line, kept)| kept.then_some(line))
        .collect();
    (LineDiff { lines, ..diff }, dropped)
}

/// Builds the diff to show, or `None` when the texts are the same. Runs off the interface
/// thread. The note says what was trimmed.
fn prepare(before: &str, after: &str) -> Option<Prepared> {
    let full = compute_line_diff(before, after);
    if !full.has_changes() {
        return None;
    }
    let total = full.lines.len();
    let (mut diff, dropped) = near_changes(full);
    let mut notes = Vec::new();
    if dropped {
        notes.push("Unchanged lines away from a change are hidden.".to_string());
    }
    if diff.lines.len() > MAX_SHOWN_ROWS {
        notes.push(format!(
            "Showing the first {MAX_SHOWN_ROWS} of {} rows.",
            diff.lines.len()
        ));
        diff.lines.truncate(MAX_SHOWN_ROWS);
    }
    let note = (!notes.is_empty()).then(|| notes.join(" "));
    Some(Prepared { diff, note, total })
}

/// Creates the DiffView on the interface thread from a prepared diff.
fn into_result(prepared: Option<Prepared>, cx: &mut Context<ScriptPane>) -> DiffResult {
    match prepared {
        None => DiffResult {
            view: None,
            note: None,
        },
        Some(Prepared { diff, note, total }) => {
            let view = cx.new(|cx| DiffView::new(DIFF_ID, diff, cx));
            view.update(cx, |view, cx| view.set_total_lines(Some(total), cx));
            DiffResult {
                view: Some(view),
                note,
            }
        }
    }
}

/// Names the two texts that the diff compares. Before is the file, after is the editor.
fn compared_text(unsync: bool) -> &'static str {
    if unsync {
        "The file changed on disk after you started editing. Comparing the file on disk (before) with the editor text (after)."
    } else {
        "Comparing the saved file (before) with the editor text (after)."
    }
}

fn no_change_text(unsync: bool) -> &'static str {
    if unsync {
        "No changes. The editor text matches the file on disk."
    } else {
        "No changes. The editor text matches the saved file."
    }
}

impl ScriptPane {
    /// True while "Show changes" is on.
    pub(crate) fn diff_open(&self) -> bool {
        self.diff.open
    }

    /// The diff can be shown when the pane holds a mission's text.
    pub(crate) fn can_show_diff(&self) -> bool {
        matches!(self.state, PaneState::Ready | PaneState::Unsynchronized)
    }

    /// Opens or closes the panel. Opening starts the comparison.
    pub(crate) fn toggle_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff.open {
            self.diff = DiffPanel::default();
        } else if self.can_show_diff() {
            self.diff.open = true;
            self.refresh_diff(window, cx);
        }
        cx.notify();
    }

    /// Compares the editor text again while the panel is open. A newer comparison drops
    /// the older one. The last result stays on screen until the new one is ready.
    pub(crate) fn refresh_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.diff.open {
            return;
        }
        if !self.can_show_diff() {
            self.diff = DiffPanel::default();
            return;
        }
        let unsync = self.state == PaneState::Unsynchronized;
        let before = match &self.changed_disk_text {
            Some(disk) if unsync => disk.clone(),
            _ => self.disk_text.clone(),
        };
        let after = self.editor.read(cx).text(cx).to_string();
        let bg = cx.background_executor().clone();
        self.diff.task = Some(cx.spawn_in(window, async move |this, cx| {
            let prepared = bg.spawn(async move { prepare(&before, &after) }).await;
            let _ = this.update_in(cx, |this, _, cx| {
                this.diff.result = Some(into_result(prepared, cx));
                cx.notify();
            });
        }));
    }

    /// The line above the diff: the result, or the note about trimming.
    pub(crate) fn diff_status_text(&self) -> String {
        let unsync = self.state == PaneState::Unsynchronized;
        match &self.diff.result {
            None => "Working out the changes...".to_string(),
            Some(DiffResult { view: None, .. }) => no_change_text(unsync).to_string(),
            Some(DiffResult { note, .. }) => note.clone().unwrap_or_default(),
        }
    }

    /// Names the two texts that the panel compares in the current state.
    pub(crate) fn diff_compared_text(&self) -> &'static str {
        compared_text(self.state == PaneState::Unsynchronized)
    }

    /// The editor, or the diff panel while "Show changes" is on.
    pub(crate) fn render_body(&self, cx: &App) -> AnyElement {
        if !self.diff.open {
            return div()
                .flex_1()
                .min_h_0()
                .child(self.editor.clone())
                .into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let mut panel = v_flex()
            .flex_1()
            .min_h_0()
            .gap_2()
            .px_2()
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(self.diff_compared_text()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(self.diff_status_text()),
            );
        if let Some(view) = self.diff.result.as_ref().and_then(|r| r.view.clone()) {
            panel = panel.child(view);
        }
        panel.into_any_element()
    }
}

#[cfg(test)]
impl ScriptPane {
    /// True once a comparison has finished, whether or not it found changes.
    pub(crate) fn diff_ready(&self) -> bool {
        self.diff.result.is_some()
    }

    /// True when the finished comparison found changes and shows a DiffView.
    pub(crate) fn diff_has_view(&self) -> bool {
        self.diff.result.as_ref().is_some_and(|r| r.view.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_texts_have_no_diff_to_show() {
        assert!(prepare("a\nb\n", "a\nb\n").is_none());
    }

    #[test]
    fn unchanged_lines_far_from_an_edit_are_hidden() {
        let before: String = (0..1_000).map(|n| format!("Line{n};\n")).collect();
        let after = before.replacen("Line500;", "Line500 = 1;", 1);
        let prepared = prepare(&before, &after).expect("changed");
        // One removed and one added line, with three unchanged lines on each side.
        assert_eq!(prepared.diff.lines.len(), 2 * CONTEXT_LINES + 2);
        assert_eq!(prepared.total, 1_001);
        assert!(prepared.note.is_some_and(|text| text.contains("hidden")));
    }

    #[test]
    fn one_edit_in_a_10000_line_script_shows_only_the_change() {
        let before: String = (0..10_000).map(|n| format!("Line{n};\n")).collect();
        let after = before.replacen("Line5000;", "Line5000 = 1;", 1);
        let prepared = prepare(&before, &after).expect("changed");
        assert_eq!(prepared.diff.lines.len(), 2 * CONTEXT_LINES + 2);
        assert_eq!(prepared.total, 10_001);
    }

    #[test]
    fn large_changed_middle_is_capped_before_the_view() {
        let before: String = (0..3_000).map(|n| format!("old-{n}\n")).collect();
        let after: String = (0..3_000).map(|n| format!("new-{n}\n")).collect();
        let prepared = prepare(&before, &after).expect("changed");
        assert_eq!(prepared.diff.lines.len(), MAX_SHOWN_ROWS);
        assert_eq!(prepared.total, 6_000);
        assert!(
            prepared
                .note
                .is_some_and(|text| text.contains("Showing the first"))
        );
    }
}
