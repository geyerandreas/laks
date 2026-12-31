//! Subprocess-level tests for the real `laks` CLI binary: `config init`,
//! `config show`, and (for the `start` subcommand) config-file/env/default
//! precedence, run against `env!("CARGO_BIN_EXE_laks")` rather than calling
//! library functions directly, so these exercise exactly what an operator
//! would run.
use std::{
    io::{BufRead, BufReader, Read},
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use laks_settings::settings::Settings;

const fn laks_binary() -> &'static str {
    env!("CARGO_BIN_EXE_laks")
}

/// Kills the wrapped child on drop so a panicking assertion never leaves a
/// `laks start` subprocess (bound to a real port) running after the test.
struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn write_default_settings_file(path: &Path, mutate: impl FnOnce(&mut Settings)) {
    let mut settings = Settings::default();
    mutate(&mut settings);
    let toml = toml::to_string_pretty(&settings).expect("serialize settings to TOML");
    std::fs::write(path, toml).expect("write settings file");
}

// ---------------------------------------------------------------------------
// `laks config init`
// ---------------------------------------------------------------------------

#[test]
fn config_init_creates_a_file_matching_settings_default() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let output = temp_dir.path().join("laks.toml");

    let status = Command::new(laks_binary())
        .args(["config", "init", "--output", output.to_str().unwrap()])
        .status()
        .expect("run `laks config init`");
    assert!(status.success(), "config init should succeed");

    let written = std::fs::read_to_string(&output).expect("read generated config");
    let expected =
        toml::to_string_pretty(&Settings::default()).expect("serialize default settings");
    assert_eq!(
        written, expected,
        "a freshly initialized config file must match Settings::default()"
    );
}

#[test]
fn config_init_without_force_does_not_overwrite_an_existing_file() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let output = temp_dir.path().join("laks.toml");
    std::fs::write(&output, "# pre-existing sentinel content\n").expect("seed existing file");

    let result = Command::new(laks_binary())
        .args(["config", "init", "--output", output.to_str().unwrap()])
        .output()
        .expect("run `laks config init` without --force");

    assert!(
        !result.status.success(),
        "init must refuse to overwrite an existing file without --force"
    );
    let content = std::fs::read_to_string(&output).expect("read file after refused init");
    assert_eq!(
        content, "# pre-existing sentinel content\n",
        "the existing file must be left untouched when --force is omitted"
    );
}

#[test]
fn config_init_with_force_overwrites_an_existing_file() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let output = temp_dir.path().join("laks.toml");
    std::fs::write(&output, "# pre-existing sentinel content\n").expect("seed existing file");

    let status = Command::new(laks_binary())
        .args([
            "config",
            "init",
            "--output",
            output.to_str().unwrap(),
            "--force",
        ])
        .status()
        .expect("run `laks config init --force`");
    assert!(status.success(), "init --force should succeed");

    let content = std::fs::read_to_string(&output).expect("read overwritten file");
    assert_ne!(
        content, "# pre-existing sentinel content\n",
        "--force must overwrite the pre-existing file"
    );
}

// ---------------------------------------------------------------------------
// `laks config show` — precedence between an explicit file and defaults/env
// ---------------------------------------------------------------------------

#[test]
fn config_show_reflects_values_from_an_explicit_config_file() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let config_path = temp_dir.path().join("custom.toml");
    write_default_settings_file(&config_path, |settings| {
        settings.setup.admin_email = laks_common::email_address::EmailAddress::new_unchecked(
            "custom@example.com".to_owned(),
        );
    });

    let output = Command::new(laks_binary())
        .args(["config", "show", "--config", config_path.to_str().unwrap()])
        .output()
        .expect("run `laks config show`");
    assert!(output.status.success(), "config show should succeed");
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    assert!(
        stdout.contains("custom@example.com"),
        "an explicit config file's values must take precedence over defaults, got:\n{stdout}"
    );
}

#[test]
fn config_show_uses_the_default_admin_password_env_var_only_when_no_file_is_given() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    // Point --config at a file that does not exist: `Settings::load_from`
    // falls back to `Settings::default()`, which is where
    // `LAKS_ADMIN_PASSWORD` is actually read (`Setup::default()`).
    let missing_config = temp_dir.path().join("does-not-exist.toml");

    let output = Command::new(laks_binary())
        .args([
            "config",
            "show",
            "--config",
            missing_config.to_str().unwrap(),
        ])
        .env("LAKS_ADMIN_PASSWORD", "env-only-password")
        .output()
        .expect("run `laks config show` with LAKS_ADMIN_PASSWORD set");
    assert!(output.status.success(), "config show should succeed");
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    assert!(
        !stdout.contains("env-only-password"),
        "config show must never serialize the resolved admin password, got:\n{stdout}"
    );
}

#[test]
fn config_show_file_value_takes_precedence_over_the_admin_password_env_var() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let config_path = temp_dir.path().join("custom.toml");
    write_default_settings_file(&config_path, |settings| {
        settings.setup.admin_password = "file-password".to_owned();
    });

    let output = Command::new(laks_binary())
        .args(["config", "show", "--config", config_path.to_str().unwrap()])
        .env("LAKS_ADMIN_PASSWORD", "env-password-should-be-overridden")
        .output()
        .expect("run `laks config show` with both a file and the env var set");
    assert!(output.status.success(), "config show should succeed");
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    assert!(
        !stdout.contains("file-password"),
        "config show must never serialize a file-sourced admin password, got:\n{stdout}"
    );
    assert!(
        !stdout.contains("env-password-should-be-overridden"),
        "the env var must not leak into a config file's resolved admin_password, got:\n{stdout}"
    );
}

