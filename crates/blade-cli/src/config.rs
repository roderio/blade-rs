//! `blade.toml`:
//!
//! ```toml
//! [lint.rules]
//! raw-echo = "off"     # "error" | "warning" | "off"
//!
//! [fmt]
//! indent-width = 4
//! use-tabs = false
//! line-width = 120
//! wrap-attributes = true
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use blade_fmt::Options;
use blade_lint::{Config, Level};
use serde::Deserialize;

/// Everything `blade.toml` configures.
#[derive(Default)]
pub struct Settings {
    pub lint: Config,
    pub fmt: Options,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    lint: LintSection,
    #[serde(default)]
    fmt: FmtSection,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct LintSection {
    #[serde(default)]
    rules: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct FmtSection {
    indent_width: Option<usize>,
    use_tabs: Option<bool>,
    line_width: Option<usize>,
    wrap_attributes: Option<bool>,
}

/// Loads `explicit` (which must exist), or `./blade.toml` if there is one, or the
/// defaults.
pub fn load(explicit: Option<&Path>) -> Result<Settings, String> {
    let path = match explicit {
        Some(path) => path.to_path_buf(),
        None => {
            let path = PathBuf::from("blade.toml");
            if !path.is_file() {
                return Ok(Settings::default());
            }
            path
        }
    };
    let shown = path.display();
    let text = fs::read_to_string(&path).map_err(|e| format!("{shown}: {e}"))?;
    let file: File = toml::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;

    let mut settings = Settings::default();
    for (rule, level) in &file.lint.rules {
        let level: Level = level
            .parse()
            .map_err(|e| format!("{shown}: [lint.rules] {rule}: {e}"))?;
        settings
            .lint
            .set(rule, level)
            .map_err(|e| format!("{shown}: [lint.rules]: {e}"))?;
    }

    let fmt = &mut settings.fmt;
    let section = file.fmt;
    if let Some(width) = section.indent_width {
        if !(1..=16).contains(&width) {
            return Err(format!("{shown}: [fmt] indent-width must be 1 to 16"));
        }
        fmt.indent_width = width;
    }
    if let Some(tabs) = section.use_tabs {
        fmt.use_tabs = tabs;
    }
    if let Some(width) = section.line_width {
        if width < 40 {
            return Err(format!("{shown}: [fmt] line-width must be at least 40"));
        }
        fmt.line_width = width;
    }
    if let Some(wrap) = section.wrap_attributes {
        fmt.wrap_attributes = wrap;
    }
    Ok(settings)
}
