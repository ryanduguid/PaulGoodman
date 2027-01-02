// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn the_gap_check_command_and_tool_accept_a_complete_answer_and_refuse_the_rest() {
    let (fixture, sha) = s2_fixture();
    let root = fixture.0.to_str().unwrap();
    let checklist = fixture.call("checklist", &[&sha]);
    let count = checklist["requirement_count"].as_u64().unwrap();
    assert!(count >= 2, "{checklist}");
    let answer = gap_answer(&checklist, &sha);
    let file = fixture.0.join("answer.json");
    fs::write(&file, answer.to_string()).unwrap();
    let valid = fixture.call("gap-check", &[&sha, file.to_str().unwrap()]);
    assert_eq!(valid["valid"], true);
    assert_eq!(valid["requirement_count"], count);
    assert_eq!(valid["satisfied"], 1);
    assert_eq!(valid["not_satisfied"], count - 1);
    fs::write(
        &file,
        json!({"document_sha256":sha,"results":[]}).to_string(),
    )
    .unwrap();
    let refused = failure(&["gap-check", root, &sha, file.to_str().unwrap()]);
    assert!(
        refused.contains("does not match the checklist"),
        "{refused}"
    );
    failure(&[
        "gap-check",
        root,
        &sha,
        fixture.0.join("absent.json").to_str().unwrap(),
    ]);

    let requests = gap_requests(&sha, &answer);
    // A blank line between messages is skipped, not answered.
    let (replies, stderr) = mcp_input(&fixture.0, &format!("  \n{}", mcp_lines(&requests)));
    assert_gap_replies(&replies, &stderr, valid, checklist);
}

fn gap_requests(sha: &str, answer: &Value) -> [Value; 9] {
    let call = |id: u32, name: &str, arguments: Value| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":arguments}})
    };
    [
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_aasb_stats"}}),
        call(2, "get_aasb_stats", Value::Null),
        call(3, "get_aasb_stats", json!("not an object")),
        call(
            4,
            "verify_aasb_quote",
            json!({"document_sha256":sha,"quote":"Fabricated"}),
        ),
        call(
            5,
            "check_aasb_gap_analysis",
            json!({"document_sha256":sha,"result":answer}),
        ),
        call(
            6,
            "check_aasb_gap_analysis",
            json!({"document_sha256":sha,"result":{"results":[]}}),
        ),
        call(
            7,
            "read_aasb_page",
            json!({"document_sha256":sha,"page":4_294_967_296_u64}),
        ),
        call(
            8,
            "verify_aasb_quote",
            json!({"document_sha256":sha,"quote":"x","page":4_294_967_296_u64}),
        ),
        call(
            9,
            "list_aasb_s2_requirements",
            json!({"document_sha256":sha}),
        ),
    ]
}

fn assert_gap_replies(replies: &[Value], stderr: &str, valid: Value, checklist: Value) {
    assert_eq!(stderr, "");
    assert_eq!(replies.len(), 9);
    let text = |n: usize| replies[n]["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(text(6), "page is too large");
    assert_eq!(text(7), "page is too large");
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    assert_eq!(replies[1]["result"]["isError"], false, "{}", replies[1]);
    assert_eq!(replies[2]["result"]["isError"], true);
    assert_eq!(text(2), "arguments must be an object");
    assert_eq!(replies[3]["result"]["isError"], false, "{}", replies[3]);
    assert_eq!(replies[4]["result"]["isError"], false, "{}", replies[4]);
    assert_eq!(replies[4]["result"]["structuredContent"], valid);
    let checked_text: Value = serde_json::from_str(text(4)).unwrap();
    assert_eq!(checked_text, valid);
    assert_eq!(replies[5]["result"]["isError"], true);
    assert!(text(5).starts_with("the gap analysis does not match the checklist ("));
    assert_eq!(replies[8]["result"]["isError"], false, "{}", replies[8]);
    assert_eq!(replies[8]["result"]["structuredContent"], checklist);
    let listed_text: Value = serde_json::from_str(text(8)).unwrap();
    assert_eq!(listed_text, checklist);
}

#[test]
fn the_version_flag_prints_the_package_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("aasb-corpus {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn the_help_flag_prints_usage_and_exits_zero() {
    for flag in ["--help", "-h"] {
        let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
            .arg(flag)
            .output()
            .unwrap();
        assert!(output.status.success(), "{flag}");
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .starts_with("usage: aasb-corpus "),
            "{flag}"
        );
        assert!(output.stderr.is_empty(), "{flag}");
    }
    assert!(failure(&["--help", "extra"]).starts_with("usage: aasb-corpus "));
    assert!(failure(&["--version", "extra"]).starts_with("usage: aasb-corpus "));
}

