# Task redesign-b4-models: pick a model from a searchable list

## Goal

In Settings, Providers, the owner had to type a model identifier. With the field empty, Test sent a
request with no model and showed a raw error:

`OpenRouter: request error (status Some(400)): Web stream error for model ' (adapter:
OpenRouter)'.\nCause: HTTP error.\n... Body: {"error":{"message":"No models provided",
"code":400},"user_id":"..."}`

with literal `\n` text, words broken mid-line, and the account's user id on screen.

Now the model is picked from a searchable list that comes from the provider.

## What to build

1. `crates/providers`: list a provider's models (id and, where given, a display name) for Claude,
   OpenAI, OpenRouter, DeepSeek and Gemini.
   - Use the existing HTTP client rules (`http_client.rs`: no redirects, no proxy on loopback),
     `validate_base_url` before the key is read, a time limit, a response size cap (8 MB), and
     remove the key from every error text. A custom base URL is used the way the chat path uses it.
   - Follow pagination (Claude, Gemini), with a page cap.
   - The agent needs tool calls: for OpenRouter keep models whose `supported_parameters` has
     `tools` (public list, 489 entries today, about 1 MB, fields `data[].id`, `name`); for Gemini
     keep `generateContent` models and strip the `models/` prefix; for OpenAI drop plain
     non-chat ids (embedding, whisper, tts, dall-e, moderation, transcribe, image, audio,
     realtime).
2. Settings, Providers: the model field becomes a searchable picker (`gpui-component` 1.1.0 has
   `combobox` and `select`; follow `docs/library-docs.md`).
   - The list is fetched off the interface thread, only when the user opens the picker, and kept
     in memory until the key or base URL changes. Nothing is fetched just by opening Settings.
   - Search matches the id and the name. A typed id that is not in the list can still be used
     (custom servers).
   - States: no key yet (say "Save a key to see the models"), loading, the error with a way to
     retry, and an empty result. Stale results for another provider or key are dropped.
   - Picking a model saves it, unless a typed but unsaved key or base URL is on screen.
   - Keyboard works: open, search, arrow keys, Return, Escape (Escape closes the list, not
     Settings).
3. No model chosen:
   - Test does not send a request. It says "Choose a model, then test."
   - A saved key with no model does not show as Ready; it says that a model is needed.
   - An agent message to such a provider is not sent; the user is told to choose a model.
4. Provider errors (Settings and the chat error card) read as one plain sentence: provider, HTTP
   status, and the provider's own `error.message` when the body has one. No literal `\n`, no raw
   body, no user id. Keep the existing error kinds and retry behaviour. Text wraps at words and
   uses the width of its box.

## Files you may edit

`crates/providers/src/`, and in `crates/app-desktop/src/` the `provider_settings*`,
`shell_provider_settings.rs`, `shell_agent_panel.rs`, `agent_wiring.rs` files, in
`crates/ui/src/components/` the `provider_settings*`, `agent_*`, `model_menu.rs` files and
`mod.rs`, and the tests of all of these. Say in your report if another file must change (only the
lead edits `Cargo.toml` and `docs/`). No new dependency is expected.

## Rules

- No request to a real AI provider and no real key. Test against local listeners (see the tests in
  `http_client.rs`) and fakes.
- Files stay under the file length check (`sh scripts/check-file-length`).
- Do not delete or loosen a test.
- Run every cargo command through the shared lock:
  `lockf -k /private/tmp/claude-501/s/725873055775/scratchpad/build.lock cargo ...`
- Do not commit.

## Done when

- A test per provider parses its list format from a local server; pagination, the size cap, the
  redirect rule and key removal are tested.
- Window tests: open the picker, search, pick, saved; no key state; error and retry; Test with no
  model sends nothing.
- `cargo fmt --check`, clippy `-D warnings` for `providers`, `ui`, `app-desktop` with and without
  `--features app-desktop/driver`, their tests, `sh scripts/lint-text` and
  `sh scripts/check-file-length` pass.

Report: files changed, commands and results, each "done when" line, what you did not verify, and
the doc lines the lead should change.
