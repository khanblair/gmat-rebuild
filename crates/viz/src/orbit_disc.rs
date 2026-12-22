//! Keeps the sphere-mapped disc of the body for the current camera. A new disc renders
//! on a worker thread; the last finished disc stays on screen until the new one is ready.

use std::sync::{Arc, Mutex};

use gpui_kit::{RenderImage, Window};
use image::{Frame, RgbaImage};

use crate::orbit_sphere::render_disc;

/// What one disc image shows. Equal keys give equal pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DiscKey {
    generation: u64,
    yaw: u32,
    pitch: u32,
    side: u32,
}

/// The body's decoded texture. `generation` changes whenever the texture changes.
#[derive(Clone)]
pub(crate) struct DiscSource {
    pub(crate) generation: u64,
    pub(crate) texture: Arc<RgbaImage>,
}

impl DiscSource {
    /// A request for the disc at this camera angle, `side` pixels a side.
    pub(crate) fn request(&self, yaw: f32, pitch: f32, side: u32) -> DiscRequest {
        DiscRequest {
            key: DiscKey {
                generation: self.generation,
                yaw: yaw.to_bits(),
                pitch: pitch.to_bits(),
                side,
            },
            texture: Arc::clone(&self.texture),
            yaw,
            pitch,
        }
    }
}

/// One disc to show: its key, and the inputs needed to render it.
pub(crate) struct DiscRequest {
    key: DiscKey,
    texture: Arc<RgbaImage>,
    yaw: f32,
    pitch: f32,
}

/// A render in progress. The worker writes its pixels into `slot` and ends.
/// The worker cannot be stopped; if the cache is dropped first, its result is discarded.
struct Job {
    key: DiscKey,
    slot: Arc<Mutex<Option<Vec<u8>>>>,
}

/// The disc shown on screen, and the render that may be replacing it.
#[derive(Default)]
pub(crate) struct DiscCache {
    shown: Option<(DiscKey, Arc<RenderImage>)>,
    job: Option<Job>,
}

impl DiscCache {
    /// The disc to paint this frame, or None when there is no texture (the caller then
    /// draws the shaded fallback). A disc for a new key starts rendering in the background,
    /// and the previous disc is returned until the new one is ready.
    pub(crate) fn disc(
        &mut self,
        window: &Window,
        request: Option<DiscRequest>,
    ) -> Option<Arc<RenderImage>> {
        let Some(request) = request else {
            self.shown = None;
            self.job = None;
            return None;
        };
        self.collect();
        if self.job.is_none() && !self.shows(request.key) {
            self.start(request);
        }
        if self.job.is_some() {
            // Ask for another frame, so a finished render is picked up without input.
            window.request_animation_frame();
        }
        self.shown.as_ref().map(|(_, image)| Arc::clone(image))
    }

    fn shows(&self, key: DiscKey) -> bool {
        self.shown.as_ref().is_some_and(|(shown, _)| *shown == key)
    }

    /// Takes the pixels of a finished render, if there is one, and makes them the shown disc.
    fn collect(&mut self) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        let key = job.key;
        let finished = job.slot.lock().ok().and_then(|mut done| done.take());
        let Some(pixels) = finished else {
            return;
        };
        self.job = None;
        self.shown = bgra_image(key.side, pixels).map(|image| (key, image));
    }

    fn start(&mut self, request: DiscRequest) {
        let slot: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let done = Arc::clone(&slot);
        let key = request.key;
        std::thread::spawn(move || {
            let pixels = render_disc(
                &request.texture,
                request.yaw,
                request.pitch,
                request.key.side,
            );
            if let Ok(mut slot) = done.lock() {
                *slot = Some(pixels);
            }
        });
        self.job = Some(Job { key, slot });
    }
}

/// Wraps BGRA pixels as a GPUI render image. None when the pixel count does not match `side`.
fn bgra_image(side: u32, pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(side, side, pixels)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}
