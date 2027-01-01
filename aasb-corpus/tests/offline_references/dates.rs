// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

fn hit_for(response: &Value, sha: &str) -> Value {
    response["results"]
        .as_array()
        .expect("results array")
        .iter()
        .find(|row| row["document_sha256"] == sha)
        .cloned()
        .expect("matching document hit")
}

fn assert_dated_search_on_fixture(fixture: &Fixture, old: &str, new: &str, silent: &str) -> Value {
    // At 2027-06-01, leases-old is superseded by leases-new, leases-new is current,
    // and tier has no period text so its supersession stays unknown (null).
    let dated = fixture.call("search", &["fabricated", "--as-at", "2027-06-01"]);
    assert_eq!(dated["filters"]["as_at"], "2027-06-01");
    assert!(
        dated["as_at_boundary"]
            .as_str()
            .expect("as_at_boundary string")
            .contains("do not decide")
    );
    let old_hit = hit_for(&dated, old);
    assert_eq!(old_hit["superseded"], true);
    assert_eq!(old_hit["validity"]["status"], "superseded");
    assert_eq!(old_hit["validity"]["as_at"], "2027-06-01");
    assert_eq!(old_hit["validity"]["superseded_by"], json!([new]));

    let new_hit = hit_for(&dated, new);
    assert_eq!(new_hit["superseded"], false);
    assert_eq!(new_hit["validity"]["status"], "current");
    assert_eq!(new_hit["validity"]["as_at"], "2027-06-01");
    assert_eq!(new_hit["validity"]["superseded_by"], json!([]));

    let silent_hit = hit_for(&dated, silent);
    assert_eq!(silent_hit["superseded"], Value::Null);
    assert_eq!(silent_hit["validity"]["status"], Value::Null);
    assert_eq!(silent_hit["validity"]["as_at"], "2027-06-01");
    dated
}

fn assert_earlier_paragraph_and_plain_search(
    fixture: &Fixture,
    old: &str,
    new: &str,
    silent: &str,
) {
    // At 2026-10-15, leases-old is current (superseded: false, static superseded_by kept)
    // and leases-new is not_yet_effective (superseded: false).
    let earlier = fixture.call("search", &["fabricated", "--as-at", "2026-10-15"]);
    let earlier_old = hit_for(&earlier, old);
    assert_eq!(earlier_old["superseded"], false);
    assert_eq!(earlier_old["validity"]["status"], "current");
    assert_eq!(earlier_old["validity"]["superseded_by"], json!([new]));
    let earlier_new = hit_for(&earlier, new);
    assert_eq!(earlier_new["superseded"], false);
    assert_eq!(earlier_new["validity"]["status"], "not_yet_effective");

    // Paragraph mode preserves the dated supersession flags too.
    let dated_paragraphs = fixture.call(
        "search",
        &["fabricated", "--paragraphs", "--as-at", "2027-06-01"],
    );
    assert_eq!(hit_for(&dated_paragraphs, old)["superseded"], true);
    assert_eq!(hit_for(&dated_paragraphs, new)["superseded"], false);
    assert_eq!(
        hit_for(&dated_paragraphs, silent)["superseded"],
        Value::Null
    );

    // Undated search omits the dated supersession fields.
    let plain = fixture.call("search", &["fabricated"]);
    assert!(plain.get("as_at_boundary").is_none());
    assert!(plain["filters"].get("as_at").is_none());
    assert!(plain["results"][0].get("superseded").is_none());
}

