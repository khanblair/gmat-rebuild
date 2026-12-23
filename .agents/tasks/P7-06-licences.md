# P7-06 and P0-17: licence texts and the build lock

Worker: Haiku.

## Goal

1. A release must carry every licence text without network access and without `third_party/`. Keep copies in a
   new `licenses/` folder and make `scripts/notices` use them:
   - the Rust crates that ship no licence file and allow only MIT or BSD (run `rg` over `Cargo.lock` and the
     crate folders under `~/.cargo/registry/src` to list them; the script's own error names them too). Copy each
     crate's licence text from its source repository (the `repository` in its `Cargo.toml`), with `curl`. Copy the
     text exactly. If a repository has none, report the crate; never write or guess a text.
   - GMAT's `third_party/gmat/License.txt`, Xerces `LICENSE` and `NOTICE`, and
     `third_party/cspice/NAIF-RULES.txt`, copied as they are.
2. `scripts/one-at-a-time <command...>`: runs the command while holding one lock for this project, so a second
   build or test waits. Plain POSIX `sh`, works on macOS (no `flock`; use `mkdir` or `shlock`), releases the lock
   on exit and on signals, takes over a lock whose owner process is gone, passes the command's exit code through.
   Plus `scripts/test-one-at-a-time`.

## Files you may edit

- `licenses/` (new), `scripts/notices`, `scripts/test-notices`, `scripts/one-at-a-time`,
  `scripts/test-one-at-a-time`

## Done when

- `scripts/notices` needs nothing under `third_party/` and no network for these texts.
- `test-notices` covers a crate whose text comes from `licenses/`.

## Rules for this run

Do not run cargo or cmake. Commands you may run: `rg`, `ls`, `cat`, `wc -l`, `sh -n`, `cp` for the files named
above, `curl -fsSL` to `raw.githubusercontent.com`, `gitlab.com` and `codeberg.org` only, saving under
`licenses/`. No pipes or chained commands. Never pipe a download into a program. Simple English, no em-dashes or
emoji (licence texts stay exactly as published). End with the report format in AGENTS.md, and list every file
you downloaded with its address.
