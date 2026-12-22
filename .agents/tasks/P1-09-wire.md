# P1-09 wire the agent panel to the agent

## Goal

A user types a request in the agent panel and the real agent loop answers it, with tool calls, approvals and stop, using the provider saved in settings.

## What exists

- `crates/agent`: `run_session`, `SessionConfig`, `SessionEvent`, `SessionLink`, `StopHandle`, `ActionTools`, `ApprovalDesk`, `DEFAULT_SYSTEM_PROMPT`.
- `ActionSession` in `app-core`: `agent_handle()`, `set_mode`, `pending_requests`, `approve`, `reject`, `stop_run`.
- The panel in `crates/ui/src/components/agent_*.rs` emits `SendMessage`, `StopTurn`, `ModeChanged`, `ApprovalAction` and `ToggleToolCall`.
- Saved provider settings and the key store: `ProviderStorage` in `crates/app-desktop/src/provider_settings_store.rs`. `providers::build_provider` makes a provider.
- `agent`, `providers`, `tokio` and `futures` are dependencies of `app-desktop`.

## You may edit

- `crates/app-desktop/src/**`
- `crates/ui/src/components/agent*.rs`

## Read first

`docs/security.md` (modes, approvals, limits), `docs/architecture.md` (flow of an agent turn), `docs/code-standards.md`, `docs/ui-rules.md`.

## Done when

- Sending a message runs one agent session on the open mission with the saved, selected provider. Text streams into the panel. Each tool call shows as a row with its result or error.
- With no mission open, no provider set up or no key, the panel says what to do and nothing is sent.
- The history of earlier turns is sent with the next message. Opening another mission stops the session and clears the conversation.
- The mode menu sets the permission mode of the session, and it shows the mode in force. Only the user's menu changes it.
- A pending request shows the approval card with what will happen, its risk and, for a run, the findings of the pre-run check. A request is answered only after its approval event, and only for the request the card shows. Approve runs it off the interface thread; reject tells the agent.
- Stop ends the session, rejects its pending requests and stops the runs it started. Closing the window or quitting does the same. Nothing keeps running unseen.
- A run the agent starts appears in the run status, Messages and Output like a run the user starts, or, if that needs changes outside this list, the report says what is missing.
- One session at a time. A second send while one runs is not accepted.
- A limit or a provider error is shown in the panel, with no key in the text.
- All provider, key and action work runs off the interface thread. Events for an old session are dropped.
- Tests use a scripted provider and `MemoryKeyStore`, never the network or the Keychain, and cover: a text answer, a tool call, approve, reject, stop with a pending request, mission switch, the no-provider message, and the mode change. Window tests that use threads call `cx.executor().allow_parking()` and must pass every time.

## Rules

- Follow the Workers section of `AGENTS.md`. Keep every file at 500 lines or fewer (`shell.rs` is at about 483, so put new code in new files).
- No edits to any `Cargo.toml`, `Cargo.lock`, `docs/` or `.github/`. Do not edit other crates. If an API is missing in `agent` or `app-core`, say so in the report instead of working around a permission rule.
- Shell: only `cargo`, `ls`, `cat`, `grep`, `rg`, one command per call, no pipes, no chaining, no redirects or heredocs. Write files only with the Write and Edit tools.
- Never read a terminal or the screen. Never open `.env`. Do not weaken or delete tests. Do not run ignored tests.
- Another worker is adding plot data methods to `app-core`. If it fails to build, wait and try again, then report it.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. Run the new window tests five times in a row.