fn assert_dated_search_mcp_and_errors(fixture: &Fixture, dated: &Value, dated_catalogue: &Value) {
    // MCP search_aasb_pages and list_aasb_documents match CLI output and reject invalid dates.
    let (replies, stderr) = mcp(
        &fixture.0,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search_aasb_pages",
                "arguments":{"query":"fabricated","as_at":"2027-06-01"}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_aasb_pages",
                "arguments":{"query":"fabricated","as_at":"2026-02-29"}}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_aasb_documents",
                "arguments":{"as_at":"2027-06-01"}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"list_aasb_documents",
                "arguments":{"as_at":"2026-02-29"}}}),
        ],
    );
    assert_eq!(stderr, "");
    assert_eq!(replies[0]["result"]["isError"], false);
    assert_eq!(replies[0]["result"]["structuredContent"], *dated);
    assert_eq!(replies[1]["result"]["isError"], true);
    assert_eq!(
        replies[1]["result"]["content"][0]["text"],
        "as_at must be a valid YYYY-MM-DD date"
    );
    assert_eq!(replies[2]["result"]["isError"], false);
    assert_eq!(replies[2]["result"]["structuredContent"], *dated_catalogue);
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(
        replies[3]["result"]["content"][0]["text"],
        "as_at must be a valid YYYY-MM-DD date"
    );

    // Invalid CLI dates are refused on both search and catalogue.
    let root = fixture.0.to_str().expect("utf-8 fixture root");
    assert!(
        failure(&["search", root, "fabricated", "--as-at", "2026-02-29"])
            .contains("valid YYYY-MM-DD date")
    );
    assert!(
        failure(&["catalogue", root, "--as-at", "2026-02-29"]).contains("valid YYYY-MM-DD date")
    );
}

fn assert_dated_catalogue_on_fixture(
    fixture: &Fixture,
    old: &str,
    new: &str,
    silent: &str,
) -> Value {
    let dated_catalogue = fixture.call("catalogue", &["--as-at", "2027-06-01"]);
    assert_eq!(dated_catalogue["filters"]["as_at"], "2027-06-01");
    assert!(
        dated_catalogue["boundary"]
            .as_str()
            .expect("boundary string")
            .contains("against as_at")
    );
    assert!(dated_catalogue["as_at_boundary"].is_string());
    assert_eq!(hit_for(&dated_catalogue, old)["superseded"], true);
    assert_eq!(
        hit_for(&dated_catalogue, old)["validity"]["superseded_by"],
        json!([new])
    );
    assert_eq!(hit_for(&dated_catalogue, new)["superseded"], false);
    assert_eq!(hit_for(&dated_catalogue, silent)["superseded"], Value::Null);
    let plain_catalogue = fixture.call("catalogue", &[]);
    assert!(
        plain_catalogue["boundary"]
            .as_str()
            .expect("boundary string")
            .contains("retrieval date")
    );
    assert!(plain_catalogue.get("as_at_boundary").is_none());
    assert!(plain_catalogue["results"][0].get("superseded").is_none());
    dated_catalogue
}

#[test]
fn dated_search_flags_current_superseded_and_silent_records() {
    let fixture = citing_fixture();
    let old = hash(&source("leases-old"));
    let new = hash(&source("leases-new"));
    let silent = hash(&source("tier"));

    let dated = assert_dated_search_on_fixture(&fixture, &old, &new, &silent);
    assert_earlier_paragraph_and_plain_search(&fixture, &old, &new, &silent);
    let dated_catalogue = assert_dated_catalogue_on_fixture(&fixture, &old, &new, &silent);
    assert_dated_search_mcp_and_errors(&fixture, &dated, &dated_catalogue);
    assert_dated_paragraph_page_and_quote(&fixture, &old, &new, &silent);

    // Schema 3 (no document_facts table) still evaluates status from stored metadata
    // whilst leaving superseded_by empty on both search and catalogue.
    rusqlite::Connection::open(fixture.0.join("index.sqlite3"))
        .expect("open fixture index")
        .execute_batch("DROP TABLE document_facts; PRAGMA user_version=3;")
        .expect("downgrade fixture to schema 3");
    let legacy = fixture.call("search", &["fabricated", "--as-at", "2027-06-01"]);
    let legacy_old = hit_for(&legacy, &old);
    assert_eq!(legacy_old["superseded"], true);
    assert_eq!(legacy_old["validity"]["superseded_by"], json!([]));
    assert_eq!(hit_for(&legacy, &new)["superseded"], false);
    assert_eq!(hit_for(&legacy, &silent)["superseded"], Value::Null);
    let legacy_catalogue = fixture.call("catalogue", &["--as-at", "2027-06-01"]);
    assert_eq!(hit_for(&legacy_catalogue, &old)["superseded"], true);
    assert_eq!(
        hit_for(&legacy_catalogue, &old)["validity"]["superseded_by"],
        json!([])
    );
    assert_eq!(hit_for(&legacy_catalogue, &new)["superseded"], false);
    assert_eq!(
        hit_for(&legacy_catalogue, &silent)["superseded"],
        Value::Null
    );
    let legacy_page = fixture.call("page", &[&old, "1", "--as-at", "2027-06-01"]);
    assert_eq!(legacy_page["superseded"], true);
    assert_eq!(legacy_page["validity"]["superseded_by"], json!([]));
}

