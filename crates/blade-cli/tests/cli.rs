use assert_cmd::Command;

#[test]
fn version_flag_prints_name_and_version() {
    Command::cargo_bin("blade")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout("blade 0.1.1\n");
}
