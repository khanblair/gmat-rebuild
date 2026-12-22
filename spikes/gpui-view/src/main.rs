//! Spike C: a code editor and a 3D orbit view in one GPUI window.
//!
//! Run `cargo run --release` to look at it, or
//! `cargo run --release -- --bench 20` to measure frame times.

mod bench;
mod orbit_view;
mod scene;

use std::time::Duration;

use gpui_kit::component::{
    ActiveTheme as _, Theme, ThemeMode, h_flex,
    input::{Editor, EditorState},
    v_flex,
};
use gpui_kit::*;
use orbit_view::{Config, OrbitView, Route};

const SCRIPT: &str = "\
% Low Earth orbit, one day
Create Spacecraft Sat;
Sat.DateFormat       = UTCGregorian;
Sat.Epoch            = '01 Jan 2026 12:00:00.000';
Sat.CoordinateSystem = EarthMJ2000Eq;
Sat.DisplayStateType = Keplerian;
Sat.SMA              = 7000;
Sat.ECC              = 0.001;
Sat.INC              = 51.6;
Sat.RAAN             = 120;
Sat.AOP              = 0;
Sat.TA               = 0;

Create ForceModel LeoForces;
LeoForces.CentralBody  = Earth;
LeoForces.PrimaryBodies = {Earth};
LeoForces.Drag         = None;

Create Propagator LeoProp;
LeoProp.FM             = LeoForces;
LeoProp.Type           = RungeKutta89;
LeoProp.InitialStepSize = 60;
LeoProp.Accuracy       = 1e-12;

Create OrbitView Orbit;
Orbit.Add              = {Sat, Earth};

BeginMissionSequence;
Propagate LeoProp(Sat) {Sat.ElapsedDays = 1};
";

const USAGE: &str = "\
usage: gpui-view-spike [--bench SECONDS] [--route quads|image] [--points N] [--raster-scale F]

  --bench SECONDS    run for SECONDS after a 2 s warm-up, print frame times, exit
                     0 when at most 1 frame in 100 is over 25 ms and our paint
                     p99 is at most 8 ms, 1 when not, 2 when nothing was measured
  --route ROUTE      how points reach the screen (default image)
  --points N         number of points (default 100000)
  --raster-scale F   image route only: device pixels per logical pixel
                     (default: the window scale factor)";

fn parse_args() -> Result<Config, String> {
    let mut config = Config {
        route: Route::Image,
        points: 100_000,
        raster_scale: None,
        bench_seconds: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--bench" => {
                let text = value("--bench")?;
                config.bench_seconds = Some(
                    text.parse()
                        .map_err(|_| format!("--bench: not a whole number of seconds: {text}"))?,
                );
            }
            "--route" => {
                config.route = match value("--route")?.as_str() {
                    "quads" => Route::Quads,
                    "image" => Route::Image,
                    other => return Err(format!("--route: unknown route {other}")),
                };
            }
            "--points" => {
                let text = value("--points")?;
                config.points = text
                    .parse()
                    .map_err(|_| format!("--points: not a number: {text}"))?;
            }
            "--raster-scale" => {
                let text = value("--raster-scale")?;
                config.raster_scale = Some(
                    text.parse()
                        .map_err(|_| format!("--raster-scale: not a number: {text}"))?,
                );
            }
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(config)
}

struct Workbench {
    editor: Entity<EditorState>,
    orbit: Entity<OrbitView>,
}

impl Render for Workbench {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.theme().border;
        h_flex()
            .size_full()
            .child(
                v_flex()
                    .w(px(460.0))
                    .h_full()
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(line)
                    .child(
                        div()
                            .h(px(28.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(line)
                            .text_size(px(11.0))
                            .text_color(cx.theme().muted_foreground)
                            .child("LeoMission.script"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(Editor::new(&self.editor).h_full()),
                    ),
            )
            .child(div().flex_1().min_w_0().h_full().child(self.orbit.clone()))
    }
}

fn main() {
    let config = match parse_args() {
        Ok(config) => config,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("error: {message}");
            }
            eprintln!("{USAGE}");
            std::process::exit(if message.is_empty() { 0 } else { 2 });
        }
    };

    if let Some(seconds) = config.bench_seconds {
        // If no frame ever paints (no display, window never shown), do not hang.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds + 40));
            eprintln!("bench: timed out waiting for frames");
            std::process::exit(2);
        });
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            let bounds = Bounds::centered(None, size(px(1280.0), px(760.0)), cx);
            let mut options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };
            if config.bench_seconds.is_some() {
                // GPUI caps frames at 33 ms in Low Power Mode and for unfocused
                // windows. A bench must measure the drawing, not the cap.
                options.inactive_frame_interval = None;
                options.low_power_frame_interval = None;
            }
            gpui_kit::open_window(options, cx, move |window, cx| {
                let editor = cx.new(|cx| EditorState::new(window, cx).default_value(SCRIPT));
                let orbit = cx.new(|_| OrbitView::new(config));
                cx.new(|_| Workbench { editor, orbit })
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.activate(true);
        });
}
