//! The 3D orbit view: an element that paints the point cloud every frame and
//! turns mouse input into camera moves.

use std::{cell::RefCell, rc::Rc, sync::Arc, time::Instant};

use gpui_kit::*;
use image::{Frame, RgbaImage};

use crate::bench::{Bench, LATE_MS, MAX_LATE_SHARE, PAINT_BUDGET_MS};
use crate::scene::{self, Body, Camera, Cloud, ORBITS, PALETTE, Raster, Splat};

/// How the points reach the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// One GPUI quad per point, painted in the view's paint pass.
    Quads,
    /// Draw all points into a CPU pixel buffer and paint it as one image.
    Image,
}

impl Route {
    pub fn name(self) -> &'static str {
        match self {
            Self::Quads => "quads",
            Self::Image => "image",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub route: Route,
    pub points: usize,
    /// Device pixels per logical pixel for the image route. `None` uses the
    /// window's scale factor.
    pub raster_scale: Option<f32>,
    pub bench_seconds: Option<u64>,
}

/// Logical size of one point, in pixels.
const POINT_PX: f32 = 1.5;
/// Brightness steps in the quad color table.
const LEVELS: usize = 16;
/// Radians of yaw per second when nobody is dragging.
const SPIN: f32 = 0.35;

struct Shared {
    config: Config,
    cloud: Cloud,
    camera: Camera,
    drag_from: Option<Point<Pixels>>,
    last_frame: Option<Instant>,
    splats: Vec<Splat>,
    raster: Raster,
    previous_image: Option<Arc<RenderImage>>,
    quad_colors: Vec<Background>,
    bench: Option<Bench>,
}

pub struct OrbitView {
    shared: Rc<RefCell<Shared>>,
}

impl OrbitView {
    pub fn new(config: Config) -> Self {
        let cloud = Cloud::generate(config.points);
        let mut quad_colors = Vec::with_capacity(ORBITS * LEVELS);
        for orbit in 0..ORBITS {
            let [r, g, b] = PALETTE[orbit % PALETTE.len()];
            for level in 0..LEVELS {
                let shade = 0.2 + 0.8 * level as f32 / (LEVELS - 1) as f32;
                quad_colors.push(Background::from(Rgba {
                    r: f32::from(r) / 255.0 * shade,
                    g: f32::from(g) / 255.0 * shade,
                    b: f32::from(b) / 255.0 * shade,
                    a: 1.0,
                }));
            }
        }
        let bench = config.bench_seconds.map(Bench::new);
        Self {
            shared: Rc::new(RefCell::new(Shared {
                splats: Vec::with_capacity(cloud.len()),
                cloud,
                camera: Camera::default(),
                drag_from: None,
                last_frame: None,
                raster: Raster::default(),
                previous_image: None,
                quad_colors,
                bench,
                config,
            })),
        }
    }
}

impl Render for OrbitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shared = self.shared.clone();
        div()
            .id("orbit-view")
            .size_full()
            .bg(rgb(0x05070A))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| paint_scene(&shared, bounds, window, cx),
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.shared.borrow_mut().drag_from = Some(event.position);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| {
                    this.shared.borrow_mut().drag_from = None;
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, _| {
                let mut shared = this.shared.borrow_mut();
                if event.pressed_button != Some(MouseButton::Left) {
                    shared.drag_from = None;
                    return;
                }
                if let Some(from) = shared.drag_from {
                    let delta = event.position - from;
                    shared.camera.yaw -= f32::from(delta.x) * 0.01;
                    shared.camera.pitch += f32::from(delta.y) * 0.01;
                    shared.camera.clamp();
                    shared.drag_from = Some(event.position);
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, _| {
                let dy = f32::from(event.delta.pixel_delta(px(16.0)).y);
                let mut shared = this.shared.borrow_mut();
                shared.camera.zoom *= (dy * 0.005).exp();
                shared.camera.clamp();
            }))
    }
}

