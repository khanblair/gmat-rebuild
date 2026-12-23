# Questions for the owner

Things only the owner can decide or do. Work carries on around them. Answer in any order; each row says what happens until then.

## Decisions

| # | Question | Until answered |
| --- | --- | --- |
| Q18 | All nine optimal control samples take their engine thrust from NASA's `EMTGSpacecraft`, whose code is not in the GMAT source. Write our own model that reads the same spacecraft files, or fetch NASA's EMTG source (NASA Open Source Agreement) and build from it? | P6 builds the optimizer and the parts that do not need it. |

## Things only you can do

| # | Action | Why |
| --- | --- | --- |
| O1 | Look at the app on screen (list in [progress-tracker.md](progress-tracker.md), "For the owner to check"). | Tests cannot judge look and feel. |
| O6 | Create the update signing key with the command you will be given, and save it as a GitHub secret. Needed when the updater (P7-10) is ready to release. | The app must prove that an update is ours. |
| O7 | Before the first release, set the feedback address as a repository variable (command given with P7-11). | The address is not written into tracked files. |

## Answered

All on 2026-12-23.

| # | Question | Answer |
| --- | --- | --- |
| A1 | Open a pull request and merge now? | No. Commit on the Mac only; push when v1 is complete and tested, or when the owner says. |
| A2 | Lock script so builds and tests never run at once? | Add it (P0-17). |
| A3, Q15 | Install IPOPT; does optimal control block v1.0? | Install it. v1.0 waits for optimal control. |
| A4 | Licence texts for crates that ship none? | Keep copies in this repository. |
| A5 | Licence of GMAT's data files? | Ship no GMAT data. The app finds the user's own GMAT R2026a, or asks for its folder; other versions are refused (P7-09). |
| A6 | Mission tree categories? | Follow GMAT's groups (P4-06). |
| A7 | Should "Allow edits for this session" be per action? | Keep it per caller. |
| A8 | Install NumPy? | Install it. |
| A9 | How to add a GMAT function call? | The owner left the choice to us: read the function file's first line, fields editable (P4-07). |
| A10 | Script names of fields: always or on hover? | Both: a setting (P3-05). |
| A11 | Unapplied values when another resource is selected? | Ask first (P3-05). |
| A12 | May the agent undo the owner's edits? | Yes, after asking each time (P1-21). |
| A13 | May the agent write `.py` files? | Yes, asking every time (P1-20). |
| Q1 | Product name? | Periapsis. The repository keeps its name (P7-12). |
| Q7 | Which providers must pass the agent evaluation? | For v1: OpenRouter and DeepSeek. |
| Q9 | A shell tool for the agent? | Yes, under the permission modes. Add a bypass mode, remembered after a restart (P1-18, P1-19). |
| Q10 | Security contact? | GitHub private vulnerability reporting, turned on. Also feedback inside the app, sent by email (P7-11). |
| Q16 | Keep our own OpenFrames types? | Keep them. |
| Q17 | Install `tree-sitter-cli` 0.27? | Yes. |
| Q11 | Minimum macOS version? | 14.5, the proposed value (not asked). |
| Updater | Is there an update check? | Not yet. Build it: automatic (can be turned off) and manual, Restart to update, signing key kept as a GitHub secret (P7-10). |
| O2 | Live provider tests? | Allowed for OpenRouter and DeepSeek, at most 2 US dollars in total, free models first. |
| O3 | One test that writes to the real Keychain? | Allowed. |
| O4 | Apple Developer ID? | None. Releases are unsigned (P7-05). |
| O5 | Accept NAIF's terms for CSPICE? | Accepted. Text saved as `third_party/cspice/NAIF-RULES.txt`. |
