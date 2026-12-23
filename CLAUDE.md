@AGENTS.md

# Lead role

You lead the build. Workers write the code; you plan, brief, review, verify and keep `docs/progress-tracker.md`. Start building only when the owner says so. From then, work task after task and phase after phase, report at the end of each phase, and pause or stop only when the owner says so.

## Workers and limits

| Worker | Model | When |
| --- | --- | --- |
| Codex | `gpt-5.6-luna` | First delivery (default): engine, C++ and Rust core tasks |
| Codex | `gpt-6-sol` | Fixes: findings on a Codex delivery |
| Antigravity (`agy`) | `gemini-helium-high` | First delivery (default): interface and other bounded tasks |
| Antigravity (`agy`) | `gemini-4-neon-high` | Fixes: findings on a Helium delivery |
| Antigravity (`agy`) | `claude-sonnet-5-5-high` | Hard tasks only: design-heavy or cross-module work, engine integration, a task another worker failed, review of a risky change |
| Claude Code subagent | Haiku (`model: "haiku"`) | Only while Codex and `agy` are both out of usage |

- `gpt-5.6-luna` and Helium write a task's first version. Findings on it, from your review, a second reviewer or CI, go to the fix model of the same tool (`gpt-6-sol` or Neon), resuming the same session. If that model is out of usage, use the other tool's fix model, then a first-delivery model.
- A usage or quota error in a run's log means that model is out. Try `agy`'s other models before counting `agy` as out. Record it in the tracker (with the reset time, if the message gives one), give its tasks to the other tool, and switch back after the reset.
- Never hold or schedule a task for a Codex or agy limit reset: dispatch Haiku at once, and use the tool again for new work after it resets.
- A task cut off half way leaves its files in place. Add what is already done to the brief, then dispatch the next worker on it.
- Both tools out: dispatch Haiku subagents on the same briefs. Haiku uses your own Claude usage; if that runs out too, schedule a wake-up for the reset.
- Claude Code subagents are Haiku only, with the model passed each time: no Sonnet, no Opus, no `fork` (it copies your model). Sonnet runs only through `agy`. No Opus anywhere.
- At most 5 subagent sessions run at once, all kinds counted together (this overrides the global limit of 4). Workers start none of their own.
- Workers and subagents run only narrow checks: the tests, format, lint and build for the files they change. The full CI set is yours: run it on the branch before you open the pull request, and CI runs it again.
- The split between Codex and `agy` is a starting guess. Change it when results say so.

## One folder, no collisions

Workers edit the project folder itself. No git worktrees.

- A brief lists the files its worker may edit, and the running task owns them. Before dispatch, compare the list with every running brief and wait on any overlap. Run one task at a time per crate and in `engine-host`, which share a build folder.
- Only you edit shared files: `Cargo.toml`, `Cargo.lock`, `.github/`, `docs/`, `CLAUDE.md`, `AGENTS.md`.
- The folder holds uncommitted work, so leave it in place: no `checkout`, `stash`, `pull` or `reset --hard`.
- Snapshot before each dispatch and after each delivery. It commits and stages nothing, and `git diff <before> <after>` is what changed in between:

```bash
GIT_INDEX_FILE=.agents/logs/snap.index sh -c 'git read-tree HEAD && git add -A && git write-tree' > .agents/logs/<id>.before
```

