//! Runs the real `tg_alert_bot` binary. A closed local proxy keeps every test offline.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use superguard_keeper::telegram_runner::{save_state_atomic, PersistedState};

fn bot_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tg_alert_bot"));
    command
        .env("TELEGRAM_BOT_TOKEN", "1:SYNTHETIC")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env_remove("SUPERGUARD_STATE_PATH")
        .current_dir(std::env::temp_dir());
    command
}

fn temp_state_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("superguard-cli-test-{label}-{}.json", std::process::id()))
}

fn assert_timestamped(line: &str) {
    let stamp = line
        .strip_prefix("ts=")
        .and_then(|rest| rest.split(' ').next())
        .unwrap_or_default();
    assert!(
        stamp.len() == 20 && stamp.starts_with("20") && stamp.ends_with('Z'),
        "log line has no timestamp: {line}"
    );
}

#[test]
fn test_unknown_or_incomplete_options_are_rejected() {
    for args in [vec!["--state-fil", "x.json"], vec!["--state-file"]] {
        // Without a token the bot can never start, even if a bad option slips through.
        let output = bot_command()
            .env_remove("TELEGRAM_BOT_TOKEN")
            .args(&args)
            .output()
            .expect("run bot");
        assert_eq!(output.status.code(), Some(2), "args {args:?} were accepted");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("event=startup_error"), "got: {stdout}");
        assert_timestamped(stdout.trim());
    }
}

#[test]
fn test_state_file_option_is_used_and_sigterm_is_logged() {
    let path = temp_state_path("sigterm");
    let state = PersistedState {
        alerts_sent: 7,
        ..PersistedState::default()
    };
    save_state_atomic(&path, &state).expect("write state");

    let mut child = bot_command()
        .arg("--state-file")
        .arg(&path)
        .stdout(Stdio::piped())
        .spawn()
        .expect("start bot");
    let mut lines = BufReader::new(child.stdout.take().expect("stdout")).lines();

    let startup = lines.next().expect("startup line").expect("utf-8");
    let killed = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .expect("send SIGTERM");
    let rest: Vec<String> = lines.map(|line| line.expect("utf-8")).collect();
    let status = child.wait().expect("wait for bot");
    let _ = std::fs::remove_file(&path);

    assert!(killed.success());
    assert!(
        startup.contains("event=startup") && startup.contains("alerts_sent=7"),
        "state file was not loaded: {startup}"
    );
    assert_eq!(status.code(), Some(0));
    assert!(
        rest.last().is_some_and(|line| line.contains("event=shutdown signal=SIGTERM")),
        "no shutdown line in {rest:?}"
    );
    for line in std::iter::once(&startup).chain(&rest) {
        assert_timestamped(line);
    }
}
