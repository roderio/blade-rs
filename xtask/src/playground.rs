//! `cargo xtask playground`: builds `blade-wasm` and generates the JS glue into
//! `playground/pkg` with `wasm-bindgen`.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, bail};
use serde::Deserialize;

#[derive(Deserialize)]
struct Lock {
    package: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
}

/// The version of `name` in a `Cargo.lock`, if it's there.
pub fn locked_version(lock: &str, name: &str) -> Option<String> {
    let lock: Lock = toml::from_str(lock).ok()?;
    lock.package
        .into_iter()
        .find(|p| p.name == name)
        .map(|p| p.version)
}

pub fn run(root: &Path) -> anyhow::Result<()> {
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).context("reading Cargo.lock")?;
    let wanted =
        locked_version(&lock, "wasm-bindgen").context("wasm-bindgen is not in Cargo.lock")?;
    let install = format!("cargo install wasm-bindgen-cli --version {wanted} --locked");

    // The CLI writes JS glue that only matches the crate version it was built with.
    let output = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .with_context(|| format!("wasm-bindgen CLI not found; install it with: {install}"))?;
    let found = String::from_utf8_lossy(&output.stdout);
    let found = found.split_whitespace().nth(1).unwrap_or("").to_string();
    if found != wanted {
        bail!("wasm-bindgen CLI is {found}, but Cargo.lock has {wanted}; run: {install}");
    }

    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args([
            "build",
            "-p",
            "blade-wasm",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
        ])
        .status()?;
    if !status.success() {
        bail!(
            "building blade-wasm failed (is the target installed? rustup target add wasm32-unknown-unknown)"
        );
    }

    let wasm = root.join("target/wasm32-unknown-unknown/release/blade_wasm.wasm");
    let out_dir = root.join("playground/pkg");
    let status = Command::new("wasm-bindgen")
        .args(["--target", "web", "--no-typescript", "--out-dir"])
        .arg(&out_dir)
        .arg(&wasm)
        .status()?;
    if !status.success() {
        bail!("wasm-bindgen failed");
    }
    println!("playground built: {}", out_dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_bindgen_version_from_lock() {
        let lock = r#"
version = 4

[[package]]
name = "wasm-bindgen"
version = "0.2.130"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "wasm-bindgen-macro"
version = "0.2.130"
"#;
        assert_eq!(
            locked_version(lock, "wasm-bindgen").as_deref(),
            Some("0.2.130")
        );
        assert_eq!(locked_version(lock, "missing"), None);
    }
}
