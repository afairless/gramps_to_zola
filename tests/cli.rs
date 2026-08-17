//! CLI integration tests: verify the binary exists, parses arguments, and
//! runs the pipeline on the minimal fixture.

use std::process::Command;

/// Helper: return the path to the compiled binary.
fn binary() -> Command {
    // assert_cmd::Command::cargo_bin() is more ergonomic, but we use bare
    // Command so the test file compiles without extra dev-dependency imports.
    let bin = assert_cmd::cargo::cargo_bin("gramps_to_zola");
    Command::new(bin)
}

#[test]
fn help_flag_succeeds() {
    // --help prints the usage and exits with 0.
    let output = binary().arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Gramps XML"));
    assert!(stdout.contains("--help"));
}

#[test]
fn version_flag_succeeds() {
    let output = binary().arg("--version").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("0.1.0"));
}

#[test]
fn missing_input_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let output = binary()
        .arg("nonexistent.gramps")
        .arg(tmp.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error"));
}

#[test]
fn full_pipeline_smoke() {
    // Run the full pipeline on the minimal fixture.
    let tmp = tempfile::tempdir().unwrap();
    let input = "tests/fixtures/minimal.gramps";
    let output = binary()
        .arg(input)
        .arg(tmp.path())
        .arg("--no-media")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "pipeline failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Verify key output files exist.
    let content = tmp.path().join("content");
    assert!(content.join("_index.md").exists(), "home page missing");
    assert!(
        content.join("people/_index.md").exists(),
        "people index missing"
    );
    assert!(
        content.join("people/i0000.md").exists(),
        "person page missing"
    );
    assert!(
        content.join("events/_index.md").exists(),
        "events index missing"
    );
    assert!(
        content.join("events/e0000.md").exists(),
        "event page missing"
    );
    assert!(
        content.join("families/_index.md").exists(),
        "families index missing"
    );
    assert!(
        content.join("places/_index.md").exists(),
        "places index missing"
    );
    assert!(
        content.join("sources/_index.md").exists(),
        "sources index missing"
    );
    assert!(
        content.join("repositories/_index.md").exists(),
        "repositories index missing"
    );
    assert!(
        content.join("media/_index.md").exists(),
        "media index missing"
    );
    assert!(
        content.join("notes/_index.md").exists(),
        "notes index missing"
    );
    assert!(
        tmp.path().join("config.toml").exists(),
        "config.toml missing"
    );
    assert!(
        tmp.path().join("templates/person.html").exists(),
        "template missing"
    );
}

#[test]
fn non_empty_dir_errors_without_force() {
    let tmp = tempfile::tempdir().unwrap();
    // Create a file in the output dir to make it non-empty.
    std::fs::write(tmp.path().join("stale.txt"), "x").unwrap();

    let output = binary()
        .arg("tests/fixtures/minimal.gramps")
        .arg(tmp.path())
        .arg("--no-media")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("already exists"));
    assert!(stderr.contains("--force"));
}

#[test]
fn non_empty_dir_succeeds_with_force() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("stale.txt"), "x").unwrap();

    let output = binary()
        .arg("tests/fixtures/minimal.gramps")
        .arg(tmp.path())
        .arg("--no-media")
        .arg("--force")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "pipeline with --force failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
