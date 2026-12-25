//! The `help.search` action: search GMAT's help pages, or read one page.
//!
//! Argument and output types and the JSON Schema are here too. The read runs
//! with no session lock held, as the other read actions do.

use std::sync::{Arc, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_types::{ActionError, ActionOutput};
use crate::actions::ActionSession;
use crate::audit::{AuditEvent, AuditResult};
use crate::help_library::{HelpBlock, HelpError, HelpHit, HelpLibrary, HelpPage};
use crate::permissions::Decision;

/// Most lines `help.search` returns for one page.
pub const MAX_HELP_LINES: usize = 2000;
/// Most hits `help.search` returns for a query.
pub const HELP_SEARCH_LIMIT: usize = 20;
/// Longest query, in characters.
const MAX_QUERY_CHARS: usize = 200;

/// Arguments of `help.search`. `page`, when set, returns that page's text and
/// ignores `query` for the answer.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelpSearchArgs {
    pub query: String,
    #[serde(default)]
    pub page: Option<String>,
}

/// The text of one help page, cut at `MAX_HELP_LINES` lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelpPageText {
    pub name: String,
    pub title: String,
    pub text: String,
    pub line_count: usize,
    pub truncated: bool,
}

/// Output of `help.search`: hits for a query, or one page's text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelpSearchOutput {
    pub hits: Vec<HelpHit>,
    pub page: Option<HelpPageText>,
}

impl ActionSession {
    /// The help pages: the install's `docs/help/html` when it exists, else the engine
    /// folder's pages. None when there is neither.
    pub fn help_library(&self) -> Option<HelpLibrary> {
        let engine = self.runs.engine();
        let engine_dir = engine.as_ref().map(|(_, dir)| dir.as_path());
        crate::gmat_install::help_library(self.runs.install().as_deref(), engine_dir)
    }
}

pub(crate) fn help_search_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "Words to find in the help pages. Every word must occur in a page. Up to 20 hits, title matches first." },
            "page": { "type": "string", "description": "File name of one help page without .html, such as Achieve or Spacecraft. Returns that page's text (at most 2000 lines)." }
        },
        "required": ["query"],
        "additionalProperties": false
    })
}

/// Runs `help.search` and writes its audit line. Takes the session lock only
/// to read the audit handle, as `read_action_audited` does.
pub(crate) fn help_search_audited(
    state: MutexGuard<'_, SessionState>,
    library: Option<HelpLibrary>,
    args: &HelpSearchArgs,
    ctx: &AuditCtx<'_>,
) -> Result<ActionOutput, ActionError> {
    let audit = Arc::clone(&state.audit);
    drop(state);
    let outcome = help_search(library, args);
    let result = if outcome.is_ok() {
        AuditResult::Succeeded
    } else {
        AuditResult::Failed
    };
    audit.record(AuditEvent {
        actor: ctx.actor,
        action: ctx.action.to_string(),
        arg_digest: ctx.arg_digest.clone(),
        decision: Decision::Allow,
        result,
    })?;
    outcome
}

fn help_search(
    library: Option<HelpLibrary>,
    args: &HelpSearchArgs,
) -> Result<ActionOutput, ActionError> {
    let library = library.ok_or(HelpError::NotInstalled)?;
    if args.query.chars().count() > MAX_QUERY_CHARS {
        return Err(ActionError::InvalidArguments {
            action: "help.search".to_string(),
            message: format!("query must be at most {MAX_QUERY_CHARS} characters"),
        });
    }
    let output = match &args.page {
        Some(name) => HelpSearchOutput {
            hits: Vec::new(),
            page: Some(page_text(&library.page(name)?)),
        },
        None => HelpSearchOutput {
            hits: library.search(&args.query, HELP_SEARCH_LIMIT)?,
            page: None,
        },
    };
    Ok(ActionOutput::HelpSearch(output))
}

/// Renders a page as lines: list items get `- `, headings get `## `.
fn page_text(page: &HelpPage) -> HelpPageText {
    let mut lines: Vec<String> = Vec::new();
    for block in &page.blocks {
        let prefix = match block {
            HelpBlock::ListItem(_) => "- ",
            HelpBlock::Heading(_) => "## ",
            HelpBlock::Paragraph(_) | HelpBlock::Code(_) => "",
        };
        for line in block.text().split('\n') {
            lines.push(format!("{prefix}{line}"));
        }
    }
    // The count is the whole page, so a caller can tell how much was cut.
    let line_count = lines.len();
    let truncated = line_count > MAX_HELP_LINES;
    lines.truncate(MAX_HELP_LINES);
    HelpPageText {
        name: page.name.clone(),
        title: page.title.clone(),
        line_count,
        text: lines.join("\n"),
        truncated,
    }
}
