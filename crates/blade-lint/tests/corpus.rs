//! Lints every real-world template in `corpus/files`. Error-severity findings must be
//! listed in `corpus/lint-known.txt` (parse errors are already covered by
//! `known-errors.txt`, so `syntax` is skipped). Warnings are counted, not asserted.
//! Fetch the corpus first with `cargo xtask corpus`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use blade_lint::{Config, LineIndex, Severity, lint};

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn blade_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            blade_files(&path, out);
        } else if path.to_string_lossy().ends_with(".blade.php") {
            out.push(path);
        }
    }
}

fn known() -> BTreeSet<String> {
    fs::read_to_string(corpus_dir().join("lint-known.txt"))
        .unwrap()
        .lines()
        .map(|line| line.split("  #").next().unwrap().trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn corpus_has_no_false_errors() {
    let files_dir = corpus_dir().join("files");
    if !files_dir.is_dir() {
        println!("corpus not fetched; run cargo xtask corpus");
        return;
    }
    let mut files = Vec::new();
    blade_files(&files_dir, &mut files);
    files.sort();

    let config = Config::default();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut errors = BTreeSet::new();
    for path in &files {
        let text = fs::read_to_string(path).unwrap();
        let rel = path
            .strip_prefix(&files_dir)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let index = LineIndex::new(&text);
        for d in lint(&text, &config) {
            *counts.entry(d.rule).or_default() += 1;
            if d.rule == "syntax" {
                continue;
            }
            let (line, _) = index.line_col(&text, d.range.start());
            println!("{rel}:{line}: {}[{}]: {}", d.severity, d.rule, d.message);
            if d.severity == Severity::Error {
                errors.insert(format!("{rel}: {}: {}", d.rule, d.message));
            }
        }
    }
    println!(
        "{} files linted. Findings per rule: {counts:?}",
        files.len()
    );

    let known = known();
    let unexpected: Vec<_> = errors.difference(&known).collect();
    let stale: Vec<_> = known.difference(&errors).collect();
    assert!(
        unexpected.is_empty() && stale.is_empty(),
        "Unexpected lint errors:\n  {unexpected:#?}\nListed in lint-known.txt but no longer found:\n  {stale:#?}"
    );
}
