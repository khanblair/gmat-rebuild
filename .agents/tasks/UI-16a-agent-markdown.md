# UI-16a: formatted agent text

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`, except where this brief says otherwise.

## Goal

A component that draws an agent answer as formatted text without ever fetching or opening anything by itself. Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Formatted text rules". This is a safety boundary: agent text can be steered by a file or a web page.

## New file

`crates/ui/src/components/agent_markdown.rs`

## Do

- Escape the text first with `escape_layout_text` from `safe_text.rs`, then draw it with the toolkit `TextView` (markdown). Write no parser.
- No image, in markdown or in inline HTML, is ever fetched. Read the toolkit's text view source and prove, with file and line, that every image path goes through the resolver you set and that your resolver's answer cannot start a load of a remote or file address. If the toolkit has a path you cannot block, stop and say so: that changes the design.
- A link click opens nothing: it hands the full address to a callback, which the panel uses to ask the user. `pub fn safe_link(address: &str) -> Option<String>` accepts only `http` and `https`; check that no toolkit path opens a link without the callback.
- Keep a signature of at most 5 arguments; use a props struct if needed.

## Tests

`safe_link` with http, https, upper case, leading space, `javascript:`, `file:`, `data:`, a custom scheme and no scheme; direction characters come out escaped; a render test showing that a markdown image and an HTML image are not fetched and that a link calls the callback.

## Rules for this task

This is a write-only task. Another worker is building the app now, and only one build may run at a time.

- Create only the files listed. Edit no existing file. Do not declare the module (`mod.rs`, `main.rs`, `lib.rs`): the lead does that later. Add no file under a `tests/` folder, because cargo would compile it now.
- Run no `cargo` command and no build. Allowed shell commands: `ls`, `cat`, `grep`, `rg`, one at a time, no pipes and no `cd`. Do not call the advisor tool.
- You cannot compile, so check every outside API you call against its source (`~/.cargo/registry/src/*/gpui-component-1.1.0`, `gpui-kit-1.1.0`, `gpui-base-1.1.0`) and follow how this repository already uses it. In your report, list each outside API with the file and line that shows its signature.
- Put tests in `#[cfg(test)] mod tests` inside your new file. They run after the lead declares the module.
- Files at most 500 lines, functions at most 60 lines and 5 arguments. Simple English in comments, no em-dashes or emoji.
- Never open `.env`. Leave git, `third_party/` and `build/engine/` alone.

End with the report in `AGENTS.md`, plus the public names and types you made and the lines the lead must add to use them.
