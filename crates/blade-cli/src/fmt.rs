//! `blade fmt`: formats templates in place, checks them (`--check`), or formats stdin
//! for editors (`--stdin`).

use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use blade_fmt::{Options, Outcome, format};

use crate::files;

pub struct Request<'a> {
    pub paths: &'a [PathBuf],
    pub check: bool,
    pub options: &'a Options,
}

/// Exit codes: 0 done (or nothing to change with `--check`), 1 files would change
/// (`--check`), 2 couldn't run.
pub fn files(request: &Request) -> ExitCode {
    let paths = match files::collect(request.paths) {
        Ok(paths) => paths,
        Err(e) => return crate::fail(&e),
    };
    let (mut changed, mut unchanged, mut skipped, mut failed) = (0usize, 0usize, 0usize, false);
    let mut out = io::stdout().lock();
    for path in &paths {
        let shown = files::display(path);
        let text = match fs::read(path).map(String::from_utf8) {
            Ok(Ok(text)) => text,
            Ok(Err(_)) => {
                eprintln!("error: {shown}: not valid UTF-8");
                failed = true;
                continue;
            }
            Err(e) => {
                eprintln!("error: {shown}: {e}");
                failed = true;
                continue;
            }
        };
        match format(&text, request.options) {
            Outcome::Unchanged => unchanged += 1,
            Outcome::Skipped(why) => {
                skipped += 1;
                eprintln!("{shown}: skipped: {why}");
            }
            Outcome::Formatted(formatted) => {
                changed += 1;
                if request.check {
                    let _ = writeln!(out, "would reformat {shown}");
                } else if let Err(e) = write_atomically(path, &formatted) {
                    eprintln!("error: {shown}: {e}");
                    failed = true;
                }
            }
        }
    }
    let mut line = summary(changed, unchanged, request.check);
    if skipped > 0 {
        line.push_str(&format!(", {skipped} skipped (see above)"));
    }
    let _ = writeln!(out, "{line}");
    if failed {
        ExitCode::from(2)
    } else if request.check && changed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Reads a template from stdin and prints it formatted (or unchanged, if it can't be
/// formatted safely). Nothing else goes to stdout, so editors can use it directly.
pub fn stdin(options: &Options) -> ExitCode {
    let mut bytes = Vec::new();
    if let Err(e) = io::stdin().read_to_end(&mut bytes) {
        return crate::fail(&format!("reading stdin: {e}"));
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return crate::fail("stdin is not valid UTF-8");
    };
    let output = match format(&text, options) {
        Outcome::Formatted(formatted) => formatted,
        Outcome::Unchanged => text,
        Outcome::Skipped(why) => {
            eprintln!("skipped: {why}");
            text
        }
    };
    let mut out = io::stdout().lock();
    match out.write_all(output.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => crate::fail(&format!("writing stdout: {e}")),
    }
}

fn summary(changed: usize, unchanged: usize, check: bool) -> String {
    let files = |n: usize| {
        if n == 1 {
            "1 file".to_string()
        } else {
            format!("{n} files")
        }
    };
    match (changed, check) {
        (0, _) => format!("{} already formatted", files(unchanged)),
        (n, true) => format!(
            "{} would be reformatted, {unchanged} already formatted",
            files(n)
        ),
        (n, false) => format!("formatted {}, {unchanged} already formatted", files(n)),
    }
}

/// Writes to a temporary file next to `path`, then renames it over `path`, so an
/// interrupted run never leaves a half-written template.
fn write_atomically(path: &std::path::Path, contents: &str) -> io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.blade-fmt-{}", std::process::id()));
    fs::write(&temp, contents)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}
