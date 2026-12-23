# P1-18: bypass permission mode

Worker: Haiku.

## Goal

A fifth permission mode, `bypass`: nothing asks. `read`, `edit` and `external` are all allowed; `forbidden`
stays refused; the audit log is still written. Only the user's own click in the mode menu turns it on (never an
action, the agent, MCP, a script, a rules file or any file in a workspace). The app remembers it after a restart,
in a file of its own under `~/Library/Application Support/gmat-rebuild/` (next to the permission rules; refuse a
link, a large file or unknown content and fall back to `ask`). Only `bypass` and `ask` need to be remembered.
While on, a clearly visible warning stays on screen (status bar and agent panel). Read `docs/security.md`,
"Authorization and permission modes".

## Files you may edit

- `crates/app-core/src/permissions.rs`, `action_dispatch.rs`, `actions.rs`, `action_permissions.rs`,
  `action_plan.rs`, `permission_rules.rs`, a new `mode_store.rs`, `lib.rs`
- `crates/app-core/tests/` (new `bypass_mode.rs`; `permissions.rs`, `permission_rules.rs`, `plan_mode.rs`)
- `crates/ui/src/components/mode_menu.rs`, `agent_conversation_model.rs`, `agent_panel.rs`
- `crates/app-desktop/src/agent_chat.rs`, `agent_permissions.rs`, `agent_wiring.rs`, `agent_wiring/`,
  `panels/status_bar.rs`, `agent_mode_window_tests.rs`
- `crates/agent/src/evaluation.rs` and `crates/mcp/src/` only if a `match` on the mode needs the new arm

## Done when

- Tests: each risk class under bypass, `forbidden` still refused, audit written, no action can set the mode,
  persistence round trip, broken or linked mode file gives `ask`.
- Every `match` on `PermissionMode` handles the new mode.

## Rules for this run

Write code and tests only. Do not run cargo, cmake, or any build or test: the lead builds and runs them.
Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or chained commands. Edit only the files listed.
The files already hold working code: read before you change. Files stay under 500 lines, functions under 60
lines and at most 5 arguments. Simple English in code and comments, no em-dashes or emoji.
If you add a module to `app-desktop` or `app-core`, do not edit `main.rs` or `lib.rs` unless listed: report the
`mod` line the lead must add. End with the report format in AGENTS.md, and list what you could not be sure compiles.
