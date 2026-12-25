//! What a pending request will do when approved, and how it is shown.

use crate::action_fs::PlannedWrite;
use crate::action_types::PendingRequest;
use crate::actions::undo_action::{EditUndoArgs, UndoPreview};
use crate::run_check::RunFinding;
use crate::run_registry::CheckedSetup;
use crate::run_store::RunInspection;

/// What a pending request will do when approved.
pub(crate) enum StoredRequest {
    Write(PlannedWrite),
    RunStart {
        inspection: RunInspection,
        files: Vec<String>,
        findings: Vec<RunFinding>,
        /// The setup of the pre-run check, when one ran.
        setup: Option<CheckedSetup>,
    },
    RunStop {
        run_id: String,
    },
    RunPause {
        run_id: String,
    },
    RunResume {
        run_id: String,
    },
    EditUndo {
        args: EditUndoArgs,
        preview: UndoPreview,
    },
}

impl StoredRequest {
    pub(crate) fn path(&self) -> String {
        match self {
            Self::Write(planned) => planned.path.relative.clone(),
            Self::RunStart { inspection, .. } => inspection.mission().to_string(),
            Self::RunStop { .. } | Self::RunPause { .. } | Self::RunResume { .. } => String::new(),
            Self::EditUndo { args, .. } => args.path.clone(),
        }
    }

    pub(crate) fn view(
        &self,
        id: &str,
        action: &str,
        risk: crate::permissions::RiskClass,
    ) -> PendingRequest {
        let (before, after, changes_files, files, findings, note) = self.view_parts();
        PendingRequest {
            id: id.to_string(),
            action: action.to_string(),
            risk,
            path: self.path(),
            before,
            after,
            changes_files,
            files,
            findings,
            note,
        }
    }

    /// The before text, after text, changes flag, files, findings and note of a request.
    fn view_parts(&self) -> ViewParts {
        match self {
            Self::Write(planned) => write_view(planned),
            Self::RunStart {
                files, findings, ..
            } => run_start_view(files, findings),
            Self::RunStop { run_id } => note_view(format!("Stops live run {run_id}.")),
            Self::RunPause { run_id } => note_view(format!("Pauses live run {run_id}.")),
            Self::RunResume { run_id } => note_view(format!("Resumes paused run {run_id}.")),
            Self::EditUndo { args, preview } => undo_view(args, preview),
        }
    }
}

/// The parts of a pending request shown to the user, in the order `view` reads them.
type ViewParts = (
    String,
    String,
    bool,
    Vec<String>,
    Vec<RunFinding>,
    Option<String>,
);

fn write_view(planned: &PlannedWrite) -> ViewParts {
    (
        planned.before_text.clone(),
        planned.after_text.clone(),
        true,
        vec![planned.path.relative.clone()],
        Vec::new(),
        None,
    )
}

fn run_start_view(files: &[String], findings: &[RunFinding]) -> ViewParts {
    let note = if findings.is_empty() {
        "The pre-run check found nothing outside the workspace."
    } else {
        "The pre-run check found outside effects, listed in findings."
    };
    (
        String::new(),
        String::new(),
        false,
        files.to_vec(),
        findings.to_vec(),
        Some(note.to_string()),
    )
}

/// A view with no text, no files and no findings, only a note.
fn note_view(note: String) -> ViewParts {
    (
        String::new(),
        String::new(),
        false,
        Vec::new(),
        Vec::new(),
        Some(note),
    )
}

/// An undo shows the file's text now and after the undo, as an edit does.
fn undo_view(args: &EditUndoArgs, preview: &UndoPreview) -> ViewParts {
    (
        preview.before_text.clone(),
        preview.after_text.clone(),
        true,
        vec![args.path.clone()],
        Vec::new(),
        Some(format!(
            "Undoes the newest edit to {}. Refused if the file changed since that edit.",
            args.path
        )),
    )
}
