# Task: ProviderSettings screen

## Goal

A screen to choose an AI provider and model and to enter its key. Interface only: plain data types in `ui`, no `providers`, `agent` or `app-core` dependency and no Keychain. Wiring is a later task.

## Files you may edit

`crates/ui/src/**`, `crates/app-desktop/src/**`, `assets/**`. Every file 500 lines or fewer (move code out before adding to a nearly full file). No new dependencies. Other workers are editing `crates/agent`, `crates/engine-client` and `crates/app-cli`; if a build fails there, report it and leave it.

## Read

`docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/ui-registry.md` (`ProviderSettings`), `docs/security.md` (secrets and credential storage), `docs/product-scope.md` (F11), and the existing components.

## Work

- Providers: Claude, OpenAI, OpenRouter, DeepSeek, Gemini. Per provider: a key field, a model field, an optional base URL, and buttons to save, remove the key and test.
- States by name: empty, testing, ready, error. Each shows as text, never colour alone. A provider error names the provider and the cause.
- The key field is masked, is cleared once saved, and a saved key is never shown again: only that one is stored. The event that carries the key has a `Debug` that hides it, and nothing logs it.
- Open it from the agent panel header and close it with Escape. Keyboard operable throughout.
- A test-only setter drives the states. Use only made-up key values in tests.

## Done when

Tests cover: each state; save, remove and test by keyboard; the key cleared after save and absent from the rendered text and from the event's `Debug`; Escape; long error text at the minimum window width. Earlier tests pass and none is removed or weakened.

## Checks

`cargo fmt -p ui -p app-desktop -- --check`, `cargo clippy -p ui -p app-desktop --all-targets --offline -- -D warnings`, `cargo test -p ui -p app-desktop --offline`. Stay inside the sandbox. Allowed shell commands, one per call with no pipes or chaining: `cargo`, `ls`, `cat`, `grep`, `rg`. No `sed`, `head` or `find`. Your file reading tool is refused outside the project folder; use `cat` there. Never open `.env`.
