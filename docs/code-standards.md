# Code standards

Repository layout: [project-structure.md](project-structure.md). If a tool can enforce a rule, configure the tool and delete the rule from this file. No code exists yet, so the limits below are proposals until P0 turns them into checks.

## General rules

- Write the simplest code that passes the tests.
- Names match the glossary in [product-scope.md](product-scope.md). Say "action" for app operations and "command" only for GMAT commands.
- Handle an error where something can be done about it; otherwise return it with context.
- New user-facing behavior is an action in `app-core` first, then a button.
- Times are stored in UTC. Mission epochs keep their GMAT time system.
- Physical values carry units in the name or type (`altitude_km`, `dv_km_s`).

## Rust

- `rustfmt` and `clippy` with warnings as errors.
- No `unwrap` or `expect` outside tests and startup code.
- `#![forbid(unsafe_code)]` in our crates. An exception needs a written reason.
- Library crates return typed errors (`thiserror`); binaries may use `anyhow`.
- Never block the interface thread: no file, process or network work there.
- Every spawned task has an owner and a way to cancel it.

## C++ (engine host)

- The host stays thin: translate messages to GMAT calls. No app logic.
- Never edit `third_party/gmat`. Changes are patch files with a reason.
- Format with `clang-format`; compile our files with warnings as errors.
- No exception crosses the protocol loop; report it as an error message.

## TypeScript (v2 phone app)

Strict mode, no `any`, lint and type check in CI. Details when `mobile/` is created.

## Styling

Colors, sizes, radius and motion come from the theme tokens in [ui-tokens.md](ui-tokens.md). No literal color values in components.

## Testing and coverage

- Test command: `cargo test` (planned; see [development.md](development.md)).
- Coverage floor for `app-core`, `agent`, `providers` and `engine-client`: 80 percent of lines (proposed).
- A bug fix starts with a failing test.
- Numeric tolerances are set in one file. Never loosen one to make a test pass without a recorded reason.
- Provider tests use recorded replies. Live calls cost money and are run by hand.

## Security and performance

- Follow [security.md](security.md) for anything touching files, processes, keys, scripts or network.
- Never log a key, a full script or a transcript at default log level.
- Budgets are in [architecture.md](architecture.md). A change that misses one is not done.

## Git workflow

- Branches: `type/short-name`, for example `feat/run-records`.
- Commits: Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`).
- A commit holds at most 15 files. Pull requests are merged by rebase, never squashed.
- Pull requests: one topic, at most 400 changed lines where possible (proposed), checks green, docs updated in the same change.
- Never force-push a shared branch. Never commit secrets.

## Code smells

| Limit (proposed) | Value |
| --- | --- |
| Function length | 60 lines |
| File length | 500 lines |
| Parameters | 5 |
| Nesting depth | 4 |
| Cognitive complexity | 15 |

Watch for: god modules in `app-core`; logic in views; the same type defined twice across the protocol; string matching on GMAT messages where a status exists; silent `catch` or ignored `Result`; flags that switch behavior inside one function.

Tools: `clippy` lints for the limits, `cargo deny`, `clang-tidy` for the host.

Review checklist:
- Is it reachable as an action, with permission class and audit entry?
- Are failure paths tested, not only the happy path?
- Could this report success when the engine did not succeed?
- Does anything block the interface?
- Did a doc change with it?

## AI slop in code, tests and writing

| Tell | Do instead | Caught by |
| --- | --- | --- |
| Comments that restate the code | Comment only the reason | Review |
| Unused abstraction "for later" | Build what the task needs | Review, dead code lint |
| Invented API or crate | Check the docs and the registry | Build, review |
| Tests that assert the mock | Assert behavior or real values | Review |
| Tests with no failing case | Include a failure case | Review |
| Catch-all error that hides the cause | Typed error with context | Lint, review |
| Banned words and em-dashes in docs or interface text | See the writing rules | CI writing check |

## Writing and copy

Follow "Writing style rules" in [project-overview.md](project-overview.md). Code, comments, commits and docs are in simple English.
CI checks tracked text for em dashes, emoji, pictographs and the listed filler words.

## Rules for AI agents

Shared rules are in [AGENTS.md](../AGENTS.md); the lead's build loop is in [CLAUDE.md](../CLAUDE.md). In addition:

- Change only what the task needs. Report unrelated problems.
- Run format, lint and tests before saying a task is done. Quote real output when something fails.
- Add no dependency without an entry in [library-docs.md](library-docs.md).
- The lead updates [project-structure.md](project-structure.md) and [progress-tracker.md](progress-tracker.md) in the same change.
