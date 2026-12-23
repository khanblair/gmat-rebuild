# Interface redesign: design

Date: 2026-12-23. Status: waiting for the owner's approval. Nothing here is built yet.

## Why

The owner's review of the running app: it looks generic, it is cluttered, it is unclear what to do, the layout feels wrong, and the agent chat and its controls do not feel like Claude or Codex.

The review captured the app's own window at 960, 1280 and wider, light and dark. The colors and type sizes in `docs/ui-tokens.md` are sound. The fault is how the parts are put together.

## Decided by the owner

| Question | Decision |
| --- | --- |
| Direction | A native Mac tool: one quiet toolbar, a sidebar, work in the middle |
| How far | Move, merge and remove parts when there is a clear reason |
| Benchmark | A local mock, `Periapsis.html` (not tracked). Borrow ideas; it is not a copy target |
| Chat box | Claude and Codex style: one rounded box with the pickers and Send inside |
| Corners | Softer: 6 px controls, 10 px cards, 14 px chat box |
| Sidebar | One outline with foldable sections, not tabs |
| Fonts | Ship IBM Plex Sans (400, 500, 600) and IBM Plex Mono (400, 500) inside the app |

## Goals

- Each part has one job and a reason to be where it is.
- A newcomer sees what to do next: open a mission, run it, read the result.
- The script, the mission list and the results get the space.
- The chat reads like a chat.
- It works from 960 x 640 to wide windows, light and dark.

## Not in scope

New features (rating, sharing or branching a chat; suggested prompts), engine changes, changes to what the agent may do, and changes to existing shortcuts. An action keeps working the same way; only where you find it changes.

## Must not happen

- An action loses its last way to be reached.
- An approval shows less than it does today.
- A test is deleted or loosened because a control moved. The test moves with the control.

## Constraints

- `gpui-kit` 1.1.0 and its components. No new crate.
- Files at most 500 lines, functions at most 60 lines and 5 arguments.
- Text from the engine, files and the model stays escaped for control and direction characters.
- Fonts are embedded in the binary. The interface loads nothing from the network.
- Chat and formatted text use the toolkit's own `Message`, `Bubble`, `Marker` and `TextView` (under `gpui_kit::component`).

## Approaches considered

1. **Restyle only.** New corners and spacing, same layout. Cheapest. Rejected: the sidebar stays too short to show the mission and the three levels of tabs stay.
2. **Rearrange into a native Mac tool.** Chosen.
3. **Copy the mock exactly.** Rejected: the mock has no menu bar and no file list, shows the resource form only as a fragment, and the owner chose other corners and another chat box.

## Window layout

```
+--------------------------------------------------------------------------+
| o o o  [new][open][save] | [> Run][||][#]   Name.script   ok Run 7  [ ][ ]|  toolbar 44
+----------------+-------------------------------------+-------------------+
| [search]       | [Name.script x][TOI x][Orbit x]     | Agent           x |
| v RESOURCES  + |-------------------------------------|-------------------|
|   Sat   Spacec.|                                     |        [your text]|
| v MISSION    + |   document: script, form,           | ok Read script    |
|   Target DC    |   summary, plot or report           | answer text       |
| v OUTPUT       |                                     | [approval card]   |
|   ok Run 7     |-------------------------------------| +---------------+ |
| > FILES        | Messages  Run 7        0 err 0 warn | | Ask...        | |
|                | 19:12:05  ok Run finished           | | Ask v  Model ^| |
+----------------+-------------------------------------+-------------------+
| In sync                                              GMAT R2026a, arm64  |  status 24
+--------------------------------------------------------------------------+
```

## Each part: today, why, and what changes

### Toolbar and menu bar

| Today | Why it looks that way | Problem | Becomes |
| --- | --- | --- | --- |
| New, Open, Recent, Save, "Open help", Run, Pause, Stop, all with text | One row of labelled buttons; help added next to the work actions | Eight equal buttons, so Run does not lead | Icon buttons New, Open (recent missions in its menu), Save; divider; Run as the only filled button, with its word; Pause and Stop as icons |
| File name and run status at the far right | Added after the buttons | The most important state is easy to miss | File name and folder in the middle; run result at the right: icon, word, run number, duration |
| Three panel toggles | Each panel can hide | Fine | Keep as small icon buttons at the far right |
| No macOS menu bar; no Cmd+N, no Cmd+comma | `set_menus` is never called | Actions cannot be found the Mac way | Menus: app, File, Edit, View, Mission, Agent, Window, Help. Every toolbar and removed button is a menu item. Add Cmd+N (new), Cmd+S (save), Cmd+comma (settings) |

Every icon button has a tooltip with its shortcut and an accessibility label.

### Sidebar

