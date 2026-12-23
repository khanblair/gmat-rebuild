# Fix run: review findings on the mission sequence actions

Worker: Claude Code subagent (Haiku). Project root is the folder that holds `AGENTS.md`. Read its Workers section first.

## Goal

A reviewer traced these defects in the `sequence.*` actions. The callers (an AI agent, an external MCP client) are untrusted, and so is the script file. Fix each cause and add a test that fails without the fix.

1. `set_command` (`crates/app-core/src/script_sequence_edit.rs`) can change text outside the command. With `Propagate P(Sat); EndIf;` on one line, set with `Propagate P(Sat); %` writes `Propagate P(Sat); % EndIf;`, and the `If` is never closed. With `Propagate Earth; Propagate Moon;`, set on the first with `Propagate Earth; % keep` comments out the second. Refuse new text that would change anything but the targeted statement: for example refuse a comment after the final `;` when other text follows the old statement on its line.
2. No edit re-reads its own result. Every edit (insert, set, move, remove) must parse the edited text and run `sequence()` on it, and refuse if that fails, before anything is planned for writing. This also applies the `MAX_SEQUENCE_COMMANDS` cap to the result: today repeated inserts can pass the cap and then every `sequence.*` action fails on the file.
3. Deeply nested blocks overflow the stack. `"BeginMissionSequence;\n"` followed by 150000 lines `If a;` and 150000 lines `EndIf;` is under the 2 MiB file limit, and `finish` in `script_sequence.rs` walks the tree recursively before the count check. `sequence.list` is a read action, so no approval stops it. Cap the nesting depth (64 is plenty) inside `build_tree` as frames are pushed, with a refusal that names the line. Also stop counting commands past the cap before the recursive walks. Check that nothing else (parse, list, drop) recurses deeper than the cap.
4. A lone `\r` (not followed by `\n`) counts as a line break for the lexer but not for line numbers or `str::lines`. Refuse it in new command text (`parse_snippet`). In `reindent`, treat only ASCII whitespace as blank, so a line holding a Unicode space is kept.
5. `sequence.move` with `after_line` left out moves the command to the top. Keep the behaviour; make sure the action's schema or description says so (`crates/app-core/src/action_schemas.rs` or `action_sequence.rs`).

## Files you may edit

- `crates/app-core/src/script_sequence.rs`, `script_sequence_edit.rs`, `script_sequence_tests.rs`
- `crates/app-core/src/action_sequence.rs`, `action_sequence_types.rs`, `action_schemas.rs`
- `crates/app-core/tests/actions.rs`

Do not edit `script_lex.rs` or anything in other crates. No manifest change.

## Commands allowed

`cargo fmt --all`; `cargo clippy -j 4 -p app-core --all-targets --offline -- -D warnings`; `cargo test -j 4 -p app-core --offline -- --test-threads=4`; the sample test `cargo test -j 4 -p app-core --offline sample_sequences_parse_or_are_named_in_the_report -- --ignored --nocapture`; `sh scripts/check-file-length`; `sh scripts/lint-text`; `ls`, `cat`, `grep`, `rg`. You are the only session that builds; still run one command at a time and nothing else from the workspace.

## Done when

- Each of 1 to 4 has a test that reproduces the reviewer's input and passes now.
- The nesting test uses the full 150000 depth and returns a refusal, not a crash.
- The sample test still reads 138 of 140 samples.
- Format, clippy, app-core tests, file length (500 lines per file, 60 per function, 5 arguments) and lint-text pass.

End with the report format from `AGENTS.md`.
