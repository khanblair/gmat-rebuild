# UI-01: fonts and design values

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`.

## Goal

The app draws with IBM Plex, uses the new corner sizes and the new heights.

Design: `docs/superpowers/specs/2026-12-23-ui-redesign-design.md`, "Exact values".

## Files you may edit

- `crates/ui/src/theme.rs`
- `crates/ui/src/tokens.rs`
- `assets/themes/app.json`
- `scripts/notices`, `scripts/test-notices`
- Test files under `crates/ui/` and `crates/app-desktop/src/` whose assertions use a value you changed

Already in place (do not edit): the five fonts in `assets/fonts/ibm-plex/` and the licence in `licenses/ibm-plex-OFL.txt`.

## Do

1. `init_theme` in `theme.rs` adds the five fonts with `cx.text_system().add_fonts(...)` and `include_bytes!`, before the theme is applied. A failure becomes a new `ThemeError` variant.
2. In `app.json`, both themes: `"font.family": "IBM Plex Sans"`, `"mono_font.family": "IBM Plex Mono"`, `"radius": 6`, `"radius.lg": 10`.
3. In `tokens.rs`: `RADIUS_CONTROL` 6, `RADIUS_OVERLAY` 10, new `RADIUS_CARD` 10, new `RADIUS_COMPOSER` 14, `TOOLBAR_HEIGHT` 44, new `PANEL_HEADER_HEIGHT` 36, new `TAB_HEIGHT` 32. Give the new constants a use or leave them documented for the next tasks without a dead-code warning.
4. In `scripts/notices`, add to `COMPONENTS`: name "IBM Plex Sans and IBM Plex Mono fonts", version "Sans 1.3.6, Mono 2.5.0", licence "OFL-1.1", text `licenses/ibm-plex-OFL.txt`. Give `test-notices` a made-up file for it, as it does for the others.
5. Add a test in `theme.rs` that both themes name the two families.

## Done when

- The fonts are embedded and loaded at start; both themes name them.
- The values above are in `tokens.rs` and `app.json`.
- No new crate. `Cargo.toml` and `Cargo.lock` unchanged.
- The checks below pass.

## Commands you may run

`ls`, `cat`, `grep`, `rg`, and these checks, one at a time (never two at once):

```bash
cargo fmt -p ui -p app-desktop -- --check
cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings
cargo test --offline -p ui
cargo test --offline -p app-desktop
sh scripts/test-notices
sh scripts/check-file-length
```

No pipes, no `cd`, no `sed`, `find` or `head`. Do not open `.env`. Leave git, `third_party/` and `build/engine/` alone.