/// One paint pass: advance the camera, project, draw, ask for the next frame.
fn paint_scene(
    shared: &Rc<RefCell<Shared>>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let started = Instant::now();
    let mut guard = shared.borrow_mut();
    let s = &mut *guard;

    let dt = s
        .last_frame
        .map_or(0.0, |last| started.duration_since(last).as_secs_f32())
        .min(0.1);
    s.last_frame = Some(started);
    if let Some(bench) = &s.bench {
        // Scripted camera, so a bench run also exercises zoom and pitch.
        let t = bench.elapsed_secs(started);
        s.camera.yaw += dt * SPIN;
        s.camera.pitch = 0.5 + 0.3 * (t * 0.37).sin();
        s.camera.zoom = 1.0 + 0.5 * (t * 0.5).sin();
    } else if s.drag_from.is_none() {
        s.camera.yaw += dt * SPIN;
    }
    s.camera.clamp();

    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let body = scene::project(&s.cloud, &s.camera, width, height, &mut s.splats);

    match s.config.route {
        Route::Quads => paint_quads(window, bounds, &body, &s.splats, &s.quad_colors),
        Route::Image => paint_image(
            window,
            bounds,
            &body,
            &s.splats,
            &mut s.raster,
            &mut s.previous_image,
            s.config.raster_scale,
        ),
    }
    window.request_animation_frame();

    let cpu = started.elapsed();
    let finished = s
        .bench
        .as_mut()
        .is_some_and(|bench| bench.record(started, cpu));
    if finished && let Some(bench) = s.bench.take() {
        report(&bench, s, window, cx);
    }
}

fn paint_quads(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    body: &Body,
    splats: &[Splat],
    colors: &[Background],
) {
    let origin = bounds.origin;
    let diameter = px(2.0 * body.r);
    window.paint_quad(quad(
        Bounds {
            origin: point(
                origin.x + px(body.x - body.r),
                origin.y + px(body.y - body.r),
            ),
            size: size(diameter, diameter),
        },
        px(body.r),
        rgb(0x69737E),
        px(0.0),
        transparent_black(),
        BorderStyle::default(),
    ));
    let dot = size(px(POINT_PX), px(POINT_PX));
    for s in splats {
        let level = ((s.shade * (LEVELS - 1) as f32) as usize).min(LEVELS - 1);
        let color = colors[usize::from(s.orbit) * LEVELS + level];
        window.paint_quad(fill(
            Bounds {
                origin: point(origin.x + px(s.x), origin.y + px(s.y)),
                size: dot,
            },
            color,
        ));
    }
}

fn paint_image(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    body: &Body,
    splats: &[Splat],
    raster: &mut Raster,
    previous: &mut Option<Arc<RenderImage>>,
    raster_scale: Option<f32>,
) {
    let scale = raster_scale.unwrap_or_else(|| window.scale_factor());
    let width = (f32::from(bounds.size.width) * scale).round().max(1.0) as u32;
    let height = (f32::from(bounds.size.height) * scale).round().max(1.0) as u32;
    let bytes = raster.render(width, height, splats, body, scale, POINT_PX);
    let Some(buffer) = RgbaImage::from_raw(width, height, bytes) else {
        return;
    };
    let image = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
    if let Err(error) =
        window.paint_image(bounds, bounds, Corners::default(), image.clone(), 0, false)
    {
        eprintln!("paint_image failed: {error:#}");
    }
    // Each frame is a new image, so the old one must leave the atlas.
    if let Some(old) = previous.replace(image) {
        let _ = window.drop_image(old);
    }
}

/// Print the bench result and end the process. The exit code is 1 when too many
/// frames are late or the paint code is over budget, 2 when nothing was measured.
fn report(bench: &Bench, s: &Shared, window: &Window, cx: &App) -> ! {
    let Some(summary) = bench.summary() else {
        eprintln!("bench: no frames were measured");
        std::process::exit(2);
    };
    let refresh = window.refresh_interval(cx).map_or_else(
        || "unknown".to_string(),
        |d| format!("{:.2} ms", d.as_secs_f64() * 1000.0),
    );
    let size = window.viewport_size();
    println!(
        "bench route={} points={} drawn_last_frame={} frames={}",
        s.config.route.name(),
        s.cloud.len(),
        s.splats.len(),
        summary.frames
    );
    println!(
        "frame interval ms: p50={:.2} p99={:.2} max={:.2}",
        summary.interval.p50, summary.interval.p99, summary.interval.max
    );
    println!(
        "our paint code ms: p50={:.2} p99={:.2} max={:.2}",
        summary.cpu.p50, summary.cpu.p99, summary.cpu.max
    );
    println!(
        "window={:.0}x{:.0} scale={} display refresh={refresh} focused={}",
        f32::from(size.width),
        f32::from(size.height),
        window.scale_factor(),
        window.is_window_active()
    );
    let late_share = summary.late as f64 / summary.frames as f64;
    let pass = late_share <= MAX_LATE_SHARE && summary.cpu.p99 <= PAINT_BUDGET_MS;
    println!(
        "result: {} ({} of {} frames over {LATE_MS} ms; paint p99 {:.2} ms, budget {PAINT_BUDGET_MS} ms)",
        if pass { "PASS" } else { "FAIL" },
        summary.late,
        summary.frames,
        summary.cpu.p99
    );
    use std::io::Write as _;
    let _ = std::io::stdout().flush();
    std::process::exit(i32::from(!pass));
}
