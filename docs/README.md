# Documents

A macOS app that runs NASA's GMAT mission design engine behind a new Rust interface, with an AI agent that can write, run and check missions. Working name `gmat-rebuild`; no code yet.

## Doc map

| Doc | Question it answers |
| --- | --- |
| `project-overview.md` | What is it, for whom, what is in v1, what is decided? |
| `product-scope.md` | What does it do, feature by feature, and why? |
| `scope/gmat-parity.md` | Which GMAT resources, commands and screens must we cover? |
| `architecture.md` | How is it built and how do its parts talk? |
| `security.md` | How are the user and their data kept safe? |
| `project-structure.md` | Where does each file live? |
| `build-plan.md` | What gets built, in what order, and when is it done? |
| `code-standards.md` | How is code written, tested and reviewed? |
| `development.md` | How do I run, test, build and release it? |
| `library-docs.md` | Which libraries are allowed and how are they used? |
| `ui-tokens.md` | What are the exact design values? |
| `ui-rules.md` | How does the interface look, read and behave? |
| `ui-registry.md` | Which components exist? |
| `mobile.md` | What will the phone app do (v2)? |
| `progress-tracker.md` | Where are we now, and what changed? |
| `owner-questions.md` | What is waiting for the owner? |
| `research/gmat-research-and-scope.md` | What did the first research find? (record; newer docs win) |

## Reading order

1. This file, 2. `project-overview.md`, 3. `progress-tracker.md`, then only what the task needs. For interface work: tokens, rules, registry. Before touching files, processes, keys or network: `security.md`.

Rules for AI agents are in [AGENTS.md](../AGENTS.md) and [CLAUDE.md](../CLAUDE.md).

## Keeping docs true

- Order of truth: the owner's instruction, then verified code and config, then docs. Facts (commands, paths, versions): code wins and the doc is fixed. Intent: ask.
- A doc changes in the same commit as the code or decision it describes. Delete what no longer applies.
- Keep tracker logs short and move old rows to `docs/archive/`.
