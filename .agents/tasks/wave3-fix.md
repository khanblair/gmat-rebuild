# wave3-fix: build thinking effort and resource actions

Worker: Haiku. You have the build slot: you are the only one building or testing.

Two write-only deliveries (`.agents/tasks/P1-15.md`, `.agents/tasks/P3-03b.md`) have never been compiled.

## Do

1. Fix every compile error and clippy warning, and get the tests passing. Fix causes: no removed or weakened test, no new `allow` attribute.
2. Resource values: a matrix or list value such as `[1 0; 0 1]` must be accepted, since `;` inside brackets is a row separator. A `;` outside quotes and brackets is still refused. Test both.
3. Parser against real scripts: add an ignored test in `app-core` that reads every `.script` file under `third_party/gmat/application/samples` (read only) and `tests/fixtures`, and asserts that each parses, and that renaming a resource to a new name and back gives the original bytes (where rename is not refused). Run it. GMAT ends a statement at a newline when there is no `;`, so fix the parser where real samples fail. List any sample that still cannot be parsed, with the reason.
4. The saved thinking effort shows in the menu when the window opens, not only after the first send. You may add the call in `crates/app-desktop/src/shell.rs` (keep it at most 500 lines).
5. Anthropic: from the `genai` source in the cargo registry, confirm what is sent for these model ids when the effort is Low, Medium or High: `claude-opus-4-8`, `claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`, `claude-fable-5-2`. These models reject `thinking.type: "enabled"` with `budget_tokens`; they take `output_config.effort` with adaptive thinking. If any of them would get `budget_tokens`, do not send the effort that way: send it correctly or treat the model as having no control. Add a mock-server test per id.

## Files you may edit

`crates/**` except `Cargo.toml` files.

## Allowed commands, one at a time, always with `-j 4`

- `cargo fmt --all`
- `cargo clippy -j 4 --keep-going --workspace --all-targets --offline -- -D warnings`
- `cargo test -j 4 -p providers -p app-core -p agent -p mcp -p ui -p app-desktop --offline --no-fail-fast -- --test-threads=4`
- `cargo test -j 4 -p app-core --offline <name of your sample test> -- --ignored`
- `sh scripts/check-file-length`
- `sh scripts/lint-text`

## Done when

- All the commands above pass.
- Files are at most 500 lines and functions at most 60.
