use std::fs;
use std::path::Path;

use fur_serde::furnace::{parse_fui, parse_fur};

fn fixtures(dir: &str, ext: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some(ext) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn parse_all_fur_fixtures() {
    let mut failures = Vec::new();
    let files = fixtures("tests/fixtures", "fur");
    assert!(!files.is_empty(), "no .fur fixtures found");
    for path in &files {
        let data = fs::read(path).unwrap();
        if let Err(err) = parse_fur(&data) {
            failures.push(format!("{}: {err}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "failed .fur fixtures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn parse_all_fur_subdir_fixtures() {
    let mut failures = Vec::new();
    let files = fixtures("tests/fixtures/fur", "fur");
    assert!(!files.is_empty(), "no .fur fixtures found");
    for path in &files {
        let data = fs::read(path).unwrap();
        if let Err(err) = parse_fur(&data) {
            failures.push(format!("{}: {err}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "failed .fur fixtures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn parse_all_fui_fixtures() {
    let mut failures = Vec::new();
    let files = fixtures("tests/fixtures/fui", "fui");
    assert!(!files.is_empty(), "no .fui fixtures found");
    for path in &files {
        let data = fs::read(path).unwrap();
        if let Err(err) = parse_fui(&data, 0) {
            failures.push(format!("{}: {err}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "failed .fui fixtures:\n{}",
        failures.join("\n")
    );
}
