# UI-15b: wire the chat box, the model button and formatted agent text

## Goal

The agent panel reads like a normal chat app (Claude, Codex). Three new components already
exist, written but never compiled and not yet declared as modules. Put them to use.

- `crates/ui/src/components/composer.rs`: one box with the text field and the mode, model,
  effort and Send or Stop controls.
- `crates/ui/src/components/model_menu.rs`: the model button and its menu.
- `crates/ui/src/components/agent_markdown.rs`: formatted agent answers that fetch and open
  nothing by themselves.

Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Agent panel" and
"Formatted text rules". Plan tasks 15 and 16 in `docs/superpowers/plans/2026-12-23-ui-redesign.md`.
Briefs that made the components: `.agents/tasks/UI-15a-composer.md`, `UI-16a-agent-markdown.md`.

## Do

- Declare the three modules in `mod.rs` with the exports the app needs.
- The panel's chat box is the composer: one box, 1 to 8 lines, mode, model, effort, a round
  Send button that becomes Stop while the agent runs. Return sends, Shift+Return adds a line,
  blank text does not send. Keep the ids `agent-input`, `agent-send`, `agent-stop`.
- Model button: the selected provider's model or "Choose model"; its menu lists only providers
  that have a key, then "Provider settings". The app passes these in (`shell_agent_panel.rs`).
  Choosing a provider selects it the same way the Settings screen does.
- Panel header: "Agent" and the close button. The reported token total moves to the foot of the
  model menu.
- Saved rules: the list leaves the panel (Settings, Permissions has it). The "N allowed" button
  for this session's allowances stays reachable.
- Empty states: with no provider key, "Connect a provider" with a button that opens Provider
  settings. With a key and no conversation, one short line that says what to ask.
- Agent answers (only agent answers, not user text, tool text or engine text) are drawn with
  `agent_markdown`. A link click shows the full address and opens it only after the user says
  yes (`cx.open_url`), and only for `http` and `https`.

## Files you may edit

- `crates/ui/src/components/agent_panel*.rs` (and the `agent_panel/` folder), `composer.rs`,
  `model_menu.rs`, `agent_markdown.rs`, `mode_menu.rs`, `thinking_menu.rs`, `mod.rs`,
  `crates/ui/src/lib.rs` (exports only)
- `crates/ui/tests/agent_*.rs`
- `crates/app-desktop/src/shell_agent_panel.rs`, `panels/agent_panel.rs` and the app's
  `agent_panel*_tests.rs`, `agent_tests.rs`

If another file must change, say so in your report instead.

## Tests (write first, as code; the lead runs them)

Return sends, Shift+Return adds a line, `agent-stop` shows while running, no key shows
"Connect a provider", a link click asks first and does not open by itself, user text is not
formatted. A test that pressed a removed control reaches the same command another way and keeps
what it checks. Never weaken a safety assertion (approvals, escaping, no fetching).

## Rules

- Run no `cargo` command, no `rustfmt` and no build. The lead compiles and tests afterwards.
- The only shell commands you may run are `rg` and `ls`, one at a time, no pipes, no `cd`. Do
  not run `sed`, `cat`, `cp`, `mkdir`, `rm`, `find`, `head` or `tail`: earlier workers did and
  broke their brief. Read files with the Read tool; change them with Edit or Write.
- Do not call the advisor tool. Do not kill any process. Never open `.env`.
- Limits: at most 5 function arguments, 60 lines per function, 500 lines per source file.
- Check every outside API against its source before you call it; you cannot compile.
- Plain, simple English in code and comments. No em-dashes, no emoji.

## Report

Files changed (one line each), each "Do" line met or not met, what is not verified, questions.
