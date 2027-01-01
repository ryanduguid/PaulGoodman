// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn browse_keeps_repeated_labels_in_source_order_and_omits_the_text() {
    let fixture = Fixture::with(&CONTEXT_DOCUMENTS);
    fixture.call("build", &[]);
    let sha = hash(&source("repeat"));
    let request = |offset| {
        fixture.call(
            "browse",
            &["--version", &sha, "--limit", "2", "--offset", offset],
        )
    };
    let first = request("0");
    let last = request("2");
    assert_eq!(first["document_sha256"], sha);
    assert_eq!(first["next_offset"], 2);
    assert_eq!(first["has_more"], true);
    assert_eq!(last["next_offset"], Value::Null);
    assert_eq!(last["has_more"], false);
    assert_eq!(request("4")["results"], json!([]));
    assert_eq!(
        first["results"],
        json!([
            {"ordinal":0, "pdf_page":1, "label":"5", "needs_review":false},
            {"ordinal":1, "pdf_page":1, "label":"6", "needs_review":true}
        ])
    );
    assert_eq!(last["results"][0]["label"], "5");
    assert_eq!(last["results"][0]["ordinal"], 2);
    assert_eq!(last["results"][1]["label"], "6");
    assert_eq!(last["results"][1]["ordinal"], 3);
}

#[test]
fn browse_follows_citations_without_choosing_a_target_version() {
    let fixture = citing_fixture();
    let sha = hash(&source("amending"));
    let listing = fixture.call("browse", &["--version", &sha, "--references"]);
    assert_eq!(
        listing["results"],
        json!([
            {"pdf_page":1,"line":1,"standard":"AASB16","label":"26","needs_review":false},
            {"pdf_page":1,"line":1,"standard":"AASB16","label":"27","needs_review":false}
        ])
    );
    let target = listing["results"][0]["standard"]
        .as_str()
        .expect("standard key");
    let versions = fixture.call("catalogue", &["--standard", target]);
    assert_eq!(versions["total_documents"], 2);
    let old = hash(&source("leases-old"));
    let dated = fixture.call("browse", &["--version", &old, "--as-at", "2027-01-01"]);
    assert_eq!(dated["superseded"], true);
    assert!(dated["as_at_boundary"].is_string());
    assert_eq!(dated["results"][0]["label"], "26");
    assert_eq!(
        fixture.call("browse", &["--version", &old, "--references"])["results"],
        json!([])
    );
}

#[test]
fn mcp_browse_matches_the_cli_and_checks_arguments() {
    let fixture = citing_fixture();
    let sha = hash(&source("amending"));
    let old = hash(&source("leases-old"));
    let listing = fixture.call("browse", &["--version", &sha, "--references"]);
    let dated = fixture.call("browse", &["--version", &old, "--as-at", "2027-01-01"]);
    let call = |id, arguments: Value| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"browse_aasb_document","arguments":arguments}})
    };
    let (replies, stderr) = mcp(
        &fixture.0,
        &[
            call(1, json!({"version":sha,"references":true})),
            call(2, json!({"version":old,"as_at":"2027-01-01"})),
            call(3, json!({"version":old,"references":"true"})),
            call(4, json!({"version":old,"offset":-1})),
            call(5, json!({"version":old,"limit":101})),
            call(6, json!({"path":"elsewhere"})),
        ],
    );
    assert!(stderr.is_empty());
    assert_eq!(replies[0]["result"]["structuredContent"], listing);
    assert_eq!(replies[1]["result"]["structuredContent"], dated);
    for reply in &replies[2..] {
        assert_eq!(reply["result"]["isError"], true);
    }
}

#[test]
fn browse_refuses_missing_versions_and_distinguishes_unavailable_indexes() {
    let fixture = citing_fixture();
    let root = fixture.0.to_str().expect("fixture path");
    let sha = hash(&source("tier"));
    assert!(failure(&["browse", root]).contains("requires a version"));
    assert!(failure(&["browse", root, "--version", &hash(b"absent")]).contains("not present"));
    assert!(
        failure(&["browse", root, "--version", &sha, "--standard", "AASB 16"])
            .contains("does not match")
    );
    let db = rusqlite::Connection::open(fixture.0.join("index.sqlite3")).expect("fixture index");
    db.execute_batch("DROP TABLE citations; DROP TABLE document_facts; PRAGMA user_version=3;")
        .expect("schema 3");
    assert!(failure(&["browse", root, "--version", &sha, "--references"]).contains("no citations"));
    assert_eq!(
        fixture.call("browse", &["--version", &sha])["results"][0]["label"],
        "1"
    );
    db.execute_batch("PRAGMA user_version=2;")
        .expect("schema 2");
    assert!(failure(&["browse", root, "--version", &sha]).contains("no paragraph table"));
}

fn citing_titles(cited_by: &Value, kind: &str) -> Vec<(String, u64)> {
    cited_by[kind]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["title"].as_str().unwrap().to_owned(),
                row["line"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn paragraphs_carry_their_citations_validity_and_stated_tier() {
    let fixture = citing_fixture();
    let old = hash(&source("leases-old"));
    let new = hash(&source("leases-new"));
    let found = fixture.call("paragraph", &[&old, "26"]);
    let cited_by = &found["cited_by"];
    assert_eq!(
        citing_titles(cited_by, "standards"),
        [("Fabricated tier".into(), 1)]
    );
    assert_eq!(
        citing_titles(cited_by, "amending_standards"),
        [(
            "AASB 2099-1 Amendments to Australian Accounting Standards – Fabricated".into(),
            1
        )]
    );
    // The snapshot holds no Interpretation or agenda decision, so none is linked.
    assert_eq!(cited_by["interpretations"], json!([]));
    assert_eq!(cited_by["agenda_decisions"], json!([]));
    assert_eq!(cited_by["total"], 2);
    assert_eq!(found["validity"]["status"], "current");
    assert_eq!(found["validity"]["superseded_by"], json!([new]));
    assert_eq!(found["reporting_tier"]["tier"], Value::Null);
    assert!(
        found["derived_boundary"]
            .as_str()
            .unwrap()
            .contains("does not decide")
    );
    let later = fixture.call("paragraph", &[&new, "27"]);
    assert_eq!(later["validity"]["status"], "not_yet_effective");
    assert_eq!(later["validity"]["superseded_by"], json!([]));
    assert_eq!(later["cited_by"]["total"], 1);
    let tier = fixture.call("paragraph", &[&hash(&source("tier")), "1"]);
    assert_eq!(tier["reporting_tier"]["tier"], 2);
    assert_eq!(tier["validity"]["status"], Value::Null);
    let catalogue = fixture.call("catalogue", &["--version", &old]);
    assert_eq!(catalogue["results"][0]["validity"], found["validity"]);
    assert_eq!(
        catalogue["results"][0]["reporting_tier"],
        found["reporting_tier"]
    );
}