| Today | Why | Problem | Becomes |
| --- | --- | --- | --- |
| Four stacked resizable panels: Resources, Mission, Files, Output | A vertical split with four children | The fixed parts are taller than each slot. The mission tree has 0 px height, resources show two rows | One outline with four foldable sections: Resources, Mission sequence, Output, Files. Files starts folded. A section is as tall as its content; when they do not all fit, each scrolls on its own, so long lists stay virtual, and the outline scrolls only if that is not enough |
| Each panel: title, "Open help", search, filters, rows of buttons | Each panel was built to stand alone | Most of the sidebar is controls, not content | One search field at the top that filters all sections. Each section header has its name and, where it applies, a "+" button |
| Add, Clone, Rename, Delete, Append, Insert, Summary as buttons | Buttons for every action | Greyed rows of text take the space | Context menu on each row, the Edit menu, and keys (Return renames, Delete deletes, with the confirmation used today) |
| Add resource opens a cloud of 20+ chips | Choices drawn inline | Cut off and hard to scan | The "+" opens a menu grouped by type |
| "All / Physics" filter and a command summary box inside the panel | Squeezed into the panel | Unreadable at this size | Filter moves to the Mission header menu. Summary opens as a tab |
| Clicking a resource only selects it; the form is behind the "Resource" tab | Selection and the form tab are separate | Looks as if nothing happened | One click opens the resource as a tab |

Rows are 24 px: icon, name, and the type or time at the right in the muted color. Times are local (`19:12`), not UTC with milliseconds. A run lists its reports and plots; engine log files sit under one folded "Logs" row.

### Work area

| Today | Why | Problem | Becomes |
| --- | --- | --- | --- |
| Tabs Script, Resource, Plot, Report, then a second row of file tabs, then panel headers when wide | Tabs by kind of view | Two or three rows of navigation, and the user must know which kind to pick | One row of document tabs. Each open script, resource form, command summary, plot and report is a tab with a close button |
| Script and plot side by side from 1600 px | Wide tier | Useful | Keep: from 1600 px two tab groups, scripts and forms left, results right. Below that, one group. The drawing above shows 1280 px |
| Script editor shows two lines, empty space below | The `Editor` is given no height, so it takes only a few rows of its stretched wrapper | The main thing cannot be read | Editor fills the tab |
| "Show changes", a large "In sync" row and 11 shortcut buttons above the editor | Every editor command drawn as a button | A wall of buttons | Nothing above the text. Commands live in the Edit menu, the context menu and their shortcuts. Sync state goes to the status bar. A one-line bar appears only when a choice is needed (file changed on disk) |
| Resource form: title, "No changes", "Open help", chips for Date format | Generic form drawn top down | Ten chips for one value | Grouped fields, label column and value column, units after the value. More than three choices use a pop-up button. Apply and Revert appear only after a change. "Show script" in a header menu. Errors show under their field |
| Empty views named after components ("Report viewer") | Placeholder takes the component's name | Says nothing to do | Name the next step and offer it: nothing open gives Open and New; no runs gives Run |

### Messages

| Today | Why | Problem | Becomes |
| --- | --- | --- | --- |
| Literal `\n` on every line and a warning "Control and direction characters are escaped" | `escape_visible_text` escapes newlines | Looks broken; the warning is false | Newlines and tabs are kept as layout. Control and direction characters stay escaped |
| "Info" word column, UTC header, filter chips, "Open help" | Generic table | Loose and noisy | Header: "Messages", run number, error and warning counts, a segmented filter. Rows: local time, severity icon, text, 20 px high. Solver progress line above the rows, as today |

### Agent panel

| Today | Why | Problem | Becomes |
| --- | --- | --- | --- |
| Header: mode, thinking, "Open help", settings, close | Controls collected in the header | Crowded, and far from where you type | Header: "Agent" and close |
| A permanent "Idle" bar | State bar always drawn | Says nothing | No bar. While running, a spinner line "Working" at the end of the conversation |
| Every message in a bordered box labelled "You" or "Agent" | One box style for all rows | Reads as a log, not a chat | Your message: right-aligned bubble, muted background, at most 85% wide. Agent answer: plain text, no box, no label. Accessibility labels keep "You" and "Agent" |
| Text breaks every 28 characters, mid-word | `AGENT_TEXT_WRAP_COLS = 28` breaks by character count | Unreadable at any width | Text wraps at the panel width, at spaces |
| No formatting | Text drawn as raw lines | Lists and code are unreadable | Formatted text for agent answers only (rules below) |
| Tool calls, plan, approval, question, end lines | Boxes of similar weight | Nothing stands out | Tool calls: one line each (icon, name and target, result), grouped in one bordered list, expandable. Thinking: one folded line. Approval: category line, title, who asked, what happens, the diff, then Allow (filled), Refuse, "Allow edits for this session"; an external action uses the warning color and "Allow once". Question: the choices stacked, then free text. Plan: numbered steps, "Approve plan", "Keep planning". End of turn: one line with icon, word and cause |
| "Saved rules" full-width button above the input | Permissions added late | Sits in the reading path | Moves to Settings, Permissions. The mode menu links to it |
| Session allowances listed in the panel | Listed as rows | Takes space, but must stay visible | A small "2 allowed" button beside the mode button when any exist; it opens the list with Remove |
| Composer: bordered textarea, then a "Send" text button | Two separate controls | Not a chat box | One rounded box (14 px): text without its own border, growing from 1 to 8 lines; bottom row: mode, model, effort, then a round Send button that becomes Stop while running. Return sends, Shift+Return adds a line |
| "Model: None" in the status bar is fixed text | Never wired | False | The model button shows the selected provider's model. Its menu lists providers that have a key, plus "Provider settings" |
| Empty state "Agent panel" | Placeholder named after the component | No next step | With no key: "Connect a provider" button. With a key: "Ask about this mission" and one line on what the agent can do |
| Bypass warning and broken rules file warning | Safety notices | Needed | Stay, as one line above the chat box |