/// Runs `extract` on `root` with each native library setting set to its value or unset.
fn extract_failure(root: &Path, pdfium: Option<&str>, ort: Option<&str>) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"));
    command.arg("extract").arg(root);
    for (name, value) in [("PDFIUM_LIB_PATH", pdfium), ("ORT_DYLIB_PATH", ort)] {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let output = command.output().unwrap();
    assert!(!output.status.success(), "{pdfium:?} {ort:?}");
    String::from_utf8(output.stderr).unwrap().trim().into()
}

#[test]
fn extract_needs_its_feature_and_absolute_library_paths() {
    let fixture = Fixture::new();
    let library = Some(env!("CARGO_BIN_EXE_aasb-corpus"));
    if cfg!(feature = "extract") {
        // Each refusal comes before the snapshot is read, whose extracted/ already exists.
        assert_eq!(
            extract_failure(&fixture.0, None, library),
            "PDFIUM_LIB_PATH must be the absolute path of an existing library"
        );
        assert_eq!(
            extract_failure(&fixture.0, library, Some("libonnxruntime.so")),
            "ORT_DYLIB_PATH must be the absolute path of an existing library"
        );
        assert_eq!(
            extract_failure(&fixture.0, library, library),
            "Extraction destination already exists; choose a new snapshot"
        );
    } else {
        assert_eq!(
            extract_failure(&fixture.0, library, library),
            "extract is not in this build; build with `cargo build --release --features extract`"
        );
    }
}

#[test]
fn the_command_line_refuses_missing_and_unknown_commands() {
    let fixture = Fixture::new();
    fixture.call("build", &[]);
    let root = fixture.0.to_str().unwrap();
    assert!(failure(&["build"]).starts_with("usage: aasb-corpus"));
    assert_eq!(
        failure(&["nonsense", root]).trim(),
        "invalid command or arguments"
    );
    assert_eq!(
        failure(&["stale", root, "extra"]).trim(),
        "usage: aasb-corpus stale SNAPSHOT"
    );
    let new = hash(&source("new"));
    let checked = fixture.call("verify-quote", &[&new, "Fabricated cobalt"]);
    assert!(checked["grade"].is_string(), "{checked}");
}

#[test]
fn a_citation_from_another_version_of_the_same_standard_is_not_listed() {
    let fixture = Fixture::with(&[
        (
            "a",
            "AASB 16",
            "Fabricated older",
            "26 Fabricated amber lease requirement.\n27 Next; see paragraph 26 of AASB 16.",
        ),
        (
            "b",
            "AASB 16",
            "Fabricated newer",
            "26 Fabricated cobalt lease requirement.\n27 Next fabricated paragraph.",
        ),
    ]);
    fixture.call("build", &[]);
    let (a, b) = (hash(&source("a")), hash(&source("b")));
    let found = fixture.call("paragraph", &[&b, "26"]);
    assert_eq!(found["candidate_count"], 1, "{found}");
    assert!(!found.to_string().contains(&a), "{found}");
}

#[test]
fn an_index_of_an_older_schema_still_verifies() {
    for version in [3, 2, 1] {
        let fixture = citing_fixture();
        rusqlite::Connection::open(fixture.0.join("index.sqlite3"))
            .unwrap()
            .execute_batch(&format!("PRAGMA user_version={version}"))
            .unwrap();
        assert_eq!(
            fixture.call("verify", &[])["verified"],
            true,
            "schema {version}"
        );
    }
}

#[test]
fn mcp_manifests_match_the_package_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let version = env!("CARGO_PKG_VERSION");
    let server: Value =
        serde_json::from_str(&fs::read_to_string(root.join("server.json")).unwrap()).unwrap();
    let glama: Value =
        serde_json::from_str(&fs::read_to_string(root.join("glama.json")).unwrap()).unwrap();
    let version_file = fs::read_to_string(root.join("VERSION")).unwrap();
    assert_eq!(version_file.trim(), version);
    assert_eq!(
        server["$schema"],
        "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json"
    );
    assert_eq!(server["name"], "io.github.ryanduguid/aasb-corpus");
    assert_eq!(server["version"], version);
    let description = server["description"].as_str().unwrap();
    assert!(!description.is_empty());
    assert!(description.chars().count() <= 100);
    assert_eq!(
        server["websiteUrl"],
        "https://github.com/ryanduguid/PaulGoodman/tree/main/aasb-corpus#install-and-connect-an-mcp-client"
    );
    assert_eq!(
        server["repository"],
        json!({"url": "https://github.com/ryanduguid/PaulGoodman", "source": "github"})
    );
    assert!(server.get("packages").is_none());
    assert!(server.get("remotes").is_none());
    assert_eq!(
        glama,
        json!({
            "$schema": "https://glama.ai/mcp/schemas/server.json",
            "maintainers": ["ryanduguid"]
        })
    );
}
