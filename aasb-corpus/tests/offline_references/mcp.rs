// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn a_missing_quote_returns_json_and_a_nonzero_cli_status() {
    let fixture = Fixture::with(&[("edge", "AASB 99", "example", "1 We derecognise the item.")]);
    fixture.call("build", &[]);
    let sha = hash(&source("edge"));
    for page in [Some("1"), None] {
        let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
            .arg("verify-quote")
            .arg(&fixture.0)
            .arg(&sha)
            .args(page)
            .arg("recognise")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["grade"], "none");
        assert_eq!(result["verified"], false);
        assert_eq!(result["matches"], false);
        let mut args = json!({"document_sha256":sha,"quote":"recognise"});
        if page.is_some() {
            args["page"] = json!(1);
        } else {
            assert_eq!(result["located_page_count"], 0);
        }
        let (replies, stderr) = mcp(
            &fixture.0,
            &[
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"verify_aasb_quote","arguments":args}}),
            ],
        );
        assert!(stderr.is_empty());
        assert_eq!(replies[0]["result"]["structuredContent"], result);
    }
    let located = fixture.call("verify-quote", &[&sha, "derecognise"]);
    assert_eq!(located["grade"], "exact");
    assert_eq!(located["verified"], false);
    for (quote, grade) in [
        ("We   derecognise", "normalised"),
        ("Now We derecognise the item.", "partial"),
    ] {
        let candidate = fixture.call("verify-quote", &[&sha, "1", quote]);
        assert_eq!(candidate["grade"], grade);
        assert_eq!(candidate["verified"], false);
    }
}

#[test]
fn mcp_tools_answer_as_the_commands_do() {
    let fixture = Fixture::new();
    fixture.add_fabricated_reader_metadata();
    fixture.call("build", &[]);
    let sha = hash(&source("new"));
    let mut requests = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18",
            "capabilities":{},"clientInfo":{"name":"test","version":"0"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ];
    requests.extend(tool_calls(&sha));
    let (replies, stderr) = mcp(&fixture.0, &requests);
    assert_eq!(stderr, "");
    assert_tools(&replies);
    let commands = [
        fixture.call(
            "search",
            &["cobalt", "--standard", "AASB 16", "--limit", "5"],
        ),
        fixture.call("catalogue", &["--standard", "AASB 16"]),
        fixture.call("paragraph", &[&sha, "26"]),
        fixture.call("verify-quote", &[&sha, "1", "Fabricated cobalt"]),
        fixture.call("page", &[&sha, "1"]),
        fixture.call("stats", &[]),
        fixture.call("browse", &["--version", &sha]),
    ];
    for (reply, command) in replies[2..].iter().zip(commands) {
        let result = &reply["result"];
        assert_eq!(result["isError"], false, "{result}");
        assert_eq!(result["structuredContent"], command);
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, command);
    }
    assert_eq!(replies[4]["result"]["structuredContent"]["status"], "found");
    assert_eq!(replies[5]["result"]["structuredContent"]["verified"], true);
}

fn assert_tools(replies: &[Value]) {
    let ids: Vec<Value> = replies.iter().map(|r| r["id"].clone()).collect();
    assert_eq!(ids, (1..=9).map(|n| json!(n)).collect::<Vec<_>>());
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[0]["result"]["capabilities"], json!({"tools":{}}));
    assert_eq!(
        tool_names(&replies[1]),
        [
            "search_aasb_pages",
            "list_aasb_documents",
            "read_aasb_paragraph",
            "verify_aasb_quote",
            "read_aasb_page",
            "get_aasb_stats",
            "list_aasb_s2_requirements",
            "check_aasb_gap_analysis",
            "browse_aasb_document"
        ]
    );
}

