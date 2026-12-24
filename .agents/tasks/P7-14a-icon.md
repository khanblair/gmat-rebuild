# P7-14a: app icon in the bundle

Worker: Haiku.

## Goal

`Periapsis.app` gets an icon made from `assets/brand/periapsis.svg` (already written, do not change it).

## Files you may edit

- `scripts/make-icon` (new)
- `scripts/bundle/AppIcon.icns` (new, output of the script)
- `assets/brand/periapsis-512.png` and `assets/brand/periapsis-180.png` (new, output of the script)
- `scripts/bundle/Info.plist`
- `scripts/make-app-bundle`
- `scripts/test-package-release`

Other workers are editing `site/`, `.github/` and `crates/app-desktop` at the same time. Leave those alone.

## What to build

- `scripts/make-icon`: a POSIX shell script that renders the SVG with a small Swift program (AppKit `NSImage`, draw into an `NSBitmapImageRep` of exact pixel size) and uses `iconutil -c icns`. No new tools or packages. Work in a temporary folder and remove it at exit.
- The SVG is the tile only (viewBox 100 100 824 824). For the `.icns`, follow the macOS icon grid: at each size the tile covers 824/1024 of the canvas, centred, with transparent margin. Sizes: 16, 32, 128, 256, 512, each at 1x and 2x.
- `periapsis-512.png`: the tile filling a 512 x 512 canvas, transparent corners.
- `periapsis-180.png`: 180 x 180, the tile filling the canvas on an opaque `#0C1B21` square (no transparent pixels).
- `Info.plist`: `CFBundleIconFile` is `AppIcon`.
- `make-app-bundle`: copy `scripts/bundle/AppIcon.icns` to `Contents/Resources/AppIcon.icns`; fail with a clear message when it is missing.
- `test-package-release`: assert that the bundle holds `Contents/Resources/AppIcon.icns` and that `Info.plist` names `AppIcon`.

## Done when

- `sh scripts/make-icon` writes all three files.
- `plutil -lint scripts/bundle/Info.plist` passes.
- You looked at `periapsis-512.png` with the Read tool and it shows the orbit, the white body and the teal dot.

## Commands you may run

`sh scripts/make-icon`, `sh -n <script>`, `plutil -lint`, `sips -g pixelWidth -g pixelHeight <png>`, `ls`. Do not run cargo, `scripts/test-package-release` or any other test script: the lead runs them.

Comments are in simple English, without em-dashes or emoji. Leave git alone. End with the report that the Workers section of `AGENTS.md` asks for.
