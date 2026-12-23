# UI tokens

Proposed starting values. Once `assets/themes/app.json` exists it is the source of values, and this file keeps the reasons. Rules for using them are in [ui-rules.md](ui-rules.md).

## Design direction

A quiet engineering instrument: GMAT's familiar trees and panels, flat surfaces, thin lines, dense but readable, with color kept for state and data. It avoids purple or blue gradients, floating card grids, glass effects, heavy shadows and decorative illustration.

## Colors

"Theme key" is the GPUI Kit key the value goes into.

| Token | Theme key | Light | Dark | Use |
| --- | --- | --- | --- | --- |
| `bg` | `background` | `#FFFFFF` | `#16191D` | Editor, panels, dialogs |
| `text` | `foreground` | `#1B1F23` | `#E6E8EB` | Body text |
| `surface-side` | `sidebar.background` | `#F5F6F7` | `#1C2025` | Trees, side panels |
| `surface-muted` | `muted.background` | `#F0F2F4` | `#22272D` | Headers, inactive tabs |
| `text-muted` | `muted.foreground` | `#525B66` | `#A0AAB5` | Labels, hints, units |
| `line` | `border` | `#E3E6EA` | `#2C3238` | Decorative dividers only |
| `line-control` | `input.border` | `#868E98` | `#69737E` | Edges of inputs and controls |
| `accent` | `primary.background`, `ring`, `link`, `caret` | `#0B6B75` | `#4DB8C2` | One primary action, focus, links |
| `accent-hover` | `primary.hover.background` | `#095C65` | `#63C3CC` | Hover |
| `accent-press` | `primary.active.background` | `#084F57` | `#3AA6B0` | Pressed |
| `on-accent` | `primary.foreground` | `#FFFFFF` | `#062326` | Text on accent |
| `row-active` | `list.active.background` | `#E0F0F2` | `#1F3B40` | Selected row |
| `selection` | `selection.background` | `#C7E6EA` | `#1E4A50` | Text selection |
| `success` | `success.background` | `#256D2B` | `#6CC070` | Succeeded |
| `warning` | `warning.background` | `#8A5300` | `#E0A94A` | Not converged, timed out, needs approval |
| `danger` | `danger.background` | `#B3261E` | `#F2837B` | Errors, delete |
| `info` | `info.background` | `#2F5F96` | `#8AB4E8` | Neutral notices |
| `space` | (3D view) | `#05070A` | `#05070A` | 3D view background |
| `scrim` | `overlay` | `#1B1F2366` | `#00000099` | Behind dialogs |

Text on a filled status color uses `bg`. The theme file sets every other GPUI Kit key from these tokens: tabs, table, popover and title bar use `bg`, `surface-muted`, `text` and `line`.

The accent is a deep teal so it does not collide with success, warning or danger, or with the usual blue default.

### State colors

| State | Color | Always shown with |
| --- | --- | --- |
| `succeeded` | success | check icon and word |
| `not-converged`, `timed-out` | warning | triangle icon and word |
| `load-error`, `run-error` | danger | cross icon and word |
| `cancelled` | text-muted | stop icon and word |
| `running` | accent | spinner and word |
| Risk `external`, delete | warning, danger | icon and the action in words |

## Contrast rules

- Body text at least 4.5:1. Large text, control edges and plot lines at least 3:1.
- Computed for the pairs above: body text 5.0:1 or more on every surface, control edges 3.0:1 or more, plot lines 5.2:1 or more.
- Never carry meaning by color alone.

## Typography

IBM Plex Sans for the interface and IBM Plex Mono for script and numbers, bundled under the SIL Open Font License. Chosen for clear digits and tabular figures.

| Token | Size / line | Weight | Use |
| --- | --- | --- | --- |
| `type-label` | 11 / 16 | 500 | Column headers, units |
| `type-dense` | 12 / 16 | 400 | Trees, tables, messages |
| `type-body` | 13 / 20 | 400 | Forms, chat, dialogs |
| `type-code` | 13 / 20 mono | 400 | Editor (user adjustable) |
| `type-title` | 15 / 20 | 600 | Panel and dialog titles |
| `type-head` | 20 / 28 | 600 | Welcome and settings headings |

Numbers in tables and state views use tabular figures. Sentence case everywhere.

## Spacing and size

`space-1` to `space-7`: 2, 4, 8, 12, 16, 24, 32. Tree and table rows 24. Controls 28. Toolbar 44. Panel header 36. Tabs 32. Status bar 24. Smallest click target 24 by 24.

## Radius

`radius-0` for rows and panels, `radius` 6 for inputs and buttons, `radius.lg` 10 for cards, popovers and dialogs, 14 for the chat box and your message bubble.

## Borders and elevation

One 1 px `line` between panels. Flat by default. Two shadows only: popover (menus, completion) and dialog.

## Focus

A 2 px `accent` ring on every interactive element reached by keyboard.

## Motion

| Token | Time | Use |
| --- | --- | --- |
| `motion-fast` | 100 ms | Hover, press |
| `motion-medium` | 150 ms | Popovers |
| `motion-slow` | 200 ms | Dialogs, 3D camera moves |

Ease out, `cubic-bezier(0.2, 0, 0, 1)`. Nothing animates on keyboard actions or typing. When macOS "Reduce motion" is on, everything is instant.

## Layout sizes and window tiers

This is a desktop app, so window tiers replace phone breakpoints.

| Tier | Window width | Layout |
| --- | --- | --- |
| compact | under 1100 | One side panel at a time; agent opens over the editor |
| regular | 1100 to 1599 | Left trees, center work, agent panel |
| wide | 1600 and up | Regular plus script and plot side by side |

Smallest window 960 by 640. Left panel 260 (200 to 400). Agent panel 360 (320 to 560). Messages panel 200 high.

## Layers

Base 0, sticky headers 10, dock drag targets 20, popover 30, dialog 40, toast 50.

## Icons

Lucide, the set used by GPUI Kit's assets (confirm in P0). Sizes 14, 16, 20. One set only; no emoji. Each resource type gets one fixed icon, recorded in [ui-registry.md](ui-registry.md) when its component lands.

## Charts

| Series | Light | Dark | Marker |
| --- | --- | --- | --- |
| `chart.1` | `#00629B` | `#56B4E9` | circle |
| `chart.2` | `#B34F00` | `#E69F00` | square |
| `chart.3` | `#007A5A` | `#2FBF95` | triangle |
| `chart.4` | `#A34E7C` | `#E08BB8` | diamond |
| `chart.5` | `#806000` | `#F0E442` | cross |

Colors follow the Okabe-Ito color-blind safe family. A color set in the mission script wins over these. `chart.grid` uses `line`. Every plot has a data table view and can export its values.

## Themes

Light and dark, following macOS by default. GPUI apps use GPUI Kit's theme system rather than CSS variables: components read tokens from the theme and never check which theme is active.
