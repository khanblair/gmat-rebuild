# Questions for the owner

Things only the owner can decide or do. Work carries on around them. Answer in any order; each row says what happens until then.

## Decisions

| # | Question | What happens until you answer |
| --- | --- | --- |
| A1 | Open a pull request and merge `feat/p1-actions-agent-run-wiring` into `main`? CI runs only on pull requests and on `main`, so pushes to this branch are checked on this Mac only. | Progress is pushed to the branch. No pull request, no merge. |
| A2 | Add a small lock script (`scripts/one-at-a-time`) and a rule in `AGENTS.md`, so two workers can never build or test at once? Today only the briefs forbid it. | The briefs forbid it; nothing enforces it. |
| Q1 | Product name? `gmat-rebuild` is a working name. | The working name stays. |
| Q7 | Must the agent evaluation pass on every provider, or only the default model (proposed)? | Only the default model is planned. |
| Q9 | Does the agent get a shell tool in v1? It would be classed `external` and always ask. | No shell tool is built. |
| Q10 | Which address should security reports go to? | No contact is published. |
| Q15 | Does optimal control (P6) block v1.0 if it is not proven when everything else passes? | P6 is planned as part of v1. |
| Q16 | Our own OpenFrames resource types (P1-13) were added so 98 samples load. Keep them? They are built. | Kept. |
| Q17 | May we install `tree-sitter-cli` 0.27 from crates.io, a build tool only, for syntax colouring in the editor? | The editor has no syntax colouring. |

## Things only you can do

| # | Action | Why |
| --- | --- | --- |
| O1 | Look at the app on screen (list in [progress-tracker.md](progress-tracker.md), "For the owner to check"). | Tests cannot judge look and feel. |
| O2 | Run the live AI provider tests with your keys, or say we may (costs money). | All five providers are proven only against mock servers. |
| O3 | Say yes to one test that writes to the real macOS Keychain. | It is skipped today. |
| O4 | Apple Developer ID for signing and notarizing (P7-05). | Releases cannot open cleanly on another Mac without it. |

## Answered

Move a row here with the answer and date.
