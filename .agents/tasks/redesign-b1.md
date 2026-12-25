# Task redesign-b1: the agent panel

You are worker B of the interface redesign. The design target is the prototype
`Periapsis - Periapsis prototype.html` in the repository root. The lead's decoded copy of it
(`proto/template.html`) and screenshots of every state (`shots/proto/`) are in the scratchpad folder
named in your prompt. Worker A has already redesigned the work area: read `crates/ui/src/kit.rs`,
`icons.rs` and `tokens.rs` and reuse them.

This brief is the agent panel only. Settings and plots follow in later briefs.

## Read first

- Prototype markup lines 307 to 402 and the logic from line 1056 to 1460 (agent script, cards,
  menus). Screenshots `30-*` to `47-*`, `63-compact.png`, `64-compact-agent.png`.
- `docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/security.md` (permission modes and approvals).
- `AGENTS.md`, the Workers section.

## What to build

Every one of these, compared state by state with its screenshot: header with "Agent", "New chat",
waiting and working states; empty state with suggestions; user bubble; thinking row; tool call
group card; approval cards for a run, an edit and an external action, with Allow, Deny, "Allow
edits for this session", Allowed with Undo, Denied and Expired; plan card and its approval; error
card with Retry and Open Providers; "Stopped by you"; the Bypass banner with "Use Ask"; composer
with mode, model and effort chips and the round send and stop button; the mode, model and effort
menus with checks, descriptions and "No key"; the disclosure line and token count under the
composer; the compact overlay.

Left over from redesign-a: in the compact window `panels/agent_panel.rs` still draws a dimming layer
over the work area behind the open agent panel. Compare with `64-compact-agent.png` and follow it.

Suggestions must be true for the open mission (do not offer "check both goals" for a mission with no
goals). The "Connect a provider" state stays for when no key is set.

## Must not happen

- An approval card shows less than it does today. Every field of `ApprovalRequest`
  (`ui/src/components/agent_model.rs`) stays visible: action, whether it changes files, every file,
  every argument, the whole diff, risk, state and the reason it is incomplete. No new cut or
  ellipsis on any of them, and the rules that disable Allow stay as they are.
- An action or keyboard path disappears. A test is deleted or loosened because a control moved:
  the test moves with the control.
- Mock data or a dead control. If the app has no data for a prototype element, leave it out and say
  so in the report.
- A network call to any AI provider. Never send a message with a real or placeholder key configured.

## Screenshots

For conversation states, add a scripted fake provider behind the existing `driver` cargo feature of
`app-desktop` only (see `driver_storage.rs`, and the fake providers the window tests use through
`AgentProviderOverride`). It reads its script from an environment variable and opens no connection.
Release builds must not contain it. Then compare each state with its prototype screenshot, in dark
and light (switch with the app's own theme control in the sidebar).

Driver use: build with `cargo build -p app-desktop --features driver -j 4`, start with the lead's
`app.sh` in the scratchpad (it sets an isolated HOME; `KEYS=<provider ids>` marks providers ready),
send commands with `python3 drive.py '<command>' ...`, and end with `quit`. Use the mission in
`ws2/`. Save shots in `shots/app/` with prefix `e-`.

## Files you may edit

`crates/ui/src/components/` agent, approval, composer, menu, thinking, tool call, plan and question
files and `mod.rs`; `crates/ui/src/{kit,icons,tokens,lib}.rs`; `crates/ui/tests/`;
`assets/icons/`; `crates/app-desktop/src/` (`shell*.rs`, `panels/agent_panel.rs`, `agent_*`,
`mcp_approval.rs`, `driver_*.rs`, `main.rs`, and their tests). Not `Cargo.toml`, `Cargo.lock`,
`docs/`.

## Allowed commands and checks

cargo (fmt, build, clippy, test for `ui` and `app-desktop` only, `-j 4`, one at a time), python3 for
`drive.py`, `sh scripts/lint-text`, read-only git, search. No git writes.

## Done when

- Each element above matches its screenshot, or the report names the difference and why.
- fmt, clippy `--all-targets -- -D warnings` (with and without the `driver` feature) and the tests
  of the changed code pass.
- No file over 500 lines and no function over 60 (see `docs/code-standards.md`).

End with the report format of `AGENTS.md`, plus a table: prototype element, app file, result.