Token use moves to the foot of the model menu. New rows follow the newest text unless you scrolled up; "Jump to latest" stays.

**Formatted text rules.** It applies to agent answers only. Your messages, tool arguments and approval contents stay literal and escaped.

- The toolkit's markdown view draws it (headings, bold, lists, code, quotes, links, tables). No parser is written here.
- No image in markdown or inline HTML is ever fetched: the image resolver never returns the address. It shows nothing, or its alternative text.
- A link click shows the full address and asks before opening. Only `http` and `https` open.
- Control and direction characters are escaped before formatting.

### Status bar

| Today | Problem | Becomes |
| --- | --- | --- |
| Notice, "Mode: Ask", "Model: None", "Engine: GMAT R2026a", "Regular" | "Regular" is a developer word; mode and model repeat or are false | Left: sync state, then real problems only. "Mode: Bypass" in the warning color when Bypass is on. Right: "GMAT R2026a" and the processor type (arm64 or x86_64) |

### Settings and help

| Today | Why | Problem | Becomes |
| --- | --- | --- | --- |
| "Field script names" buttons float outside the settings dialog | They sit in a frame above the dialog's own surface | Broken | One Settings dialog (Cmd+comma) with sections General (field script names: Always or On hover), Providers and Permissions |
| "Open help" text button on eight panels | Help added per panel | Noise | Removed. F1 and the Help menu open the page that the focused part's button opens today, else the index. No new pages. Today F1 always opens the index |

### Small windows (960 to 1099 px)

The sidebar stays and can be hidden. The agent panel opens over the work area from a visible toolbar button. Messages can be folded. Nothing disappears without a control that brings it back.

## Exact values

| Item | Value |
| --- | --- |
| UI font | IBM Plex Sans: body 13/20, dense rows 12/16, labels 11/16, titles 15/20 |
| Mono font | IBM Plex Mono for code, numbers and times; tabular figures |
| Corners | controls 6, cards and menus 10, chat box and bubble 14 |
| Heights | toolbar 44, panel header 36, tabs 32, controls 28, rows 24, status 24 |
| Spacing | 4, 8, 12, 16 |
| Colors | unchanged, from `docs/ui-tokens.md` |
| Shadows | menus and popovers only: `0 6px 20px`, text color at 12% |
| Filled button | one per view or card: Run, Allow, Apply, Send |
| Bordered button | the other choice in a card or dialog |
| Icon button, no border | toolbar and headers |
| Link style | secondary permission choice |
| Red | only for delete confirmations and errors |

`ui-tokens.md` and `ui-rules.md` change with the code: corners (0, 4, 8 today), toolbar height (36 today), sidebar as tabs, and centre tabs by kind.

## Left to the builder

Icon choice from the toolkit set, menu item order, and toolkit default motion.

## Done when

- Window captures at 960 x 640, 1280 x 800 and 1600 x 1000, light and dark, of: nothing open, a mission open, a resource tab, a finished run, a run that did not converge, a chat with every kind of row, and Settings. The lead looks at every one.
- The mission sequence is visible at 960 x 640.
- The editor fills its tab.
- Chat text wraps to the panel at 320 px and at 560 px.
- No "Open help" text button is left.
- Tests show that a markdown image and an HTML image are not fetched, and that a link asks first.
- Tests, format, clippy and the file checks pass.

## Build order

One task at a time, each leaving the app working.

1. Values and fonts: tokens, theme, embedded IBM Plex with its licence text.
2. Defects that stand under any layout: newline escaping, chat wrap, editor height, Settings dialog.
3. Shared controls: button roles, panel header without help.
4. Toolbar, menu bar, status bar, context help on F1.
5. Sidebar outline and context menus.
6. Document tabs, resource form, editor without the button rows.
7. Messages.
8. Chat: conversation, then chat box and model button, then formatted text.
9. Empty states and small windows.
10. Capture pass, then `ui-rules.md`, `ui-tokens.md` and `ui-registry.md`.
