# P7-14b: GitHub Pages site

Worker: Haiku.

## Goal

A one-page static site for Periapsis with a working download section, deployed by GitHub Actions.

## Files you may edit

- `site/index.html`, `site/styles.css`, `site/main.js` (new)
- `scripts/build-site` (new)
- `.github/workflows/pages.yml` (new)

Other workers are editing `scripts/bundle`, `scripts/make-app-bundle`, `assets/brand` and `crates/app-desktop` at the same time. Leave those alone. Plain HTML, CSS and JavaScript only: no framework, no build tool, no external font, script or image host.

## Build script and workflow

`sh scripts/build-site <out-dir>` (POSIX sh, `set -eu`, refuses an out-dir that exists):

- copies `site/.` into the out-dir
- copies `assets/fonts/ibm-plex/*.ttf` to `<out>/fonts/` and `licenses/ibm-plex-OFL.txt` to `<out>/fonts/OFL.txt`
- copies `assets/brand/periapsis.svg` to `<out>/favicon.svg`, `assets/brand/periapsis-512.png` to `<out>/icon-512.png`, `assets/brand/periapsis-180.png` to `<out>/apple-touch-icon.png`

The two PNG files are being made by another worker and may not exist yet.

`.github/workflows/pages.yml`, name `Pages`:

- triggers: `push` to `main` with `paths` `site/**`, `assets/brand/**`, `assets/fonts/**`, `licenses/ibm-plex-OFL.txt`, `scripts/build-site`, `.github/workflows/pages.yml`; and `workflow_dispatch`
- top `permissions: contents: read`; `concurrency: group: pages`, `cancel-in-progress: false`
- one job `deploy` on `ubuntu-latest`, `if: github.ref == 'refs/heads/main'`, permissions `contents: read`, `pages: write`, `id-token: write`, environment `github-pages` with the deploy step's `page_url`
- steps: checkout (`persist-credentials: false`), `sh scripts/build-site _site`, configure-pages, upload-pages-artifact (`path: _site`), deploy-pages
- pinned actions, with the version as a comment:
  - `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1`
  - `actions/configure-pages@45bfe0192ca1faeb007ade9deae92b16b8254a0d # v6.0.0`
  - `actions/upload-pages-artifact@184611a949513b20f61dfa428290541c8711cfdf # v5.0.1`
  - `actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346 # v5.0.1`

## Design

- Mobile first, responsive, no horizontal scroll at 375 px. Content max width about 1080 px. Soft borders, no drop shadows. One accent.
- Fonts from `fonts/`: IBM Plex Sans 400, 500, 600 and IBM Plex Mono 400, 500, with `font-display: swap`.
- Tokens as CSS variables, dark values through `prefers-color-scheme`:
  - light: background `#FFFFFF`, surface `#F5F6F7`, text `#1B1F23`, muted `#525B66`, line `#E3E6EA`, accent `#0B6B75`, accent hover `#095C65`, on accent `#FFFFFF`
  - dark: background `#16191D`, surface `#1C2025`, text `#E6E8EB`, muted `#A0AAB5`, line `#2C3238`, accent `#4DB8C2`, accent hover `#63C3CC`, on accent `#062326`
  - brand ink `#0C1B21` (the hero orbit panel is this colour in both themes; its strokes are `#E8F2F3` and `#4DB8C2`)
- Radius: 6 px buttons, 10 px panels, 14 px the download panel and the code block.
- H1 `clamp(2.25rem, 5vw, 3.5rem)`, tight letter spacing. Body 1rem, line height 1.6. Sentence case everywhere. No eyebrow labels, no numbered section labels, no icon card grid, no gradients.
- Sections 80 to 120 px apart on desktop, less on phones, and they do not all share one layout.
- Skip link, `header` / `main` / `footer`, one `h1`, 2 px accent focus ring, buttons at least 44 px tall on touch.
- Every link that leaves the site has `target="_blank" rel="noopener noreferrer"`. The download button itself does not need `target`.
- `head`: charset, viewport, `color-scheme` meta, title, description, canonical and Open Graph tags for `https://khanblair.github.io/gmat-rebuild/`, `og:image` `https://khanblair.github.io/gmat-rebuild/icon-512.png`, favicon `favicon.svg`, `apple-touch-icon.png`, and a CSP meta: `default-src 'self'; connect-src https://api.github.com; base-uri 'none'; form-action 'none'`. So: no inline script, no inline style, no `style` attributes.
- All asset paths are relative (the site lives under `/gmat-rebuild/`).

## Signature detail: the orbit

