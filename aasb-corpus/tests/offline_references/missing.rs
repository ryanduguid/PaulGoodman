// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

fn expected_snapshot_missing(root: &Path) -> String {
    let root = root.display();
    format!(
        "snapshot_missing: {root} has no index.sqlite3. Build it with `aasb-corpus build {root}`; \
         if {root} has no extracted/ folder yet, first run `aasb-corpus extract {root}` \
         (built with `--features extract`) and `python -X utf8 tools/second_reader.py {root}` \
         from a Python environment with pypdf (README, 'Rebuild a new snapshot')."
    )
}

#[test]
fn missing_snapshot_commands_return_build_guidance() {
    let fixture = Fixture::new();
    let sha = hash(&source("new"));
    let expected = expected_snapshot_missing(&fixture.0);
    let commands: [(&str, &[&str]); 11] = [
        ("stats", &[]),
        ("catalogue", &[]),
        ("browse", &["--version", &sha]),
        ("search", &["cobalt"]),
        ("paragraph", &[&sha, "26"]),
        ("page", &[&sha, "1"]),
        ("verify-quote", &[&sha, "Fabricated cobalt"]),
        ("verify-quote", &[&sha, "1", "Fabricated cobalt"]),
        ("verify", &[]),
        ("checklist", &[&sha]),
        ("gap-check", &[&sha, "result.json"]),
    ];
    for (command, arguments) in commands {
        let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
            .arg(command)
            .arg(&fixture.0)
            .args(arguments)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{command} succeeded unexpectedly");
        assert!(output.stdout.is_empty(), "{command} wrote to stdout");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap().trim(),
            expected,
            "{command} stderr mismatch"
        );
    }
}

#[test]
fn mcp_starts_without_an_index_and_every_tool_returns_snapshot_missing() {
    let fixture = Fixture::new();
    let expected = expected_snapshot_missing(&fixture.0);
    let calls = snapshot_calls();
    let mut requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
    ];
    requests.extend(calls.iter().enumerate().map(|(i, (name, arguments))| {
        json!({"jsonrpc":"2.0","id":i + 4,"method":"tools/call","params":{"name":name,"arguments":arguments}})
    }));
    requests.push(json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"build","arguments":{}}}));
    requests.push(json!({"id":14,"method":"ping"}));

    let (replies, stderr) = mcp(&fixture.0, &requests);
    assert_eq!(stderr, "");
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(replies[1]["result"], json!({}));
    assert_eq!(
        tool_names(&replies[2]),
        calls.iter().map(|(name, _)| *name).collect::<Vec<_>>()
    );
    let end = 3 + calls.len();
    for (reply, (name, _)) in replies[3..end].iter().zip(&calls) {
        assert_eq!(reply["result"]["isError"], true, "{name}: {reply}");
        assert_eq!(reply["result"]["content"][0]["text"], expected, "{name}");
    }
    assert_eq!(replies[end]["error"]["code"], -32602);
    assert_eq!(replies[end + 1]["error"]["code"], -32600);
}

fn snapshot_calls() -> [(&'static str, Value); 9] {
    let sha = hash(&source("new"));

    let calls: [(&str, Value); 9] = [
        ("search_aasb_pages", json!({"query": "cobalt"})),
        ("list_aasb_documents", json!({})),
        (
            "read_aasb_paragraph",
            json!({"document_sha256": sha, "label": "26"}),
        ),
        (
            "verify_aasb_quote",
            json!({"document_sha256": sha, "page": 1, "quote": "Fabricated cobalt"}),
        ),
        ("read_aasb_page", json!({"document_sha256": sha, "page": 1})),
        ("get_aasb_stats", json!({})),
        ("list_aasb_s2_requirements", json!({"document_sha256": sha})),
        (
            "check_aasb_gap_analysis",
            json!({"document_sha256": sha, "result": {"results": []}}),
        ),
        ("browse_aasb_document", json!({"version":sha})),
    ];
    calls
}

#[test]
fn mcp_opens_the_snapshot_on_the_next_call_after_build() {
    let fixture = Fixture::new();
    let expected = expected_snapshot_missing(&fixture.0);
    let mut child = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
        .arg("mcp")
        .arg(&fixture.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut send = |request: Value| -> Value {
        writeln!(stdin, "{request}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };

    let before = send(json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":"get_aasb_stats","arguments":{}}}));
    assert_eq!(before["result"]["isError"], true, "{before}");
    assert_eq!(before["result"]["content"][0]["text"], expected);

    fixture.call("build", &[]);

    let stats_reply = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
        "params":{"name":"get_aasb_stats","arguments":{}}}));
    assert_eq!(stats_reply["result"]["isError"], false, "{stats_reply}");
    assert_eq!(
        stats_reply["result"]["structuredContent"],
        fixture.call("stats", &[])
    );

    let list_reply = send(json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
        "params":{"name":"list_aasb_documents","arguments":{}}}));
    assert_eq!(list_reply["result"]["isError"], false, "{list_reply}");
    assert_eq!(
        list_reply["result"]["structuredContent"],
        fixture.call("catalogue", &[])
    );

    drop(stdin);
    drop(stdout);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
}

#[test]
fn mcp_refuses_an_unsupported_schema_at_startup() {
    let fixture = Fixture::new();
    fixture.call("build", &[]);
    rusqlite::Connection::open(fixture.0.join("index.sqlite3"))
        .unwrap()
        .execute_batch("PRAGMA user_version=9")
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
        .arg("mcp")
        .arg(&fixture.0)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim(),
        "unsupported corpus schema"
    );
}
