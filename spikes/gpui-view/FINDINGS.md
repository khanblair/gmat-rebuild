# Spike C: 3D orbit view and code editor in one GPUI window

Question: can one GPUI window hold a code editor and a 3D view of 100,000 points with a 99th percentile frame time of at most 16.7 ms on an Apple M3? How should the 3D view be drawn (Q4 in the progress tracker)?

**Status: passed.** All three routes hold 60 Hz with 100,000 points and the editor open. With Low Power Mode off no refresh was missed, and our paint code was about 6 ms at the 99th percentile. See Results, About the budget and Answer to Q4.

## Run it

```bash
cd spikes/gpui-view
cargo run --release --offline                          # look at it, default route image
cargo run --release --offline -- --bench 20            # image route, 20 s measured
cargo run --release --offline -- --bench 20 --route quads
```

Other flags: `--points N` (default 100000), `--raster-scale F` (image route: device pixels per logical pixel, default is the window scale factor, so 2 on a Retina display; try 1 to halve the work), `--help`.

Exit code of a bench run: 0 when the budget below holds, 1 when it does not, 2 when no frames were measured or the window never painted (a watchdog ends the run after the bench time plus 40 s).

## What the window holds

- Left, 460 px wide: the GPUI Kit code editor (`Editor` with `EditorState`, line numbers, undo, selection) with a short GMAT script. There is no GMAT highlighting; the `tree-sitter` features of `gpui-kit` are off.
- Right: the orbit view. 100,000 points on 10 ellipses of different size, shape and tilt around a lit sphere. It spins on its own (0.35 rad/s). Drag to rotate, scroll to zoom. Colors are the dark chart series and the `space` background from `docs/ui-tokens.md`. Points behind the body are hidden; points are shaded by depth.
- Dark theme is forced with `Theme::change`. No custom theme file is loaded.

## What the bench measures

Wall-clock time between the starts of two consecutive paint passes of the window, after a 2 s warm-up. A paint pass runs when the macOS display link asks for a frame. The same pass takes the next Metal drawable, which blocks while the GPU is behind, and submits the frame, so it has to finish before the next pass starts. A slow CPU or a slow GPU therefore both lengthen the interval. In every frame the view asks for the next one (`request_animation_frame`), so the window never idles.

It does not measure:

- when light leaves the screen, or input latency;
- GPU time on its own. There is no GPU timestamp in GPUI 0.3.0. A GPU that is behind by less than the drawable queue (about 2 to 3 frames) can hide for a while;
- mouse drag. The bench uses a scripted camera (yaw spin, pitch and zoom swinging with sine waves) instead of real input.

The bench also prints "our paint code ms": the time spent inside the view's paint closure (projection plus drawing calls, excluding what GPUI does after paint returns). If the interval is much longer than this, the cost is in GPUI's scene build, the Metal encode, or the GPU.

On a ProMotion display the display link may run at up to 120 Hz. The bench prints the refresh interval it saw. A p99 under 16.7 ms is then easier to reach by pacing alone, so check that the p50 is close to the refresh interval, and run once with the window on a 60 Hz setting if the number looks too good.

## Routes considered

| Route | Needs | Verdict |
| --- | --- | --- |
| A. One GPUI quad per point (`Window::paint_quad`) | Nothing extra | Built, `--route quads`. The simplest route. Predicted to miss; it holds the median and has the worst p99 |
| B. CPU pixel buffer painted as one image (`Window::paint_image` with a `RenderImage`) | `image` crate for the buffer type (already in the build through GPUI; no codecs enabled) | Built, `--route image`, the default. Closest to the budget |
| C. CPU pixel buffer as a Core Video surface (`Window::paint_surface`) | `objc2-core-video`, which is a dependency of GPUI but not re-exported | Not built. Would avoid the atlas copy. Worth trying only if B misses |
| D. `wgpu` or raw Metal into a texture, shown in the window | `wgpu` 31 (it is in the registry cache, but the brief says do not add it), or `objc2-metal` | Not built. This is the app-quality route |
| E. GPUI `PathBuilder` paths | Nothing extra | Rejected without building. Paths are tessellated on the CPU every frame (lyon). 100,000 of them is far worse than quads |
| F. `gpui-webview` with a web 3D library, or a separate window | Extra crates, a web view | Not tried. Out of scope for a spike that must stay inside one GPUI window |

Why A should miss. Each `paint_quad` call snaps bounds, builds a primitive and inserts it into the scene, which orders it against every earlier primitive through a bounds tree. 100,000 small overlapping rectangles is the worst case for that tree. Then the GPU draws 100,000 instanced quads, which is cheap. The cost is on the CPU, per frame, and it grows with the point count. I did not read the bounds tree code closely, so treat this as a prediction.

Why B should fit. The CPU draws all points into one buffer (a few hundred thousand byte writes, no allocation per point), GPUI uploads it to its sprite atlas as one texture, and one textured quad puts it on screen. Per-frame cost does not depend on how GPUI orders primitives. What it costs is the buffer clear and copy (about 10 MB at 2x for a 1000 by 700 view), the atlas upload of the same size, and the atlas alloc and free of a new image every frame (GPUI has no way to update an image in place; the old image is released with `drop_image`). These are all prediction until measured.

## Limits of the image route (B)

