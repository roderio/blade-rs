//! Formats every real-world template in `corpus/files`: no panics, formatting twice
//! changes nothing, and the safety guard never has to fall back. Templates with
//! syntax errors are skipped by design. Fetch the corpus first with `cargo xtask corpus`.

use std::fs;
use std::path::{Path, PathBuf};

use blade_fmt::{Options, Outcome, format};

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/files")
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

#[test]
fn corpus_formats_safely_and_idempotently() {
    let dir = corpus_dir();
    if !dir.is_dir() {
        println!("corpus not fetched; run cargo xtask corpus");
        return;
    }
    let mut files = Vec::new();
    blade_files(&dir, &mut files);
    files.sort();

    let options = Options::default();
    let (mut unchanged, mut formatted, mut syntax_errors) = (0, 0, 0);
    let mut unsafe_skips = Vec::new();
    let mut not_idempotent = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).unwrap();
        let rel = path.strip_prefix(&dir).unwrap().display().to_string();
        match format(&text, &options) {
            Outcome::Unchanged => unchanged += 1,
            Outcome::Formatted(out) => {
                formatted += 1;
                if format(&out, &options) != Outcome::Unchanged {
                    not_idempotent.push(rel);
                }
            }
            Outcome::Skipped(why) if why.contains("syntax errors") => syntax_errors += 1,
            Outcome::Skipped(why) => unsafe_skips.push(format!("{rel}: {why}")),
        }
    }
    println!(
        "{} files: {formatted} formatted, {unchanged} already formatted, {syntax_errors} skipped for syntax errors, {} unsafe skips, {} not idempotent",
        files.len(),
        unsafe_skips.len(),
        not_idempotent.len()
    );
    assert!(
        unsafe_skips.is_empty() && not_idempotent.is_empty(),
        "unsafe skips: {unsafe_skips:#?}\nnot idempotent: {not_idempotent:#?}"
    );
}
