//! Copy `.blade.php` files out of an upstream checkout, byte for byte.

use std::fs;
use std::path::Path;

use anyhow::{Context, bail};

/// Replace `dest` with every `*.blade.php` file found under `include` dirs of `checkout`,
/// keeping paths relative to `checkout`. Files are copied as raw bytes (CRLF survives).
/// Returns the number of files copied; errors if there are none.
pub fn collect_blade_files(
    checkout: &Path,
    include: &[String],
    dest: &Path,
) -> anyhow::Result<usize> {
    if dest.exists() {
        fs::remove_dir_all(dest).with_context(|| format!("clearing {}", dest.display()))?;
    }
    let mut count = 0;
    for dir in include {
        let root = checkout.join(dir);
        if !root.is_dir() {
            bail!(
                "include directory `{dir}` not found in {}",
                checkout.display()
            );
        }
        count += copy_tree(checkout, &root, dest)?;
    }
    if count == 0 {
        bail!(
            "no .blade.php files found under {include:?} in {}",
            checkout.display()
        );
    }
    Ok(count)
}

fn copy_tree(checkout: &Path, dir: &Path, dest: &Path) -> anyhow::Result<usize> {
    let mut count = 0;
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            count += copy_tree(checkout, &path, dest)?;
        } else if path.to_string_lossy().ends_with(".blade.php") {
            let target = dest.join(path.strip_prefix(checkout)?);
            fs::create_dir_all(target.parent().expect("target has a parent"))?;
            fs::copy(&path, &target).with_context(|| format!("copying {}", path.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let checkout = tmp.path().join("checkout");
        let dest = tmp.path().join("out");
        write(&checkout, "views/a/x.blade.php", b"<p>a</p>\n");
        write(&checkout, "views/b/x.blade.php", b"<p>b</p>\n");
        write(&checkout, "views/notes.php", b"<?php\n");
        (tmp, checkout, dest)
    }

    #[test]
    fn collect_preserves_relative_paths() {
        let (_tmp, checkout, dest) = setup();
        let n = collect_blade_files(&checkout, &["views".into()], &dest).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            fs::read(dest.join("views/a/x.blade.php")).unwrap(),
            b"<p>a</p>\n"
        );
        assert_eq!(
            fs::read(dest.join("views/b/x.blade.php")).unwrap(),
            b"<p>b</p>\n"
        );
        assert!(!dest.join("views/notes.php").exists());
    }

    #[test]
    fn collect_preserves_crlf_bytes() {
        let (_tmp, checkout, dest) = setup();
        let crlf = b"<div>\r\n@if($a)\r\n@endif\r\n</div>\r\n";
        write(&checkout, "views/crlf.blade.php", crlf);
        collect_blade_files(&checkout, &["views".into()], &dest).unwrap();
        assert_eq!(fs::read(dest.join("views/crlf.blade.php")).unwrap(), crlf);
    }

    #[test]
    fn collect_twice_is_identical() {
        let (_tmp, checkout, dest) = setup();
        let include = ["views".to_string()];
        assert_eq!(collect_blade_files(&checkout, &include, &dest).unwrap(), 2);
        assert_eq!(collect_blade_files(&checkout, &include, &dest).unwrap(), 2);
        fs::remove_file(checkout.join("views/b/x.blade.php")).unwrap();
        assert_eq!(collect_blade_files(&checkout, &include, &dest).unwrap(), 1);
        assert!(!dest.join("views/b/x.blade.php").exists());
    }

    #[test]
    fn collect_errors_when_no_blade_files() {
        let tmp = tempfile::tempdir().unwrap();
        let checkout = tmp.path().join("checkout");
        write(&checkout, "views/notes.php", b"<?php\n");
        let err =
            collect_blade_files(&checkout, &["views".into()], &tmp.path().join("out")).unwrap_err();
        assert!(err.to_string().contains("no .blade.php"), "{err}");
    }
}
