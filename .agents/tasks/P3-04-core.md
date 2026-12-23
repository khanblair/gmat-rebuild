# P3-04 (core): help pages and search (F13)

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first.

## Goal

`app-core` reads GMAT's own help pages (249 HTML files in `<engine folder>/docs/help/html/`, for example `build/engine/gmat/docs/help/html/Achieve.html`, encoded ISO-8859-1), turns a page into plain text blocks, searches them, and offers the action `help.search` (`docs/architecture.md`, API table) to the agent and MCP. A second worker builds the help panel on the API below at the same time, so keep these signatures exactly.

```rust
pub struct HelpLibrary;                       // cheap to make
impl HelpLibrary {
    pub fn open(help_dir: impl Into<PathBuf>) -> Self;          // the folder that holds the .html files
    pub fn from_engine_dir(engine_dir: &Path) -> Self;          // <engine_dir>/docs/help/html
    pub fn page(&self, name: &str) -> Result<HelpPage, HelpError>;
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<HelpHit>, HelpError>;
}
pub struct HelpPage { pub name: String, pub title: String, pub blocks: Vec<HelpBlock> }
pub enum HelpBlock { Heading(String), Paragraph(String), Code(String), ListItem(String) }
pub struct HelpHit { pub name: String, pub title: String, pub excerpt: String }
pub enum HelpError { /* NotInstalled, UnknownPage(String), Unreadable(..) */ }   // implements Display and std::error::Error
/// The page for a resource type or a command name, for example "Spacecraft" or "Achieve".
/// A name with no page of its own gives "index".
pub fn help_page_for(type_or_command: &str) -> &'static str;
impl ActionSession { pub fn help_library(&self) -> Option<HelpLibrary>; }   // None without engine paths
```

All are exported from the crate root. A page `name` is the file stem.

Rules:
- The page name comes from a model or a user: accept only a plain stem (letters, digits, `_`, `-`), refuse anything else as unknown, never build a path from other text, and do not follow a symbolic link out of the help folder. Read at most 2 MiB of one file.
- Decode ISO-8859-1 (each byte is its code point). Skip `head`, `script`, `style` and the DocBook `navheader` and `navfooter` blocks. Decode the named entities the pages use and numeric ones. Keep line breaks in `pre`. No new dependency: write a small tag scanner that cannot panic on broken or deeply nested markup (no recursion).
- `help_page_for` covers GMAT's resource types and commands whose page name differs from the type name (check the file list with `ls`), and only returns a page that exists in that list.
- Search: case-insensitive, every word of the query must occur in the page; title matches rank first; `limit` is capped at 20; an excerpt is at most 200 characters around the first match; an empty query gives no hits.
- The action: `help.search`, tool name `help_search`, `RiskClass::Read`, arguments `query` (string, required) and `page` (string, optional: return that page's text instead, capped at 2000 lines, with a flag when cut). Follow how `results.read` or `run.list` are declared, parsed, dispatched and audited. Without engine paths it returns a plain "help is not installed" error.

## Files you may edit

`crates/app-core/src/help_html.rs` (new), `crates/app-core/src/help_library.rs` (new), `crates/app-core/src/help_topics.rs` (new), `crates/app-core/src/action_help.rs` (new), `crates/app-core/src/action_table.rs`, `crates/app-core/src/action_types.rs`, `crates/app-core/src/actions.rs`, `crates/app-core/src/action_dispatch.rs`, `crates/app-core/src/lib.rs`, `crates/app-core/tests/help.rs` (new).

`action_dispatch.rs` is 461 lines and `actions.rs` 471: the limit is 500, so put new code in the new files.

## Limits and commands

500 lines per file, 60 lines per function, at most 5 arguments. Allowed: `ls`, `cat`, `grep`, `rg`, `wc`. Do not run cargo or any script: a long run is using the machine and the lead builds afterwards, so re-read your code carefully for type errors. Never open `.env`, start no subagents, leave git alone.

## Done when

- Tests in `tests/help.rs` build their own small help folder in a temporary directory and cover: page to blocks, entities, nav blocks dropped, broken markup, search ranking and limit, an unsafe page name, a missing folder, and the action through the session.
- `help.search` is in the action table.
