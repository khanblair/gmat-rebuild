//! What a pending request will do when approved, and how it is shown.

use crate::action_fs::PlannedWrite;
use crate::action_types::PendingRequest;
use crate::run_check::RunFinding;
use crate::run_store::RunInspection;

/// What a pending request will do when approved.
pub(crate) enum StoredRequest {
    Write(PlannedWrite),
    RunStart {
        inspection: RunInspection,
        files: Vec<String>,
        findings: Vec<RunFinding>,
    },
    RunStop {
        run_id: String,
    },
}

impl StoredRequest {
    pub(crate) fn path(&self) -> String {
        match self {
            Self::Write(planned) => planned.path.relative.clone(),
            Self::RunStart { inspection, .. } => inspection.mission().to_string(),
            Self::RunStop { .. } => String::new(),
        }
    }

    pub(crate) fn view(
        &self,
        id: &str,
        action: &str,
        risk: crate::permissions::RiskClass,
    ) -> PendingRequest {
        let (before, after, changes_files, files, findings, note) = match self {
            Self::Write(planned) => (
                planned.before_text.clone(),
                planned.after_text.clone(),
                true,
                vec![planned.path.relative.clone()],
                Vec::new(),
                None,
            ),
            Self::RunStart {
                files, findings, ..
            } => {
                let note = if findings.is_empty() {
                    "The pre-run check found nothing outside the workspace."
                } else {
                    "The pre-run check found outside effects, listed in findings."
                };
                (
                    String::new(),
                    String::new(),
                    false,
                    files.clone(),
                    findings.clone(),
                    Some(note.to_string()),
                )
            }
            Self::RunStop { run_id } => (
                String::new(),
                String::new(),
                false,
                Vec::new(),
                Vec::new(),
                Some(format!("Stops live run {run_id}.")),
            ),
        };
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
}