fn assert_dated_paragraph_page_and_quote(fixture: &Fixture, old: &str, new: &str, silent: &str) {
    let para_old = fixture.call("paragraph", &[old, "26", "--as-at", "2027-06-01"]);
    assert_eq!(para_old["superseded"], true);
    assert_eq!(para_old["validity"]["status"], "superseded");
    assert_eq!(para_old["validity"]["as_at"], "2027-06-01");
    assert_eq!(para_old["validity"]["superseded_by"], json!([new]));
    assert!(para_old["as_at_boundary"].is_string());
    assert_eq!(
        fixture.call("paragraph", &[new, "26", "--as-at", "2027-06-01"])["superseded"],
        false
    );
    assert_eq!(
        fixture.call("paragraph", &[silent, "26", "--as-at", "2027-06-01"])["superseded"],
        Value::Null
    );
    for args in [
        [old, "26", "--as-at", "2027-06-01", "--context", "1"],
        [old, "26", "--context", "1", "--as-at", "2027-06-01"],
    ] {
        let para_ctx = fixture.call("paragraph", &args);
        assert_eq!(para_ctx["superseded"], true);
        assert!(para_ctx["candidates"][0].get("context").is_some());
    }
    let para_plain = fixture.call("paragraph", &[old, "26"]);
    assert!(para_plain.get("superseded").is_none());
    assert!(para_plain.get("as_at_boundary").is_none());
    let page_old = assert_dated_page_cases(fixture, old, new, silent);
    let quote_paged = assert_dated_quote_cases(fixture, old, new, silent);
    assert_dated_reader_mcp_and_errors(fixture, old, &para_old, &page_old, &quote_paged);
}

fn assert_dated_page_cases(fixture: &Fixture, old: &str, new: &str, silent: &str) -> Value {
    let page_old = fixture.call("page", &[old, "1", "--as-at", "2027-06-01"]);
    assert_eq!(page_old["superseded"], true);
    assert_eq!(page_old["validity"]["status"], "superseded");
    assert_eq!(page_old["validity"]["superseded_by"], json!([new]));
    assert!(page_old["as_at_boundary"].is_string());
    assert_eq!(
        fixture.call("page", &[new, "1", "--as-at", "2027-06-01"])["superseded"],
        false
    );
    assert_eq!(
        fixture.call("page", &[silent, "1", "--as-at", "2027-06-01"])["superseded"],
        Value::Null
    );
    let page_plain = fixture.call("page", &[old, "1"]);
    assert!(page_plain.get("superseded").is_none());
    assert!(page_plain.get("as_at_boundary").is_none());
    page_old
}

fn assert_dated_quote_cases(fixture: &Fixture, old: &str, new: &str, silent: &str) -> Value {
    let quote_paged = fixture.call(
        "verify-quote",
        &[
            old,
            "1",
            "Fabricated amber lease requirement.",
            "--as-at",
            "2027-06-01",
        ],
    );
    assert_eq!(quote_paged["verified"], true);
    assert_eq!(quote_paged["superseded"], true);
    assert_eq!(quote_paged["validity"]["status"], "superseded");
    assert_eq!(quote_paged["validity"]["superseded_by"], json!([new]));
    assert!(quote_paged["as_at_boundary"].is_string());
    let quote_unpaged = fixture.call(
        "verify-quote",
        &[
            new,
            "Fabricated amber lease requirement.",
            "--as-at",
            "2027-06-01",
        ],
    );
    assert_eq!(quote_unpaged["verified"], false);
    assert_eq!(quote_unpaged["superseded"], false);
    assert_eq!(
        fixture.call(
            "verify-quote",
            &[silent, "1", "Fabricated", "--as-at", "2027-06-01"]
        )["superseded"],
        Value::Null
    );
    let quote_plain = fixture.call(
        "verify-quote",
        &[old, "1", "Fabricated amber lease requirement."],
    );
    assert!(quote_plain.get("superseded").is_none());
    assert!(quote_plain.get("as_at_boundary").is_none());
    quote_paged
}

