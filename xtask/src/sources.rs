//! `corpus/sources.toml`: which upstream repos make up the corpus.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, bail};
use serde::Deserialize;

/// SPDX ids we accept for corpus sources.
pub const ALLOWED_LICENSES: &[&str] = &["MIT", "Apache-2.0", "BSD-3-Clause"];

#[derive(Debug, Deserialize)]
pub struct Source {
    pub name: String,
    /// GitHub "owner/name".
    pub repo: String,
    /// Full 40-character commit SHA.
    pub rev: String,
    pub license: String,
    /// Repo-relative directories to collect `.blade.php` files from.
    pub include: Vec<String>,
}

#[derive(Deserialize)]
struct SourcesFile {
    source: Vec<Source>,
}

/// Parse and validate `sources.toml`. Fails before any network work if an entry is unusable.
pub fn load_sources(path: &Path) -> anyhow::Result<Vec<Source>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let file: SourcesFile =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;

    let mut seen = HashSet::new();
    for s in &file.source {
        // `name` becomes a directory under corpus/.cache and corpus/files, which we delete
        // and run git in, so it must be one plain path segment.
        if !is_safe_name(&s.name) {
            bail!("source name `{}` must match [a-z0-9][a-z0-9._-]*", s.name);
        }
        if !is_github_repo(&s.repo) {
            bail!(
                "source `{}`: repo must be \"owner/name\", got `{}`",
                s.name,
                s.repo
            );
        }
        if let Some(bad) = s.include.iter().find(|i| !is_safe_include(i)) {
            bail!(
                "source `{}`: include `{bad}` must be a relative path inside the repo (no `..`, no leading `-` or `/`)",
                s.name
            );
        }
        if !seen.insert(s.name.as_str()) {
            bail!("duplicate source name `{}`", s.name);
        }
        if !ALLOWED_LICENSES.contains(&s.license.as_str()) {
            bail!(
                "source `{}`: license `{}` is not one of {:?}",
                s.name,
                s.license,
                ALLOWED_LICENSES
            );
        }
        if s.rev.len() != 40 || !s.rev.chars().all(|c| c.is_ascii_hexdigit()) {
            bail!(
                "source `{}`: rev must be a full 40-character commit SHA, got `{}`",
                s.name,
                s.rev
            );
        }
        if s.include.is_empty() {
            bail!(
                "source `{}`: include must list at least one directory",
                s.name
            );
        }
    }
    Ok(file.source)
}

fn is_safe_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn is_github_repo(repo: &str) -> bool {
    let part_ok = |p: &str| {
        !p.is_empty()
            && !p.starts_with(['-', '.'])
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    matches!(repo.split_once('/'), Some((owner, name)) if part_ok(owner) && part_ok(name))
}

fn is_safe_include(include: &str) -> bool {
    !include.is_empty()
        && !include.starts_with(['-', '/', '\\'])
        && !include.contains(':')
        && include.split(['/', '\\']).all(|seg| seg != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA_A: &str = "0123456789abcdef0123456789abcdef01234567";
    const SHA_B: &str = "89abcdef0123456789abcdef0123456789abcdef";

    fn entry(name: &str, rev: &str, license: &str) -> String {
        format!(
            "[[source]]\nname = \"{name}\"\nrepo = \"owner/{name}\"\nrev = \"{rev}\"\nlicense = \"{license}\"\ninclude = [\"views\"]\n\n"
        )
    }

    fn load(toml: &str) -> anyhow::Result<Vec<Source>> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sources.toml");
        std::fs::write(&path, toml).unwrap();
        load_sources(&path)
    }

    #[test]
    fn load_accepts_valid_file() {
        let toml = entry("one", SHA_A, "MIT") + &entry("two", SHA_B, "Apache-2.0");
        let sources = load(&toml).unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].name, "one");
        assert_eq!(sources[0].repo, "owner/one");
        assert_eq!(sources[0].rev, SHA_A);
        assert_eq!(sources[1].license, "Apache-2.0");
        assert_eq!(sources[1].include, vec!["views".to_string()]);
    }

    #[test]
    fn load_rejects_unknown_license() {
        let err = load(&entry("one", SHA_A, "GPL-3.0")).unwrap_err();
        assert!(err.to_string().contains("license"), "{err}");
    }

    #[test]
    fn load_rejects_short_rev() {
        let err = load(&entry("one", "abc123", "MIT")).unwrap_err();
        assert!(err.to_string().contains("rev"), "{err}");
    }

    fn custom(name: &str, repo: &str, include: &str) -> String {
        format!(
            "[[source]]
name = \"{name}\"
repo = \"{repo}\"
rev = \"{SHA_A}\"
license = \"MIT\"
include = [\"{include}\"]
"
        )
    }

    #[test]
    fn load_rejects_unsafe_name() {
        for name in ["../..", "a/b", "", "-x", "UPPER"] {
            let err = load(&custom(name, "owner/repo", "views")).unwrap_err();
            assert!(err.to_string().contains("name"), "{name:?}: {err}");
        }
    }

    #[test]
    fn load_rejects_bad_repo() {
        for repo in ["not-a-repo", "a/b/c", "/repo", "owner/", "-o/r"] {
            let err = load(&custom("one", repo, "views")).unwrap_err();
            assert!(err.to_string().contains("repo"), "{repo:?}: {err}");
        }
    }

    #[test]
    fn load_rejects_unsafe_include() {
        for include in ["../x", "views/../../x", "-x", "/abs", "C:/abs", ""] {
            let err = load(&custom("one", "owner/repo", include)).unwrap_err();
            assert!(err.to_string().contains("include"), "{include:?}: {err}");
        }
    }

    #[test]
    fn load_rejects_duplicate_names() {
        let toml = entry("one", SHA_A, "MIT") + &entry("one", SHA_B, "MIT");
        let err = load(&toml).unwrap_err();
        assert!(err.to_string().contains("duplicate"), "{err}");
    }
}
