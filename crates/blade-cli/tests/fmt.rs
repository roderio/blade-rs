//! `blade fmt` end to end.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

fn tree(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn fmt(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::cargo_bin("blade")
        .unwrap()
        .current_dir(dir)
        .arg("fmt")
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

const MESSY: &str = "<div>\n<p>{{$x}}</p>\n</div>\n";
const TIDY: &str = "<div>\n    <p>{{ $x }}</p>\n</div>\n";

#[test]
fn formats_files_in_place() {
    let dir = tree(&[("a.blade.php", MESSY), ("b.blade.php", TIDY)]);
    let (code, out, _) = fmt(dir.path(), &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.blade.php")).unwrap(),
        TIDY
    );
    assert!(
        out.contains("formatted 1 file, 1 already formatted"),
        "{out}"
    );
}

#[test]
fn check_never_writes_and_fails_on_changes() {
    let dir = tree(&[("a.blade.php", MESSY)]);
    let (code, out, _) = fmt(dir.path(), &["--check"]);
    assert_eq!(code, 1);
    assert!(out.contains("would reformat a.blade.php"), "{out}");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.blade.php")).unwrap(),
        MESSY
    );

    let dir = tree(&[("a.blade.php", TIDY)]);
    let (code, out, _) = fmt(dir.path(), &["--check"]);
    assert_eq!(code, 0);
    assert!(out.contains("1 file already formatted"), "{out}");
}

#[test]
fn stdin_prints_exactly_the_formatted_text() {
    let dir = tree(&[]);
    let output = Command::cargo_bin("blade")
        .unwrap()
        .current_dir(dir.path())
        .args(["fmt", "--stdin"])
        .write_stdin(MESSY)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), TIDY);
}

#[test]
fn config_sets_indentation() {
    let dir = tree(&[
        ("blade.toml", "[fmt]\nindent-width = 2\n"),
        ("a.blade.php", MESSY),
    ]);
    fmt(dir.path(), &[]);
    assert_eq!(
        fs::read_to_string(dir.path().join("a.blade.php")).unwrap(),
        "<div>\n  <p>{{ $x }}</p>\n</div>\n"
    );
}

#[test]
fn bad_fmt_config_is_exit_2() {
    let dir = tree(&[
        ("blade.toml", "[fmt]\nindent = 2\n"),
        ("a.blade.php", MESSY),
    ]);
    let (code, _, err) = fmt(dir.path(), &[]);
    assert_eq!(code, 2);
    assert!(err.contains("indent"), "{err}");
}

#[test]
fn syntax_errors_are_left_alone() {
    let dir = tree(&[("a.blade.php", "@if($a)\n<p>{{$x}}</p>\n")]);
    let (code, _, err) = fmt(dir.path(), &[]);
    assert_eq!(code, 0);
    assert!(err.contains("a.blade.php: skipped"), "{err}");
    let (_, out, _) = fmt(dir.path(), &["--check"]);
    assert!(out.contains("1 skipped"), "{out}");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.blade.php")).unwrap(),
        "@if($a)\n<p>{{$x}}</p>\n"
    );
}