In the hero, beside the text on desktop and under it on phones, a dark panel with an inline SVG: an ellipse `a = 300`, `b = 250`, a central body at the focus, a teal ring at periapsis with a small label `periapsis`, rotated -32 degrees (the same picture as `assets/brand/periapsis.svg`), and a small dot that travels the ellipse by Kepler's law, so it is fast near periapsis and slow far away. In `main.js`: eccentricity `e = sqrt(a*a - b*b) / a`, mean anomaly `M = 2*pi*t/T` with `T` = 12 s, solve `E - e*sin(E) = M` by Newton's method (6 steps), position from the ellipse centre `x = -a*cos(E)`, `y = b*sin(E)`; the focus is at `x = -a*e`. With `prefers-reduced-motion: reduce` the dot stays still. Stop the animation while the panel is off screen. Set positions with SVG attributes, not `style`. The SVG has `role="img"` and a short `title`.

## Page content (use this text as written)

Header: the icon (`favicon.svg`, 28 px) and `Periapsis`; links `Features`, `Download`, `GitHub` (https://github.com/khanblair/gmat-rebuild).

Hero:
- H1: `Design space missions on your Mac`
- Sub: `NASA's GMAT engine, unchanged, behind a new native interface with an AI agent.`
- Primary button: `Download for Mac` (goes to `#download`). Secondary: `View source`.
- Small line: `Free and open source. Apple Silicon, macOS 14.5 or later.`
- Small line: `Early development. Not for flight operations.`

Section, H2 `The same numbers as GMAT`:
`The mathematics is GMAT R2026a's own C++ code. Our Apple Silicon build is compared with stock GMAT on its 162 sample missions. The 15 samples with noisy output are not judged on numbers.`

Section `id="features"`, H2 `Write the script or click the tree`:
`The resource and mission trees stay in step with the script. Load errors show on the line that caused them, and a solver that did not converge says so.`
Code block (real GMAT script, monospace, scrolls inside itself on phones):
```
Target DC1;
   Vary DC1(TOI.Element1 = 1.0);
   Maneuver TOI(Sat);
   Propagate Prop(Sat) {Sat.Apoapsis};
   Achieve DC1(Sat.Earth.RMAG = 42165);
EndTarget;
```
Caption: `A GMAT targeter: find the burn that raises an orbit to geostationary radius.`

Section, H2 `An agent that asks before it acts`:
`Bring your own key for Claude, OpenAI, OpenRouter, DeepSeek or Gemini, and choose how much the agent may do.`
A definition list, one row per mode:
- `Ask`: `Asks before it edits or runs anything. This is the default.`
- `Auto`: `Edits and runs on its own. Still asks before anything reaches outside your workspace.`
- `Plan`: `Reads, then proposes a plan for you to approve.`
- `Read-only`: `Reads and explains. Changes nothing.`
- `Bypass`: `Does not ask. Off unless you turn it on.`

Section, H2 `Watch the run as it happens`:
`XY plots, ground tracks on GMAT's Earth map and a 3D orbit view fill in while the mission runs. Stop a run at any point.`
Then H3 `Private by design`: `Keys stay in the macOS Keychain. Every run starts in a sandbox. The app opens no network port and sends no telemetry.`

Section `id="download"`, H2 `Download`:
- `You need a Mac with Apple Silicon, macOS 14.5 or later, and your own copy of NASA GMAT R2026a.` followed by a link `Get GMAT from SourceForge` (https://sourceforge.net/projects/gmat/).
- Button `Download for Mac`. Without JavaScript or when the lookup fails it points to https://github.com/khanblair/gmat-rebuild/releases and a line says `See all releases for the download.`
- A details line filled by script: file name, size in MB, release date, and the SHA-256.
- Link `All releases`.
- H3 `First open`, an ordered list:
  1. `Unzip and move Periapsis to your Applications folder.`
  2. `Open it once. macOS blocks it because the app is not signed or notarized.`
  3. `Open System Settings, Privacy & Security, and choose Open Anyway.`
  4. `In Periapsis, open Settings, GMAT engine, and choose your GMAT folder.`

Footer: `Periapsis is an independent open source project. It is not affiliated with or endorsed by NASA.` Links: `GitHub`, `Releases` (.../releases), `Report a problem` (.../issues), `Licence` (.../blob/main/LICENSE).

## Release lookup in main.js

`GET https://api.github.com/repos/khanblair/gmat-rebuild/releases?per_page=1`. All releases are pre-releases for now, so do not use `releases/latest`. Take the asset whose name ends in `-macos-arm64.zip`. Use `browser_download_url` (accept only a string that starts with `https://github.com/khanblair/gmat-rebuild/releases/download/`), `name`, `size`, `digest` (`sha256:...`, may be missing) and the release's `tag_name` and `published_at` (format the date with `en-GB`, day month year). Put the version on the button: `Download v0.1.0 for Mac`. Write text with `textContent` only. On any failure leave the fallback in place.

## Done when

- `node --check site/main.js` and `sh -n scripts/build-site` pass.
- `ruby -ryaml -e 'YAML.load_file(".github/workflows/pages.yml")'` passes.
- No `style=` attribute and no inline script or style in `index.html`.

## Commands you may run

The three above, `ls`. Do not run cargo or test scripts. Leave git alone. Simple English, no em-dashes or emoji. End with the report that the Workers section of `AGENTS.md` asks for.
