// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

/// Traces network syscalls and process starts, not signal deliveries: OpenSSL on
/// aarch64 musl probes CPU features by catching SIGILL.
#[cfg(target_os = "linux")]
fn strace(log: &str) -> Command {
    let mut strace = Command::new("strace");
    strace.args([
        "-f",
        "-qq",
        "-e",
        "trace=%network,execve",
        "-e",
        "signal=none",
        "-o",
        log,
    ]);
    strace
}

/// The binary's own execve shows the tracer was attached; any other line is a
/// network syscall or a child process.
#[cfg(target_os = "linux")]
fn only_own_execve(trace: &str) -> bool {
    let calls: Vec<&str> = trace.lines().collect();
    calls.len() == 1 && calls[0].contains("execve(") && calls[0].ends_with("= 0")
}

#[cfg(target_os = "linux")]
fn assert_no_network_commands(log: &str, cases: &[(Vec<&str>, String, Option<usize>)]) {
    for (command, input, mcp_replies) in cases {
        let mut child = strace(log)
            .arg(env!("CARGO_BIN_EXE_aasb-corpus"))
            .args(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if let Some(expected) = mcp_replies {
            // Every tool answered, so the trace covers each one.
            let replies: Vec<Value> = String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(replies.len(), *expected);
            assert!(
                replies
                    .iter()
                    .all(|r| r["result"]["isError"] == json!(false)),
                "{replies:?}"
            );
        }
        let trace = fs::read_to_string(log).unwrap();
        assert!(only_own_execve(&trace), "{}: {trace}", command[0]);
    }
}

#[cfg(target_os = "linux")]
fn check_s2_no_network(log: &str) {
    let (s2, s2_sha) = s2_fixture();
    let s2_root = s2.0.to_str().unwrap();
    let checklist = s2.call("checklist", &[&s2_sha]);
    let answer = gap_answer(&checklist, &s2_sha);
    let answer_file = s2.0.join("answer.json");
    fs::write(&answer_file, answer.to_string()).unwrap();
    let s2_session = mcp_lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"list_aasb_s2_requirements","arguments":{"document_sha256":s2_sha}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"check_aasb_gap_analysis","arguments":{"document_sha256":s2_sha,"result":answer}}}),
    ]);
    assert_no_network_commands(
        log,
        &[
            (vec!["checklist", s2_root, &s2_sha], String::new(), None),
            (
                vec!["gap-check", s2_root, &s2_sha, answer_file.to_str().unwrap()],
                String::new(),
                None,
            ),
            (vec!["mcp", s2_root], s2_session, Some(2)),
        ],
    );
}

/// README: 'No command uploads documents, calls a model provider or downloads
/// content; only `stale` makes network requests.' `strace -f` sees any network
/// syscall, from any library or child process, on one run of every other command.
/// That proves these runs, not unexercised
/// paths. Without strace the test skips with a message.
#[cfg(target_os = "linux")]
#[test]
fn every_command_makes_no_network_syscall() {
    if Command::new("strace").arg("-V").output().is_err() {
        eprintln!("skipped: strace is not installed");
        return;
    }
    let fixture = Fixture::new();
    let root = fixture.0.to_str().unwrap();
    let sha = hash(&source("new"));
    let log = fixture.0.join("no_network.strace");
    let log = log.to_str().unwrap();
    let session = mcp_lines(&tool_calls(&sha));
    assert_no_network_commands(
        log,
        &[
            (vec!["build", root], String::new(), None),
            (vec!["stats", root], String::new(), None),
            (vec!["catalogue", root], String::new(), None),
            (vec!["browse", root, "--version", &sha], String::new(), None),
            (vec!["search", root, "lease"], String::new(), None),
            (vec!["paragraph", root, &sha, "26"], String::new(), None),
            (vec!["page", root, &sha, "1"], String::new(), None),
            (vec!["verify", root], String::new(), None),
            (
                vec!["verify-quote", root, &sha, "1", "Fabricated cobalt"],
                String::new(),
                None,
            ),
            (vec!["mcp", root], session, Some(7)),
        ],
    );
    check_s2_no_network(log);
}

/// The same trace catches a network syscall: `stale`, the one command that makes
/// network requests, asks a closed local port for the fixture's source.
#[cfg(target_os = "linux")]
#[test]
fn the_no_network_trace_catches_stale() {
    if Command::new("strace").arg("-V").output().is_err() {
        eprintln!("skipped: strace is not installed");
        return;
    }
    let fixture = Fixture::with(&DOCUMENTS[..1]);
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let path = fixture.0.join("source/manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["retrieved_date"] = json!("2026-10-15");
    manifest["files"][0]["source_url"] = json!(format!("http://{closed}/old.pdf"));
    write_json(&path, manifest);
    let log = fixture.0.join("stale.strace");
    let log = log.to_str().unwrap();
    strace(log)
        .arg(env!("CARGO_BIN_EXE_aasb-corpus"))
        .args(["stale", fixture.0.to_str().unwrap()])
        .output()
        .unwrap();
    let trace = fs::read_to_string(log).unwrap();
    assert!(trace.contains("connect("), "{trace}");
    assert!(!only_own_execve(&trace), "{trace}");
}
