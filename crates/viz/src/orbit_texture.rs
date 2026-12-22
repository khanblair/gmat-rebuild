//! Texture loading actions for the orbit view: the body's texture is decoded off the UI
//! thread, and the disc drawn from it is kept in `DiscCache`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{AsyncApp, Context, Task, WeakEntity};

use crate::orbit_disc::{DiscCache, DiscSource};
use crate::orbit_view::OrbitPlotView;
use crate::texture::{load_body_pixels, texture_path_for_body};

pub(crate) struct OrbitTextureState {
    pub(crate) body_name: String,
    pub(crate) folder: Option<PathBuf>,
    /// The decoded texture, once loaded. None while loading, or when it is missing or broken.
    pub(crate) source: Option<DiscSource>,
    pub(crate) load: Option<Task<()>>,
    /// Counts loads, so a load that finishes late is dropped.
    pub(crate) request: u64,
    /// Counts texture changes, and keys the disc cache.
    pub(crate) generation: u64,
    pub(crate) disc: Rc<RefCell<DiscCache>>,
}

impl Default for OrbitTextureState {
    fn default() -> Self {
        Self {
            body_name: "Earth".to_owned(),
            folder: None,
            source: None,
            load: None,
            request: 0,
            generation: 0,
            disc: Rc::new(RefCell::new(DiscCache::default())),
        }
    }
}

impl OrbitTextureState {
    /// Sets the body name. True when it changed, so a reload is needed.
    fn set_body(&mut self, body_name: &str) -> bool {
        if self.body_name == body_name {
            return false;
        }
        self.body_name = body_name.to_owned();
        true
    }

    /// Sets the texture folder. True when it changed, so a reload is needed.
    fn set_folder(&mut self, folder: Option<PathBuf>) -> bool {
        if self.folder == folder {
            return false;
        }
        self.folder = folder;
        true
    }
}

impl OrbitPlotView {
    /// Sets the caller-provided GMAT texture folder for the current body.
    /// The same folder again does nothing.
    pub fn set_texture_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.texture.set_folder(folder) {
            self.queue_body_texture(cx);
        }
    }

    /// Selects a known GMAT body texture. Unknown names keep the shaded fallback.
    /// The same body again does nothing.
    pub fn set_body_name(&mut self, body_name: &str, cx: &mut Context<Self>) {
        if self.texture.set_body(body_name) {
            self.queue_body_texture(cx);
        }
    }

    /// True when the selected body texture has finished loading.
    pub fn body_texture_loaded(&self) -> bool {
        self.texture.source.is_some()
    }

    pub(crate) fn body_source(&self) -> Option<DiscSource> {
        self.texture.source.clone()
    }

    fn queue_body_texture(&mut self, cx: &mut Context<Self>) {
        self.texture.request = self.texture.request.wrapping_add(1);
        self.texture.generation = self.texture.generation.wrapping_add(1);
        let request = self.texture.request;
        self.texture.source = None;
        let path = self
            .texture
            .folder
            .as_deref()
            .and_then(|folder| texture_path_for_body(folder, &self.texture.body_name));
        self.texture.load = path.map(|path| {
            cx.spawn(async move |this, cx| store_body_texture(this, cx, path, request).await)
        });
        cx.notify();
    }
}

#[cfg(test)]
#[path = "orbit_texture_tests.rs"]
mod tests;

async fn store_body_texture(
    this: WeakEntity<OrbitPlotView>,
    cx: &mut AsyncApp,
    path: PathBuf,
    request: u64,
) {
    let pixels = cx
        .background_executor()
        .spawn(async move { load_body_pixels(&path) })
        .await;
    this.update(cx, |view, cx| {
        if view.texture.request == request {
            let generation = view.texture.generation;
            view.texture.source = pixels.map(|texture| DiscSource {
                generation,
                texture,
            });
            cx.notify();
        }
    })
    .ok();
}