#[test]
fn mcp_s2_tools_refuse_another_standard_and_a_result_that_is_not_an_object() {
    let fixture = Fixture::new();
    fixture.call("build", &[]);
    let sha = hash(&source("new"));
    let requests: Vec<Value> = [
        ("list_aasb_s2_requirements", json!({"document_sha256":sha})),
        (
            "check_aasb_gap_analysis",
            json!({"document_sha256":sha,"result":{"results":[]}}),
        ),
        (
            "check_aasb_gap_analysis",
            json!({"document_sha256":sha,"result":"/etc/passwd"}),
        ),
        ("check_aasb_gap_analysis", json!({"document_sha256":sha})),
        ("get_aasb_stats", json!({"path":"/etc"})),
        ("read_aasb_page", json!({"document_sha256":sha})),
    ]
    .into_iter()
    .zip(1..)
    .map(|((name, arguments), id)| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":arguments}})
    })
    .collect();
    let (replies, stderr) = mcp(&fixture.0, &requests);
    assert_eq!(stderr, "");
    let errors: Vec<_> = replies
        .iter()
        .map(|reply| {
            assert_eq!(reply["result"]["isError"], true, "{reply}");
            reply["result"]["content"][0]["text"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        errors,
        [
            "the document is not AASB S2",
            "the document is not AASB S2",
            "argument result has the wrong type",
            "missing argument: result",
            "unknown argument: path",
            "missing argument: page"
        ]
    );
}

#[test]
fn mcp_refuses_paths_unknown_tools_and_malformed_requests() {
    let fixture = Fixture::new();
    fixture.call("build", &[]);
    let input = invalid_input();
    let (replies, stderr) = mcp_input(&fixture.0, &input);
    assert_eq!(stderr, "");
    let tool_error = |n: usize| {
        assert_eq!(replies[n]["result"]["isError"], true, "{}", replies[n]);
        replies[n]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(tool_error(0), "unknown argument: snapshot");
    assert_eq!(tool_error(1), "argument limit has the wrong type");
    assert!(tool_error(2).starts_with("limit must be 1..100"));
    assert_eq!(tool_error(3), "missing argument: document_sha256");
    assert_eq!(replies[4]["error"]["code"], -32602);
    assert_eq!(replies[5]["error"]["code"], -32601);
    assert_eq!(replies[6]["error"]["code"], -32600);
    assert_eq!(replies[7]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(replies[8]["result"]["protocolVersion"], "2025-11-25");
    // A batch, and a null, object or fractional id, are invalid requests with no id.
    for reply in &replies[9..13] {
        assert_eq!(
            *reply,
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"invalid request"}})
        );
    }
    assert_eq!(
        replies[13],
        json!({"jsonrpc":"2.0","id":"eleven","result":{}})
    );
    assert_eq!(
        replies[14],
        json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}})
    );
    assert_eq!(replies.len(), 15);
}

fn invalid_input() -> String {
    let sha = hash(&source("new"));
    let call = |id: u32, name: &str, arguments: Value| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":arguments}})
    };
    let requests = [
        call(
            1,
            "verify_aasb_quote",
            json!({"document_sha256":sha,"quote":"Fabricated cobalt","snapshot":"/etc"}),
        ),
        call(
            2,
            "search_aasb_pages",
            json!({"query":"cobalt","limit":"5"}),
        ),
        call(
            3,
            "search_aasb_pages",
            json!({"query":"cobalt","limit":101}),
        ),
        call(4, "read_aasb_paragraph", json!({"label":"26"})),
        call(5, "build", json!({})),
        json!({"jsonrpc":"2.0","id":6,"method":"server/discover"}),
        json!({"id":7,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":8,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
        // 2025-03-26 requires accepting batches, which this server refuses.
        json!({"jsonrpc":"2.0","id":9,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
        json!([{"jsonrpc":"2.0","id":10,"method":"ping"}]),
        json!({"jsonrpc":"2.0","id":null,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":{"n":1},"method":"ping"}),
        json!({"jsonrpc":"2.0","id":1.5,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":"eleven","method":"ping"}),
    ];
    let mut input = mcp_lines(&requests);
    input.push_str("not json\n");
    input
}

#[test]
fn mcp_refuses_an_over_long_line_and_serves_the_next() {
    let fixture = Fixture::new();
    fixture.call("build", &[]);
    let long = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"pad\":\"{}\"}}\n",
        "x".repeat(3 << 20)
    );
    let input = long + &mcp_lines(&[json!({"jsonrpc":"2.0","id":2,"method":"ping"})]);
    let (replies, stderr) = mcp_input(&fixture.0, &input);
    assert_eq!(stderr, "");
    assert_eq!(replies[0]["id"], Value::Null);
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert_eq!(
        replies[0]["error"]["message"],
        "invalid request: a message line over 1 MiB is not read"
    );
    assert_eq!(replies[1], json!({"jsonrpc":"2.0","id":2,"result":{}}));
    assert_eq!(replies.len(), 2);
}
