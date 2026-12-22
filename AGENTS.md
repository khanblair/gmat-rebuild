# AGENTS.md

A macOS app that runs NASA's GMAT engine (its C++ code, unchanged) behind a new Rust and GPUI interface, with an AI agent that writes, runs and checks missions. `gmat-rebuild` is a working name. The project will be public.

## Read before you work

`docs/README.md` maps the docs. Open what your task needs:

- `docs/code-standards.md`: before writing code.
- `docs/development.md`: setup and check commands.
- `docs/architecture.md`: before adding a crate, crossing a process boundary or touching the engine.
- `docs/security.md`: before touching files, processes, keys, scripts, network or agent permissions.
- `docs/library-docs.md`: before using a library.
- `docs/ui-rules.md`, `docs/ui-tokens.md`, `docs/ui-registry.md`: before interface work.
- `docs/scope/gmat-parity.md`: before adding a GMAT resource, command or screen.

## Guardrails

- The reference is GMAT R2026a. A number is right when it matches stock GMAT within the set tolerance. Fix the cause of a mismatch; the tolerance changes only with a recorded reason.
- A finished run may not have converged: read solver status, because GMAT exits 0 when a targeter fails.
- NASA source in `third_party/gmat` stays unedited. An unavoidable change is a patch file in `engine-host/patches`.
- v1 opens no network port. Keys live in the macOS Keychain, never in a file or a log.
- Tracked files carry no personal names, email addresses or home folder paths.
- Say "action" for app operations. "Command" means a GMAT mission step.
- Write code, comments and docs in simple English, without em-dashes or emoji.

## Workers (you were given a task brief)

The lead plans, reviews and commits. You implement one brief. These rules override global rules that tell you to ask the user or to update the tracker.

- Edit only the files the brief lists. If another file must change, say so in your report.
- The files may hold unfinished work from an earlier worker. Continue it rather than start over.
- A run that hands you findings is a fix run: `gpt-5.6-luna` or Gemini Helium wrote the first version, `gpt-6-sol` or Gemini Neon fixes it. Fix the cause of each finding in the existing work, and say in your report which findings you could not confirm.
- Other tasks may be changing other files in this folder. If a build or test fails in a file outside your list, report it and leave it.
- Never open `.env`. Leave `third_party/` and `build/engine/` unchanged.
- Start no subagents of your own.
- Search the code with plain file search unless the brief names another tool.
- Nobody can answer you during the run. When blocked or unsure what is meant, stop and put the question in your report.
- Leave git alone (no commit, branch or push). Leave `docs/progress-tracker.md` to the lead.
- Run only the shell commands the brief allows. A refused command can end your run.
- Check only what you changed: the tests for your files, and format, lint or build for those files or that crate. Leave the full CI set (whole workspace, dependency check, every test script) to the lead. This replaces any global rule to run all of a project's checks.
- Work offline with the dependencies already in the manifests. Name a new one you need in your report, with its licence.

End with this report:

1. Files changed, one line each on why.
2. Commands run and their result, with the failing output if any.
3. Each "done when" line: met or not met.
4. Not verified.
5. Questions.
