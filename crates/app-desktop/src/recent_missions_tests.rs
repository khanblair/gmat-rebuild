//! Tests for the recent missions list: order, cap, missing files, broken list files and saving.

use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use crate::recent_missions::{
    RECENT_LIMIT, load_recent, next_recent_request, parse_recent, push_recent, save_recent,
    save_recent_in_order, visible_recent, visible_recent_with,
};

/// An empty scratch folder for one test, removed first so old runs do not leak in.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gmat-recent-{}-{name}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch folder");
    dir
}

fn mission(n: usize) -> PathBuf {
    PathBuf::from(format!("/Missions/mission-{n}.script"))
}

#[test]
fn push_puts_the_newest_first_and_removes_an_older_copy() {
    let mut list = vec![mission(1), mission(2), mission(3)];
    push_recent(&mut list, mission(2));
    assert_eq!(list, vec![mission(2), mission(1), mission(3)]);
}

#[test]
fn push_keeps_at_most_the_last_ten_missions() {
    let mut list = Vec::new();
    for n in 0..12 {
        push_recent(&mut list, mission(n));
    }
    assert_eq!(list.len(), RECENT_LIMIT);
    assert_eq!(list.first(), Some(&mission(11)));
    assert_eq!(list.last(), Some(&mission(2)));
}

#[test]
fn parse_keeps_order_drops_duplicates_and_relative_paths() {
    let text = r#"["/a/one.script", "relative.script", "/a/one.script", "/a/two.gmf"]"#;
    assert_eq!(
        parse_recent(text),
        vec![PathBuf::from("/a/one.script"), PathBuf::from("/a/two.gmf")]
    );
}

#[test]
fn parse_caps_a_long_list_at_the_limit() {
    let names: Vec<String> = (0..25).map(|n| format!("/m/{n}.script")).collect();
    let text = serde_json::to_string(&names).expect("json");
    let list = parse_recent(&text);
    assert_eq!(list.len(), RECENT_LIMIT);
    assert_eq!(list.first(), Some(&PathBuf::from("/m/0.script")));
}

#[test]
fn visible_list_drops_files_that_no_longer_exist() {
    let dir = scratch("visible");
    let kept = dir.join("kept.script");
    fs::write(&kept, "BeginMissionSequence;\n").expect("write kept");
    let gone = dir.join("gone.script");
    let list = vec![gone.clone(), kept.clone()];
    assert_eq!(visible_recent(&list), vec![kept]);
    assert_eq!(
        visible_recent_with(&list, |path| path != gone.as_path()),
        vec![list[1].clone()]
    );
}

#[test]
fn a_broken_list_file_gives_an_empty_list() {
    let dir = scratch("broken");
    let file = dir.join("recent-missions.json");
    for text in ["not json", "{\"missions\": 3}", "[1, 2]", ""] {
        fs::write(&file, text).expect("write broken list");
        assert!(load_recent(&file).is_empty(), "text: {text:?}");
    }
}

#[test]
fn a_missing_or_oversized_list_file_gives_an_empty_list() {
    let dir = scratch("missing");
    let file = dir.join("recent-missions.json");
    assert!(load_recent(&file).is_empty());
    let big = format!("[\"/m/x.script\"{}]", " ".repeat(17 * 1024));
    fs::write(&file, big).expect("write oversized list");
    assert!(load_recent(&file).is_empty());
}

#[test]
fn a_saved_list_loads_back_in_the_same_order() {
    let dir = scratch("round-trip");
    let file = dir.join("settings").join("recent-missions.json");
    let list = vec![mission(3), mission(1)];
    save_recent(&file, &list).expect("save list");
    assert_eq!(load_recent(&file), list);
    let temp_left = file.with_extension("json.tmp");
    assert!(!Path::exists(&temp_left), "temporary file left behind");
}

#[cfg(unix)]
#[test]
fn save_refuses_a_link_in_place_of_the_list_file() {
    let dir = scratch("link");
    let target = dir.join("elsewhere.json");
    fs::write(&target, "[]").expect("write target");
    let file = dir.join("recent-missions.json");
    std::os::unix::fs::symlink(&target, &file).expect("make link");
    assert!(save_recent(&file, &[mission(1)]).is_err());
    assert!(load_recent(&file).is_empty());
    assert_eq!(fs::read_to_string(&target).expect("read target"), "[]");
}

#[test]
fn an_older_save_that_finishes_last_does_not_put_back_an_older_list() {
    let dir = scratch("ordered");
    let file = dir.join("recent-missions.json");
    let older = next_recent_request();
    let newer = next_recent_request();
    save_recent_in_order(&file, &[mission(2), mission(1)], newer).expect("newer save");
    save_recent_in_order(&file, &[mission(1)], older).expect("older save");
    assert_eq!(load_recent(&file), vec![mission(2), mission(1)]);
}

#[test]
fn ordered_saves_in_request_order_write_the_newest_list() {
    let dir = scratch("ordered-in-order");
    let file = dir.join("recent-missions.json");
    let first = next_recent_request();
    let second = next_recent_request();
    save_recent_in_order(&file, &[mission(1)], first).expect("first save");
    save_recent_in_order(&file, &[mission(2), mission(1)], second).expect("second save");
    assert_eq!(load_recent(&file), vec![mission(2), mission(1)]);
}

#[cfg(unix)]
#[test]
fn save_does_not_write_through_a_link_at_the_temp_path() {
    let dir = scratch("temp-link");
    let target = dir.join("elsewhere.txt");
    fs::write(&target, "keep").expect("write target");
    let file = dir.join("recent-missions.json");
    let temp = file.with_extension("json.tmp");
    std::os::unix::fs::symlink(&target, &temp).expect("make temp link");
    save_recent(&file, &[mission(1)]).expect("save list");
    assert_eq!(fs::read_to_string(&target).expect("read target"), "keep");
    assert_eq!(load_recent(&file), vec![mission(1)]);
    assert!(
        fs::symlink_metadata(&temp).is_err(),
        "temp file left behind"
    );
}
