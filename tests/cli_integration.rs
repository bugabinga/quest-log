//! Integration tests for CLI command parsing and help output.
#![allow(
    clippy::tests_outside_test_module,
    reason = "Integration tests in tests/ are only compiled during cargo test"
)]

//! Integration Tests for Quest Log CLI
//!
//! Tests the CLI commands and their integration.

use std::path::Path;
use std::process::{Command, Output};
use std::str;

fn quest_log_command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_quest-log"))
}

/// Test that the default command runs without error
#[test]
fn test_default_command_help() {
    let output = quest_log_command()
        .arg("--help")
        .output()
        .expect("Failed to execute command");

    let stdout = str::from_utf8(&output.stdout).unwrap();
    let stderr = str::from_utf8(&output.stderr).unwrap();

    // Should show help
    assert!(
        stdout.contains("Usage:") || stderr.contains("Usage:"),
        "Should show usage info. Got stdout: {stdout}, stderr: {stderr}"
    );
}

/// Test that all CLI subcommands are available
#[test]
fn test_cli_subcommands() {
    let output = quest_log_command()
        .arg("--help")
        .output()
        .expect("Failed to execute");

    let combined = format!(
        "{}{}",
        str::from_utf8(&output.stdout).unwrap_or(""),
        str::from_utf8(&output.stderr).unwrap_or("")
    );

    // Should have serve, migrate-only, and editor-password commands
    assert!(combined.contains("serve"), "Should have serve command");
    assert!(
        combined.contains("migrate-only"),
        "Should have migrate-only command"
    );
    assert!(
        combined.contains("editor-password"),
        "Should have editor-password command"
    );
}

fn migrate(data_dir: &Path, require_existing: bool) -> Output {
    let cwd = tempfile::tempdir().unwrap();
    let mut cmd = quest_log_command();
    cmd.current_dir(cwd.path())
        .arg("migrate-only")
        .env("QUEST_LOG_DATA_DIR", data_dir);
    if require_existing {
        cmd.env("QUEST_LOG_REQUIRE_EXISTING_DB", "1");
    } else {
        cmd.env_remove("QUEST_LOG_REQUIRE_EXISTING_DB");
    }
    cmd.output().unwrap()
}

#[test]
fn existing_db_guard_prevents_bootstrap_but_allows_migrations() {
    let root = tempfile::tempdir().unwrap();
    let data_dir = root.path().join("data");
    let db_path = data_dir.join("quests.db");

    let rejected = migrate(&data_dir, true);
    assert!(!rejected.status.success(), "{rejected:?}");
    assert!(!data_dir.exists());

    std::fs::create_dir(&data_dir).unwrap();
    let rejected = migrate(&data_dir, true);
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    assert!(!rejected.status.success(), "{rejected:?}");
    assert!(stderr.contains("QUEST_LOG_REQUIRE_EXISTING_DB"), "{stderr}");
    assert!(stderr.contains(db_path.to_str().unwrap()), "{stderr}");
    assert!(!db_path.exists());

    let bootstrapped = migrate(&data_dir, false);
    assert!(bootstrapped.status.success(), "{bootstrapped:?}");
    assert!(db_path.is_file());

    let reopened = migrate(&data_dir, true);
    assert!(reopened.status.success(), "{reopened:?}");
}

#[test]
fn relative_data_dir_is_rejected() {
    let rejected = migrate(Path::new("relative/data"), false);
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    assert!(!rejected.status.success(), "{rejected:?}");
    assert!(stderr.contains("must be an absolute path"), "{stderr}");
}