- Fixed cost per frame in pixels, not in points. A larger window costs more. `--raster-scale 1` renders at logical resolution and GPUI scales it up; the points then look soft.
- Points are 1.5 logical px squares added into the buffer. No antialiasing, no per-point alpha, no depth buffer. The body is drawn first and points behind it are skipped by a simple test. That is not general occlusion.
- The CPU does the work on the main thread, inside the paint pass. It could move to a worker thread, with one frame of delay, but then a frame can show data that is one step old.
- A new `RenderImage` and atlas entry every frame: this churns GPU memory. Whether it does harm over minutes is not tested.
- The mouse is handled with plain GPUI mouse events on a div. There is no picking, no hover, no axes, no labels, no lines. Orbits are point bands, not lines.
- Every frame, GPUI rebuilds the scene for the editor too, because nothing is marked as cached. A text-heavy editor next to the animated view is the realistic case, and the bench includes it, but only a short script is shown. A large script was not tried.

## What an app-quality version needs

1. Measure first. If B passes with margin at 2x on the M3 with the editor open, B is enough for the first 3D screen: orbits as polylines, markers, a few labels (GPUI quads and text), and the points through B.
2. If it does not, or if we want lines, shading or 1M points, draw on the GPU into a texture the app owns. That is route D. It needs one of: `wgpu` 31 with a Metal backend (adds a large dependency tree beside GPUI's own Metal renderer), or `objc2-metal` directly. The texture then has to reach the window. GPUI 0.3.0 has no public "external texture" element. The ways are `paint_surface` with a Core Video pixel buffer that the GPU renders into (macOS only, which is what the app targets), or a native view hosted by GPUI (`NativeView`, seen in the source, not tried). This needs its own spike.
3. Keep the scene data (positions per time step, orbit lines) in a shape that either route can use, with the projection step separate from the drawing step. In this spike `scene.rs` has no GPUI types for that reason.
4. Move interaction to a camera model with easing (`motion-slow` 200 ms) and respect macOS "Reduce motion". The spike spins forever and ignores it.
5. Give each plot a data table view (`docs/ui-tokens.md` charts rule). Nothing here does.
6. Replace the plain text with a GMAT-aware editor setup: tree-sitter highlighting and outline need the `tree-sitter` features and a GMAT grammar, which is a separate piece of work.

## Things I could not check

- Any speed number, either route.
- That `paint_image` accepts an image of the full view size on every display (atlas texture limit). A 5K display at 2x is 5120 by 2880 or more; Metal allows 16384, GPUI's atlas may have a lower cap.
- That the editor and the view get the mouse and keyboard focus correctly when both are active.
- Behavior when the window is occluded or on a second display.

## Results

2026-12-22, Apple M3, battery, Low Power Mode on, 60 Hz display, window 1280 by 761, scale 2, 20 s after warm-up, nothing compiling.

| Route | p50 ms | p99 ms | max ms | Our paint code p99 ms | Against 16.7 ms |
| --- | --- | --- | --- | --- | --- |
| image | 16.66 | 16.88 | 28.54 | 7.84 | over by 0.18 |
| image, `--raster-scale 1` | 16.66 | 17.23 | 21.79 | 4.32 | over by 0.53 |
| quads | 16.69 | 19.54 | 20.50 | 7.60 | over by 2.84 |

One run per route, so a difference of a few tenths is noise.

Second run, same day and window, Low Power Mode off, still on battery, focused:

| Route | p50 ms | p99 ms | max ms | Our paint code p99 ms | Against 16.7 ms |
| --- | --- | --- | --- | --- | --- |
| image, run 1 | 16.66 | 16.78 | 17.12 | 5.84 | over by 0.08 |
| image, run 2 | 16.66 | 16.78 | 16.97 | 5.97 | over by 0.08 |
| quads | 16.67 | 16.77 | 16.81 | 4.46 | over by 0.07 |
| image, `--raster-scale 1` | 16.66 | 17.28 | 17.32 | 4.42 | over by 0.58 |

No frame in any run came late: the longest interval was 17.32 ms, so no refresh was missed in about 4800 frames. What is over the budget is timer jitter around the 16.67 ms refresh period.

## Frame caps found while measuring

GPUI 0.3.0 limits a window to one frame every 33 ms while the Mac is in Low Power Mode or the window is not focused (`WindowOptions::low_power_frame_interval` and `inactive_frame_interval`). The first bench read exactly 33.33 ms for every route for this reason. Bench mode now turns both caps off. The app should keep them: they save battery, and they mean the 3D view runs at 30 Hz in Low Power Mode by design.

## About the budget

The first budget was a 99th percentile frame interval of 16.7 ms. A 60 Hz display refreshes every 16.67 ms, so timer jitter alone breaks it. On 2026-12-22 the owner replaced it: at most 1 frame in 100 longer than 25 ms (a missed refresh), and our own paint code at most 8 ms at the 99th percentile. A third image run with the bench applying this budget had 0 of 1200 frames over 25 ms and paint p99 of 6.08 ms, so the spike passes.

## Answer to Q4

Start the 3D view with the CPU image route: its cost follows the window size, not the point count, and it was the closest to the budget in Low Power Mode. Orbit lines, shading or a much larger point count will need drawing on the GPU into a texture (route D), which needs its own spike.
