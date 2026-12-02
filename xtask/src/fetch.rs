//! Clone or update one upstream repo at its pinned commit.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail};

use crate::sources::Source;

/// Make `cache/<name>` a checkout of `source.repo` at `source.rev`, limited to the
/// `include` directories. Reuses an existing clone, so re-running is cheap.
pub fn ensure_checkout(source: &Source, cache: &Path) -> anyhow::Result<PathBuf> {
    let url = format!("https://github.com/{}", source.repo);
    checkout_at(&url, &source.name, &source.rev, &source.include, cache)
}

fn checkout_at(
    url: &str,
    name: &str,
    rev: &str,
    include: &[String],
    cache: &Path,
) -> anyhow::Result<PathBuf> {
    let dir = cache.join(name);
    if !dir.join(".git").exists() {
        std::fs::create_dir_all(cache)?;
        git(
            cache,
            &[
                // Keep upstream bytes exactly: no CRLF conversion on Windows.
                "-c",
                "core.autocrlf=false",
                "clone",
                "--quiet",
                "--filter=blob:none",
                "--no-checkout",
                "--config",
                "core.autocrlf=false",
                "--config",
                "core.longpaths=true",
                url,
                name,
            ],
        )?;
    }
    let mut sparse = vec!["sparse-checkout", "set"];
    sparse.extend(include.iter().map(String::as_str));
    git(&dir, &sparse)?;
    git(
        &dir,
        &["fetch", "--quiet", "--filter=blob:none", "origin", rev],
    )?;
    // Upstream `.gitattributes` (e.g. `* text=auto`) would still convert line endings on
    // checkout. `info/attributes` takes precedence over them, so switch every conversion off.
    let info = dir.join(".git").join("info");
    std::fs::create_dir_all(&info)?;
    std::fs::write(
        info.join("attributes"),
        "* -text !eol -filter -ident !working-tree-encoding\n",
    )?;
    // Drop the index so files from an earlier (converted) checkout are rewritten too.
    let index = dir.join(".git").join("index");
    if index.exists() {
        std::fs::remove_file(&index)?;
    }
    git(&dir, &["checkout", "--quiet", "--force", rev])?;
    // Without the old index git can't tell which files the previous rev had, so anything
    // upstream deleted since then is left behind as untracked. Remove it.
    git(&dir, &["clean", "-ffdxq"])?;
    Ok(dir)
}

fn git(cwd: &Path, args: &[&str]) -> anyhow::Result<()> {
    let status = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .status()
        .with_context(|| format!("running git {args:?}"))?;
    if !status.success() {
        bail!("git {args:?} failed in {}", cwd.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLADE_LF: &str = "@if($a)\n<p>a</p>\n@endif\n";

    fn commit(repo: &Path, msg: &str) -> String {
        run(repo, &["add", "-A"]);
        run(
            repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "--quiet",
                "-m",
                msg,
            ],
        );
        run(repo, &["rev-parse", "HEAD"])
    }

    fn file_url(path: &Path) -> String {
        format!("file://{}", path.display()).replace('\\', "/")
    }

    /// Moving a source to a newer rev must not leave behind files that upstream deleted.
    #[test]
    fn checkout_drops_files_deleted_upstream() {
        let tmp = tempfile::tempdir().unwrap();
        let upstream = tmp.path().join("upstream");
        std::fs::create_dir_all(upstream.join("views")).unwrap();
        run(&upstream, &["init", "--quiet"]);
        std::fs::write(upstream.join("views/a.blade.php"), BLADE_LF).unwrap();
        std::fs::write(upstream.join("views/b.blade.php"), BLADE_LF).unwrap();
        let old = commit(&upstream, "old");
        std::fs::remove_file(upstream.join("views/b.blade.php")).unwrap();
        let new = commit(&upstream, "new");
        let cache = tmp.path().join("cache");
        let url = file_url(&upstream);
        let include = ["views".to_string()];

        checkout_at(&url, "fixture", &old, &include, &cache).unwrap();
        let dir = checkout_at(&url, "fixture", &new, &include, &cache).unwrap();

        assert!(dir.join("views/a.blade.php").exists());
        assert!(!dir.join("views/b.blade.php").exists());
    }

    fn run(cwd: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(cwd)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// Upstream repos can carry `.gitattributes` that convert line endings on checkout
    /// (BookStack has `* text=auto`, which becomes CRLF on Windows). The checkout must
    /// still hold the committed bytes exactly.
    #[test]
    fn checkout_ignores_upstream_line_ending_attributes() {
        let tmp = tempfile::tempdir().unwrap();
        let upstream = tmp.path().join("upstream");
        std::fs::create_dir_all(upstream.join("views")).unwrap();
        run(&upstream, &["init", "--quiet"]);
        std::fs::write(
            upstream.join(".gitattributes"),
            "*.blade.php text eol=crlf\n",
        )
        .unwrap();
        std::fs::write(upstream.join("views/a.blade.php"), BLADE_LF).unwrap();
        run(&upstream, &["add", "."]);
        run(
            &upstream,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "--quiet",
                "-m",
                "fixture",
            ],
        );
        let rev = run(&upstream, &["rev-parse", "HEAD"]);
        let url = file_url(&upstream);

        let dir = checkout_at(
            &url,
            "fixture",
            &rev,
            &["views".into()],
            &tmp.path().join("cache"),
        )
        .unwrap();

        assert_eq!(
            std::fs::read(dir.join("views/a.blade.php")).unwrap(),
            BLADE_LF.as_bytes()
        );
    }
}
