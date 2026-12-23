# Questions for the owner

Things only the owner can decide or do. Work carries on around them. Answer in any order; each row says what happens until then.

## Decisions

| # | Question | What happens until you answer |
| --- | --- | --- |
| A1 | Open a pull request and merge `feat/p1-actions-agent-run-wiring` into `main`? CI runs only on pull requests and on `main`, so pushes to this branch are not checked there (the full CI checks passed once on `5f6bc5a`, through a release dry run). | Progress is pushed to the branch. No pull request, no merge. |
| A2 | Add a small lock script (`scripts/one-at-a-time`) and a rule in `AGENTS.md`, so two workers can never build or test at once? Today only the briefs forbid it. | The briefs forbid it; nothing enforces it. |
| Q1 | Product name? `gmat-rebuild` is a working name. | The working name stays. |
| Q7 | Must the agent evaluation pass on every provider, or only the default model (proposed)? | Only the default model is planned. |
| Q9 | Does the agent get a shell tool in v1? It would be classed `external` and always ask. | No shell tool is built. |
| Q10 | Which address should security reports go to? | No contact is published. |
| Q15 | Does optimal control (P6) block v1.0 if it is not proven when everything else passes? | P6 is planned as part of v1. |
| Q16 | Our own OpenFrames resource types (P1-13) were added so 98 samples load. Keep them? They are built. | Kept. |
| Q17 | May we install `tree-sitter-cli` 0.27 from crates.io, a build tool only, for syntax colouring in the editor? | The editor has no syntax colouring. |
| A3 | May we download IPOPT (for example `brew install ipopt`)? Optimal control (P6-01) needs it in place of the private SNOPT. | P6 does not start. |
| A4 | Some Rust crates that allow only MIT (or BSD) ship no licence file. A release must carry their text. May the release script fetch it from each crate's source repository, or should we keep copies in this repository? | The notices script stops and names them, so no release can be packaged. |
| A5 | Please confirm that GMAT's Apache 2.0 licence also covers the data files shipped with it. | The notices file lists them under it. |
| A6 | Command categories in the mission tree filter are grouped by us (Propagation, Maneuver, Targeting, Control, Assignment, Output, Other). Should they follow GMAT's own menu groups instead? | Our grouping stays. |
| A7 | "Allow edits for this session" covers everything one caller (the agent, or an outside MCP client) edits, and the list shows one row per caller. Should allowing be per action instead? | Per caller stays, as it was built. |
| A8 | May we install NumPy for the Homebrew Python (`python3.13 -m pip install numpy`, or `brew install numpy`)? The `Ex_IOD` sample needs it (it ends in a run error in the stock record too). | That sample stays failing; the other Python samples do not need it. |
| A9 | How should the add menu offer a GMAT function call (`[out] = name(args);`)? The app cannot know a function's arguments from the mission. Options: ask you to type them, read them from the function file, or leave it to the script editor (proposed). | It is added in the script editor only. |
| A10 | Should a resource field show its script name only on hover, as `ui-rules.md` says, or always beside the label, as the panel does now? | The name stays visible. |
| A11 | Typed but unapplied values are dropped when you select another resource. Should the panel ask to apply or discard them first? | It drops them, as before. |
| A12 | May the agent or an MCP client undo an edit that you made yourself? | No. They can undo only their own edits. |
| A13 | May the agent or an MCP client write `.py` files in the mission folder? The Script tab needs `.py` to open and save, and the app runs Python that a mission calls. | Only you can open and save `.py`. The agent and MCP clients cannot. |

## Things only you can do

| # | Action | Why |
| --- | --- | --- |
| O1 | Look at the app on screen (list in [progress-tracker.md](progress-tracker.md), "For the owner to check"). | Tests cannot judge look and feel. |
| O2 | Run the live AI provider tests with your keys, or say we may (costs money). | All five providers are proven only against mock servers. It is also the only check that OpenRouter and DeepSeek accept the thinking effort fields. |
| O3 | Say yes to one test that writes to the real macOS Keychain. | It is skipped today. |
| O4 | Apple Developer ID for signing and notarizing (P7-05). | Releases cannot open cleanly on another Mac without it. |
| O5 | Accept NAIF's terms for CSPICE and give us the rules text (save it as `third_party/cspice/NAIF-RULES.txt`, or say we may fetch it from NAIF's site). | It is not in the download, and a release must carry it. |

## Answered

Move a row here with the answer and date.
