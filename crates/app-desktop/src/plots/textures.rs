//! GMAT's own texture files for the plot views. The folder is the engine's texture folder.
//! A missing folder or file keeps each view's shaded or grid fallback.

use std::path::{Path, PathBuf};

use gpui_kit::Context;

use super::{PlotView, PlotWorkspace};

/// GMAT's texture folder inside the engine folder.
pub(super) fn texture_folder(engine: &Path) -> PathBuf {
    engine.join("data").join("graphics").join("texture")
}

/// The body an orbit view is centred on, when the engine reported one. An empty name counts
/// as none, so the view keeps its plain disc.
pub(super) fn orbit_body(central_body: Option<&str>) -> Option<&str> {
    central_body.filter(|name| !name.is_empty())
}

/// A ground track loads the Earth map only when its central body is Earth. Any other body,
/// or none reported, keeps the grid fallback.
pub(super) fn ground_map_wanted(central_body: Option<&str>) -> bool {
    central_body == Some("Earth")
}

/// Gives a newly opened view its texture folder. Views that draw no texture are left alone.
/// The viz setters load the image off the interface thread.
pub(super) fn apply(
    view: &PlotView,
    folder: Option<PathBuf>,
    central_body: Option<&str>,
    cx: &mut Context<PlotWorkspace>,
) {
    match view {
        PlotView::Orbit(view) => view.update(cx, |view, cx| {
            if let Some(name) = orbit_body(central_body) {
                view.set_body_name(name, cx);
            }
            view.set_texture_folder(folder, cx);
        }),
        PlotView::Ground(view) => {
            let folder = if ground_map_wanted(central_body) {
                folder
            } else {
                None
            };
            view.update(cx, |view, cx| view.set_texture_folder(folder, cx));
        }
        PlotView::Xy(_) | PlotView::Display(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ground_map_wanted, orbit_body, texture_folder};

    #[test]
    fn texture_folder_is_inside_the_engine_folder() {
        assert_eq!(
            texture_folder(Path::new("engine")),
            Path::new("engine/data/graphics/texture")
        );
    }

    #[test]
    fn orbit_view_sets_a_body_name_only_when_one_is_reported() {
        assert_eq!(orbit_body(None), None);
        assert_eq!(orbit_body(Some("")), None);
        assert_eq!(orbit_body(Some("Moon")), Some("Moon"));
        assert_eq!(orbit_body(Some("Sun")), Some("Sun"));
    }

    #[test]
    fn ground_track_loads_the_earth_map_only_for_earth() {
        assert!(ground_map_wanted(Some("Earth")));
        assert!(!ground_map_wanted(Some("Moon")));
        assert!(!ground_map_wanted(Some("")));
        assert!(!ground_map_wanted(None));
    }
}