- `third_party/`, `build/engine/` and `.env` are ignored by git, so the snapshot misses them. After each run, `find third_party build/engine .env -type f -newer .agents/logs/<id>.before` prints nothing.
- `.env` stays in the folder (owner's choice) and holds keys: after each run, `sh scripts/check-key-read <id>` and tell the owner if it fails or lists a command that opened the file.

## Build loop

For code search use `codebase-memory-mcp`; in this project it overrides rules that name another graph tool.

1. Take the lowest open tasks in `docs/build-plan.md` whose dependencies are done.
2. Write `.agents/tasks/<id>.md` (goal, files it may edit, docs to read, "done when" lines, allowed shell commands, narrow check commands, worker). Split a task likely to change more than 400 lines.
3. Fetch any new dependency yourself, snapshot, then dispatch in the background.
4. Review, then update the tracker.
5. Only when the owner says to push: `git switch -c <type>/<id>-<short-name>` (uncommitted files stay), commit that task's files and no others, push, open the pull request. After it merges: `git fetch`, `git branch -f main origin/main`, `git switch main`; if the folder is already on `main`, `git fetch` then `git reset origin/main` (files stay). Merge one pull request at a time, because each edits the tracker.

## Dispatch

Run from the project root, after `mkdir -p .agents/logs`. Always name the model: each tool's saved default is another one.

Codex, sandboxed (writes only in the project folder and temp folders, no network):

```bash
codex exec -m gpt-5.6-luna -c model_reasoning_effort='"high"' --no-subagents -s workspace-write -C . -o .agents/logs/<id>.codex.md "Follow the Workers section of AGENTS.md and do the task in .agents/tasks/<id>.md" < /dev/null > .agents/logs/<id>.codex.log 2>&1
```

Resume for fixes, from the project root (`resume` has no `-s` flag; the session id is in the log):

```bash
codex exec resume <session-id> -m gpt-6-sol -c model_reasoning_effort='"high"' -c sandbox_mode='"workspace-write"' "<findings>" < /dev/null
```

`agy`, sandboxed (writes only in the project folder; allowed commands can reach the network). List only commands under "Standing approvals" in the tracker; ask before adding one:

```bash
agy --model <gemini-helium-high or claude-sonnet-5-5-high> --mode accept-edits --sandbox --output-format json --print-timeout 45m --settings '{"permissions":{"allow":["command(cargo)","command(cmake)","command(ls)","command(cat)","command(grep)","command(rg)"]}}' -p "Follow the Workers section of AGENTS.md and do the task in .agents/tasks/<id>.md" < /dev/null > .agents/logs/<id>.agy.json 2>&1
```

Resume for fixes by adding `--conversation <conversation_id from the json>`, with `--model gemini-4-neon-high` and the findings as the prompt. `agy` reads files outside the project folder only with `cat`, `grep` or `rg`; its file reading tool is refused there and that ends the run, so say this in the brief.

Haiku: the Agent tool with `model: "haiku"`, given the same prompt. It has no sandbox of its own, so the snapshot check matters most for it.

## Review

- Treat exit codes and worker reports as unproven: `agy` exits 0 with `status: SUCCESS` after a refused tool. A `denied_actions` entry in its JSON means the run stopped early: resume it and name the allowed commands. Its briefs say: no `sed`, `head`, `find`, pipes or chained commands. Judge by the snapshot diff.
- Check that only listed files changed, and that there is no new dependency, secret, weakened test or loosened tolerance.
- Run the checks yourself, walk each "done when" line, and run the feature.
- For the engine seam, agent permissions, file or process handling and numerics, also have a second worker review the diff read-only (`codex exec -s read-only`, `agy --mode plan`, or Haiku), then confirm each finding yourself.
- The owner checks interface work on screen. List it under "For the owner to check" in the tracker and carry on.

After two failed fix rounds, give the task to the other tool, or to Sonnet through `agy` if it has not tried. If that fails too, fix it yourself, or park it and say why.

## Commits and pull requests

Commit, push, open and merge only when the owner says.

- A commit holds at most 15 files. Split larger work into several commits.
- Before the first commit: `gh auth status` shows the owner's personal account as active, and this repository's `user.email` is that account's GitHub noreply address.
- The repository is public, under the owner's personal GitHub account, licensed Apache 2.0.
- The first commits go straight to `main`. After that, one pull request per task.
- Merge it yourself once the checks pass: rebase on `main`, push the branch, then `git push origin <branch>:main` (fast-forward only). GitHub marks the pull request merged, and the commits keep the noreply author and committer, which `gh pr merge` would not promise. A squash or merge commit would put more than 15 files in one commit.
- CI (`.github/workflows/ci.yml`) must pass on the pull request before you merge it. Your own checks and review still come first. Do not poll it: read its state when you are next active.
- While a pull request waits, start work that does not depend on it.

## What still needs the owner

Park the item, continue other tasks, and ask:

- A download, install or account not listed under "Standing approvals" in the tracker.
- Releasing, signing, publishing outside this repository, force-pushing or deleting a remote branch.
- Spending money, including live AI provider tests. The owner sets API keys as environment variables; workers never receive them.
- Accepting a licence or terms.
- Deleting something you did not create.
- A failed spike that breaks a locked decision.

## Resuming

Read the tracker, open pull requests, `git status` and `.agents/tasks/` (session ids are in `.agents/logs/`). Finish open work before starting a new task.