/// KNOWN BUG (found by this test, not fixed here per tests-first scope):
/// `crates/settings/src/cli.rs::show_config` calls
/// `Settings::load_from(config).unwrap_or_default()`. `load_from` itself
/// correctly distinguishes "file missing" (falls back to defaults, which is
/// desired and covered above) from "file present but malformed" (returns
/// `Err`, per `load_from_malformed_toml_is_an_error` in
/// `crates/settings/src/settings.rs`). But `unwrap_or_default()` here
/// discards that `Err` too, so a config file the user believes they
/// configured, but which actually fails to parse (typo, bad syntax, wrong
/// type for a field, ...), is silently replaced by
/// `Settings::default()` with **no diagnostic whatsoever** — `config show`
/// reports success and prints default values as if they came from the
/// user's file. The same `unwrap_or_default()` pattern is duplicated for
/// the `start` subcommand in `parse_cli()`'s `Commands::Start` arm (see
/// `malformed_config_file_is_silently_ignored_by_start_instead_of_reported`
/// below), so a production deployment with a broken config file would
/// silently run with default settings (including the default admin
/// account) instead of failing fast. This test asserts the desired
/// behavior (a malformed file should cause `config show` to fail loudly)
/// and fails today because the command still exits successfully.
#[test]
fn config_show_malformed_file_is_silently_ignored_instead_of_reported() {
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let config_path = temp_dir.path().join("malformed.toml");
    std::fs::write(&config_path, "this is not : valid [ toml")
        .expect("write malformed config file");

    let output = Command::new(laks_binary())
        .args(["config", "show", "--config", config_path.to_str().unwrap()])
        .output()
        .expect("run `laks config show` against a malformed file");

    assert!(
        !output.status.success(),
        "a malformed config file must cause `config show` to fail instead of silently printing \
         defaults (stdout was:\n{})",
        String::from_utf8_lossy(&output.stdout)
    );
}

// ---------------------------------------------------------------------------
// `laks start` — same malformed-config swallowing bug, at the server boot
// boundary. Guarded against the (fixed, default) port already being in use
// in a shared environment, since a malformed config makes `local.port`
// unconfigurable (everything falls back to `Settings::default()`).
// ---------------------------------------------------------------------------

fn default_port_is_available() -> bool {
    // `laks_settings::local` is a private module, so `Local` can only be
    // reached through the public `Settings::local` field, not named
    // directly.
    let default_local = Settings::default().local;
    TcpListener::bind((default_local.ip, default_local.port)).is_ok()
}

/// Waits for either the server's "started on http://..." stdout line, or
/// the process exiting/panicking first (e.g. because the default port
/// turned out to be unavailable despite the pre-check above).
fn wait_for_boot_line_or_exit(child: &mut Child) -> Option<String> {
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut line = String::new();
    while Instant::now() < deadline {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return None,
            Ok(_) => {
                if let Some(address) = line.strip_prefix("The server has been started on ") {
                    // Keep draining stdout in the background so the child
                    // never blocks on a full pipe buffer for the rest of
                    // the test.
                    std::thread::spawn(move || {
                        let mut sink = [0_u8; 4096];
                        while reader.read(&mut sink).unwrap_or(0) > 0 {}
                    });
                    return Some(address.trim().to_owned());
                }
            }
            Err(_) => return None,
        }
        if let Ok(Some(_)) = child.try_wait() {
            return None;
        }
    }
    None
}

#[test]
fn malformed_config_file_is_silently_ignored_by_start_instead_of_reported() {
    if !default_port_is_available() {
        eprintln!(
            "SKIPPING malformed_config_file_is_silently_ignored_by_start_instead_of_reported: \
             the default laks port/address is already in use in this environment. This test \
             cannot pick an alternate port because a malformed config file makes every setting, \
             including `local.port`, fall back to Settings::default()."
        );
        return;
    }

    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let config_path = temp_dir.path().join("malformed.toml");
    std::fs::write(&config_path, "this is not : valid [ toml")
        .expect("write malformed config file");

    let mut child = ChildGuard(
        Command::new(laks_binary())
            .args(["--config", config_path.to_str().unwrap(), "start"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn `laks start`"),
    );

    let boot_line = wait_for_boot_line_or_exit(&mut child.0);

    // KNOWN BUG: today the server boots successfully (boot_line is Some)
    // despite the config file being unparsable, silently using
    // Settings::default() (including the default admin account) with no
    // indication to the operator that their config file was ignored. The
    // desired behavior is that `start` refuses to boot (or at least logs
    // the parse failure) instead of silently serving traffic under
    // defaults, so this asserts boot_line is None and fails today.
    assert!(
        boot_line.is_none(),
        "a malformed config file must prevent `start` from silently booting under default \
         settings; it booted anyway at {boot_line:?}"
    );
}
