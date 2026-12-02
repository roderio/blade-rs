//! Release configuration that no build or unit test would otherwise catch.

use std::path::Path;
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

// GitHub downloads a remote action, and builds release source archives, with
// `git archive`, which drops `export-ignore` paths. Both need the whole repo.
#[test]
fn release_archives_keep_action_and_sources() {
    let output = Command::new("git")
        .current_dir(root())
        .args([
            "check-attr",
            "export-ignore",
            "--",
            "action.yml",
            "crates/blade-cli/src/main.rs",
            "Cargo.toml",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains(": set"), "export-ignored:\n{text}");
}

// workflow_run also fires for the plan-only Release runs on pull requests.
#[test]
fn action_test_runs_only_after_tag_releases() {
    let workflow =
        std::fs::read_to_string(root().join(".github/workflows/action-test.yml")).unwrap();
    assert!(
        workflow.contains("github.event.workflow_run.event == 'push'"),
        "action-test.yml must skip Release runs from pull requests"
    );
}
