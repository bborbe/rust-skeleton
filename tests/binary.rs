//! What only the real process can show: exit codes and log streams.

use std::process::Command;

#[test]
fn invalid_configuration_lists_every_problem_and_exits_1() {
    let output = Command::new(env!("CARGO_BIN_EXE_rust-skeleton"))
        .env_clear()
        .env("PORT", "http")
        .env("LOG_LEVEL", "loud")
        .env("SHUTDOWN_TIMEOUT_MS", "soon")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());

    let stderr = String::from_utf8(output.stderr).unwrap();
    let problems: Vec<String> = stderr
        .lines()
        .map(|line| {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            line["problem"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(problems.len(), 3, "{stderr}");
    for (problem, name) in problems
        .iter()
        .zip(["PORT", "LOG_LEVEL", "SHUTDOWN_TIMEOUT_MS"])
    {
        assert!(problem.contains(name), "{problem}");
    }
}