fn assert_dated_reader_mcp_and_errors(
    fixture: &Fixture,
    old: &str,
    para_old: &Value,
    page_old: &Value,
    quote_paged: &Value,
) {
    let (replies, stderr) = mcp(
        &fixture.0,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"read_aasb_paragraph",
                "arguments":{"document_sha256":old,"label":"26","as_at":"2027-06-01"}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_aasb_page",
                "arguments":{"document_sha256":old,"page":1,"as_at":"2027-06-01"}}}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"verify_aasb_quote",
                "arguments":{"document_sha256":old,"page":1,"quote":"Fabricated amber lease requirement.","as_at":"2027-06-01"}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"read_aasb_page",
                "arguments":{"document_sha256":old,"page":1,"as_at":"2026-02-29"}}}),
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_aasb_paragraph",
                "arguments":{"document_sha256":old,"label":"26","as_at":"2026-02-29"}}}),
            json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"verify_aasb_quote",
                "arguments":{"document_sha256":old,"page":1,"quote":"Fabricated","as_at":20270601}}}),
            json!({"jsonrpc":"2.0","id":7,"method":"tools/list"}),
        ],
    );
    assert_eq!(stderr, "");
    assert_eq!(replies[0]["result"]["isError"], false);
    assert_eq!(replies[0]["result"]["structuredContent"], *para_old);
    assert_eq!(replies[1]["result"]["isError"], false);
    assert_eq!(replies[1]["result"]["structuredContent"], *page_old);
    assert_eq!(replies[2]["result"]["isError"], false);
    assert_eq!(replies[2]["result"]["structuredContent"], *quote_paged);
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(replies[4]["result"]["isError"], true);
    assert_eq!(replies[5]["result"]["isError"], true);
    let listed = replies[6]["result"]["tools"].as_array().expect("tools");
    for tool_name in ["read_aasb_paragraph", "verify_aasb_quote", "read_aasb_page"] {
        let tool = listed
            .iter()
            .find(|t| t["name"] == tool_name)
            .expect(tool_name);
        assert!(tool["inputSchema"]["properties"].get("as_at").is_some());
    }
    assert_dated_reader_cli_errors(fixture, old);
}

fn assert_dated_reader_cli_errors(fixture: &Fixture, old: &str) {
    let root = fixture.0.to_str().expect("utf-8 fixture root");
    assert!(
        failure(&["paragraph", root, old, "26", "--as-at", "2026-02-29"])
            .contains("valid YYYY-MM-DD date")
    );
    for bad in [
        vec!["--as-at"],
        vec!["--bad", "foo"],
        vec!["--as-at", "2027-06-01", "--as-at", "2027-06-01"],
        vec!["--context", "1", "--context", "2"],
    ] {
        let mut args = vec!["paragraph", root, old, "26"];
        args.extend(bad);
        assert!(failure(&args).contains("invalid paragraph option"));
    }
    assert!(
        failure(&["page", root, old, "1", "--as-at", "2026-02-29"])
            .contains("valid YYYY-MM-DD date")
    );
    assert!(failure(&["page", root, old, "1", "--bad"]).contains("invalid command"));
    assert!(failure(&["page", root, old, "1", "--bad", "2027-06-01"]).contains("invalid command"));
    assert_dated_quote_cli_errors(root, old);
}

fn assert_dated_quote_cli_errors(root: &str, old: &str) {
    for bad_date in [
        vec![
            "verify-quote",
            root,
            old,
            "1",
            "Fabricated AASB 16",
            "--as-at",
            "2026-02-29",
        ],
        vec!["verify-quote", root, old, "q", "--as-at", "2026-02-29"],
    ] {
        assert!(failure(&bad_date).contains("valid YYYY-MM-DD date"));
    }
    assert!(
        failure(&["verify-quote", root, old, "--as-at", "2026-02-29"]).contains("invalid digit")
    );
    for bad_cmd in [
        vec![
            "verify-quote",
            root,
            old,
            "1",
            "q",
            "--as-at",
            "2027-06-01",
            "--as-at",
            "2027-06-01",
        ],
        vec!["verify-quote", root, old, "1", "q", "extra"],
    ] {
        assert!(failure(&bad_cmd).contains("invalid command"));
    }
}
