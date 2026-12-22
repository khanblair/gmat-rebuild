use std::path::PathBuf;

use super::*;

#[test]
fn choosing_the_same_body_and_folder_again_changes_nothing() {
    let mut state = OrbitTextureState::default();
    assert!(!state.set_body("Earth"));
    assert!(state.set_folder(Some(PathBuf::from("textures"))));
    assert!(!state.set_folder(Some(PathBuf::from("textures"))));
    assert!(state.set_body("Mars"));
    assert!(!state.set_body("Mars"));
    assert!(state.set_folder(None));
    assert!(!state.set_folder(None));
}
