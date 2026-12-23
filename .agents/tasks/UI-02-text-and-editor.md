# UI-02: line breaks, chat wrap, editor height

Worker: Claude Code subagent (Haiku). Follow the Workers section of `AGENTS.md`.

## Goal

Messages and chat show real line breaks and wrap at the panel width. The script editor fills its pane.

## Faults and causes

1. `escape_visible_text` turns `\n` into the two characters `\n`, so messages and chat show it and warn "Control and direction characters are escaped".
2. Chat text is pre-split every 28 columns (`AGENT_TEXT_WRAP_COLS`), mid-word.
3. `Editor::new(..)` in `script_editor.rs` is given no height, so it takes a few rows of its stretched wrapper.

## Files you may edit

- `crates/ui/src/components/safe_text.rs`
- `crates/ui/src/components/message_model.rs`, `message_rows.rs`, `message_list.rs`
- `crates/ui/src/components/agent_panel.rs`, `agent_panel_rows.rs`, `thinking_row.rs`, `mod.rs`
- `crates/ui/src/components/script_editor.rs`
- Tests: `crates/app-desktop/src/messages_tests.rs`, `agent_panel_conv_tests.rs`, `script_pane_tests.rs`, or a new test file under `crates/app-desktop/src/` plus its `mod` line in `main.rs` or `lib.rs`

## Do

1. **Do not change `escape_visible_text`** or `wrap_text_columns`. Approvals, tool arguments, questions, diffs and names rely on a visible `\n`.
2. In `safe_text.rs` add `pub fn escape_layout_text(input: &str) -> EscapedText`: CRLF becomes LF; LF is kept; a tab becomes four spaces; none of those three sets `had_escaped`. Everything else, including a lone `\r`, is escaped exactly as `escape_visible_text` does.
3. In `safe_text.rs` add `pub fn layout_rows(text: &str, max_cols: usize) -> Vec<String>`: drop trailing newlines, split on `\n`, wrap each line at spaces by display columns (the space stays at the end of its row), break a word only when it is longer than a row. No other character is lost: the rows joined equal the input without its newlines. Empty input gives one empty row.
4. Messages: `message_model.rs` uses `escape_layout_text` for the message body only (mission name and start time stay as they are). `wrapped_line_count` and `render_message_row_content` both use `layout_rows`, so the row height matches what is drawn.
5. Chat: user text, agent text, thinking text and end-line detail use `escape_layout_text` and are drawn as one text element that wraps at the panel width (GPUI draws `\n` and breaks at words). Your own message bubble shows real line breaks too. Remove `AGENT_TEXT_WRAP_COLS`, `escape_and_wrap` and the `wrapped_lines` fields.
6. Editor: give `Editor::new(..)` the full height of its wrapper (`Editor` has `.h(..)`).

## Tests to write first (each must fail before the change)

- `safe_text`: `escape_layout_text("a\r\nb\tc")` is `"a\nb    c"` with `had_escaped` false; `"a\rb"` and `"x\u{202E}y"` stay escaped with `had_escaped` true.
- `safe_text`: `layout_rows` keeps every character, breaks `"alpha beta gamma"` at 11 columns into `["alpha beta ", "gamma"]`, and drops a trailing newline.
- Messages: a message ending in `\n` gives a one-line row and no escaped notice.
- Chat: a long unbroken token at panel widths 320 and 560 stays inside the panel bounds.
- Chat: deltas `"a\r"` then `"\nb"` end as `a`, line break, `b` with nothing escaped.
- Editor: with a mission open in a 1280 x 800 window, the editor element itself is at least half as tall as the work area. Measure the editor, not its wrapper.

## Done when

- No literal `\n` in messages or chat text, and no false warning.
- Chat wraps at words to the panel width.
- The editor fills its pane.
- The existing tests pass unchanged, except ones that asserted the old wrapping of chat or messages.

## Commands you may run

`ls`, `cat`, `grep`, `rg`, and these checks, one at a time (never two at once):

```bash
cargo fmt -p ui -p app-desktop -- --check
cargo clippy --offline -p ui -p app-desktop --all-targets -- -D warnings
cargo test --offline -p ui
cargo test --offline -p app-desktop
sh scripts/check-file-length
```

No pipes, no `cd`, no `sed`, `find` or `head`. Do not open `.env`. Leave git, `third_party/` and `build/engine/` alone.
