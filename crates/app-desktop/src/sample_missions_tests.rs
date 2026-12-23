//! Tests for the sample missions: the list order, the search, the sample names and the copy.
//! Each test writes its own folders in the temp directory and removes them at the end.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::sample_missions::{SampleEntry, copy_sample, list_samples, sample_path, search_samples};

/// A fresh folder under the temp directory, named for this test and this process.
fn temp_folder(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gmat-samples-{}-{label}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp folder");
    dir
}

/// An engine folder whose `samples` folder holds one small file per name.
fn engine_with(label: &str, names: &[&str]) -> PathBuf {
    let engine = temp_folder(label);
    let samples = engine.join("samples");
    fs::create_dir_all(&samples).expect("samples folder");
    for name in names {
        fs::write(samples.join(name), format!("% {name}\n")).expect("write sample");
    }
    engine
}

/// Every regular file under `dir`, with its bytes, by path.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).expect("read folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let bytes = fs::read(&path).expect("read file");
                files.insert(path, bytes);
            }
        }
    }
    files
}

fn names(samples: &[SampleEntry]) -> Vec<&str> {
    samples
        .iter()
        .map(|sample| sample.file_name.as_str())
        .collect()
}

#[test]
fn tutorials_come_first_then_the_rest_by_name() {
    let engine = engine_with(
        "order",
        &[
            "Ex_beta.script",
            "Tut_Two.script",
            "Ex_Alpha.script",
            "Tut_One.script",
            "notes.txt",
            "Tut_Three.txt",
        ],
    );
    let folder = engine.join("samples");
    // A folder with a sample's name is not a sample.
    fs::create_dir_all(folder.join("Tut_Folder.script")).expect("folder named like a sample");

    let samples = list_samples(&folder).expect("list the samples");

    assert_eq!(
        names(&samples),
        [
            "Tut_One.script",
            "Tut_Two.script",
            "Ex_Alpha.script",
            "Ex_beta.script"
        ]
    );
    assert!(samples[0].tutorial);
    assert!(!samples[2].tutorial);
    let _ = fs::remove_dir_all(&engine);
}

#[test]
fn search_matches_every_word_without_case() {
    let engine = engine_with(
        "search",
        &[
            "Tut_Achieve.script",
            "Ex_Achieve_Targets.script",
            "Ex_Propagate.script",
        ],
    );
    let all = list_samples(&engine.join("samples")).expect("list the samples");

    assert_eq!(names(&search_samples(&all, "")), names(&all));
    assert_eq!(
        names(&search_samples(&all, "achieve")),
        ["Tut_Achieve.script", "Ex_Achieve_Targets.script"]
    );
    assert_eq!(
        names(&search_samples(&all, "TARGETS achieve")),
        ["Ex_Achieve_Targets.script"]
    );
    assert!(search_samples(&all, "nothing like this").is_empty());
    let _ = fs::remove_dir_all(&engine);
}

#[test]
fn a_sample_name_must_be_a_plain_script_in_the_folder() {
    let engine = engine_with("names", &["Tut_One.script", "Plain.txt"]);
    let folder = engine.join("samples");

    assert_eq!(
        sample_path(&folder, "Tut_One.script"),
        Ok(folder.join("Tut_One.script"))
    );
    assert!(sample_path(&folder, "Plain.txt").is_err());
    assert!(sample_path(&folder, "Missing.script").is_err());
    assert!(sample_path(&folder, "../Tut_One.script").is_err());
    assert!(sample_path(&folder, "..").is_err());
    let _ = fs::remove_dir_all(&engine);
}

#[test]
fn opening_a_sample_writes_only_the_chosen_copy() {
    let engine = engine_with("copy", &["Tut_One.script", "Ex_Two.script"]);
    let folder = engine.join("samples");
    let chosen = temp_folder("copy-target");
    let dest = chosen.join("My Copy.script");
    let source = sample_path(&folder, "Tut_One.script").expect("a sample");
    let engine_before = snapshot(&engine);
    let chosen_before = snapshot(&chosen);

    copy_sample(&source, std::slice::from_ref(&engine), &dest).expect("copy the sample");

    assert_eq!(
        fs::read(&dest).expect("read the copy"),
        fs::read(&source).expect("read the sample")
    );
    assert_eq!(snapshot(&engine), engine_before);
    let chosen_after = snapshot(&chosen);
    assert_eq!(chosen_after.len(), chosen_before.len() + 1);
    assert!(chosen_after.contains_key(&dest));
    let _ = fs::remove_dir_all(&engine);
    let _ = fs::remove_dir_all(&chosen);
}

#[test]
fn a_copy_never_goes_into_the_engine_folder() {
    let engine = engine_with("refuse", &["Tut_One.script"]);
    let folder = engine.join("samples");
    let source = sample_path(&folder, "Tut_One.script").expect("a sample");
    let before = snapshot(&engine);

    assert!(
        copy_sample(
            &source,
            std::slice::from_ref(&engine),
            &folder.join("Copy.script")
        )
        .is_err()
    );
    assert!(
        copy_sample(
            &source,
            std::slice::from_ref(&engine),
            &engine.join("Copy.script")
        )
        .is_err()
    );

    assert_eq!(snapshot(&engine), before);
    let _ = fs::remove_dir_all(&engine);
}

#[cfg(unix)]
#[test]
fn a_link_at_the_copy_path_is_refused() {
    let engine = engine_with("link", &["Tut_One.script"]);
    let source = sample_path(&engine.join("samples"), "Tut_One.script").expect("a sample");
    let chosen = temp_folder("link-target");
    let real = chosen.join("real.script");
    fs::write(&real, "keep").expect("write the real file");
    let dest = chosen.join("link.script");
    std::os::unix::fs::symlink(&real, &dest).expect("make the link");

    assert!(copy_sample(&source, std::slice::from_ref(&engine), &dest).is_err());

    assert_eq!(fs::read(&real).expect("read the real file"), b"keep");
    let _ = fs::remove_dir_all(&engine);
    let _ = fs::remove_dir_all(&chosen);
}
