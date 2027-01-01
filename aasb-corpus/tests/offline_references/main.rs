// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Group the original fixtures and tests by subject.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DOCUMENTS: [(&str, &str, &str, &str); 3] = [
    (
        "old",
        "AASB 16",
        "Fabricated older",
        "26 Fabricated amber lease requirement.\n27 Next fabricated paragraph.",
    ),
    (
        "new",
        "AASB 16",
        "Fabricated newer",
        "26 Fabricated cobalt lease requirement.\n27 Next fabricated paragraph.",
    ),
    (
        "decoy",
        "AASB 1",
        "Fabricated decoy",
        "26 Fabricated decoy lease requirement.\n27 Next fabricated paragraph.",
    ),
];

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn source(name: &str) -> Vec<u8> {
    // These are deliberately invalid PDF bytes, not accounting evidence.
    format!("Fabricated offline source: {name}").into_bytes()
}

fn write_json(path: &Path, value: Value) -> Vec<u8> {
    let bytes = serde_json::to_vec(&value).unwrap();
    fs::write(path, &bytes).unwrap();
    bytes
}

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Fixture {
    fn new() -> Self {
        Self::with(&DOCUMENTS)
    }

    /// A one-page PDF per `(name, standard, version label, page text)`.
    fn with(documents: &[(&str, &str, &str, &str)]) -> Self {
        let root = Self::temporary_root();
        let fixture = Self(root);
        fs::create_dir(fixture.0.join("source")).unwrap();
        let mut sources = Vec::new();
        let mut extracted = Vec::new();
        let mut versions = Vec::new();
        for &(name, standard, label, text) in documents {
            let bytes = source(name);
            let sha = hash(&bytes);
            let url = format!("https://example.invalid/{name}.pdf");
            fs::write(fixture.0.join(format!("source/{name}.pdf")), bytes).unwrap();
            sources.push(json!({"filename":format!("{name}.pdf"),"source_url":url,
                "sha256":sha,"page_count":1}));
            versions.push(json!({"standard":standard,"version_label":label,"download_url":url}));
            let folder = fixture.0.join("extracted").join(&sha);
            fs::create_dir_all(&folder).unwrap();
            let pages = format!(
                "{}\n",
                json!({"page":1,"text":text,
                "provenance":"native","needs_review":false})
            );
            fs::write(folder.join("pages.jsonl"), &pages).unwrap();
            extracted.push(json!({"sha256":sha,"page_count":1,
                "pages_sha256":hash(pages.as_bytes())}));
        }
        let manifest = write_json(
            &fixture.0.join("source/manifest.json"),
            json!({"files":sources}),
        );
        write_json(
            &fixture.0.join("extracted/manifest.json"),
            json!({"source_manifest_sha256":hash(&manifest),"documents":extracted,"failures":[]}),
        );
        write_json(
            &fixture.0.join("catalogue.json"),
            json!({"versions":versions,"amendments":[]}),
        );
        fixture
    }

    fn temporary_root() -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-data");
        fs::create_dir_all(&parent).unwrap();
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = parent.join(format!(
            "references-{}-{unique}-{count}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    fn call(&self, command: &str, arguments: &[&str]) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
            .arg(command)
            .arg(&self.0)
            .args(arguments)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn add_fabricated_reader_metadata(&self) {
        // This exercises the reader-metadata contract; it does not run pypdf.
        let mut documents = Vec::new();
        for (name, _, _, text) in DOCUMENTS {
            let sha = hash(&source(name));
            let folder = self.0.join("second-reader").join(&sha);
            fs::create_dir_all(&folder).unwrap();
            let pages = format!("{}\n", json!({"page":1,"text":text}));
            fs::write(folder.join("pages.jsonl"), &pages).unwrap();
            documents
                .push(json!({"sha256":sha,"page_count":1,"pages_sha256":hash(pages.as_bytes())}));
        }
        write_json(
            &self.0.join("second-reader/manifest.json"),
            json!({
            "schema_version":1,"reader":"pypdf","reader_version":"0-test",
            "source_manifest_sha256":hash(&fs::read(self.0.join("source/manifest.json")).unwrap()),
            "documents":documents,"failures":[]}),
        );
    }
}

fn identities(result: &Value) -> BTreeSet<String> {
    result["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["document_sha256"].as_str().unwrap().to_owned())
        .collect()
}

/// One fabricated document's catalogue row, page and unconfirmed paragraph 26.
fn check_document(fixture: &Fixture, name: &str, standard: &str, label: &str, text: &str) {
    let sha = hash(&source(name));
    let catalogue = fixture.call("catalogue", &["--standard", standard, "--version", &sha]);
    assert_eq!(catalogue["results"].as_array().unwrap().len(), 1);
    assert_eq!(
        catalogue["results"][0]["version_metadata"][0]["version_label"],
        label
    );
    let page = fixture.call("page", &[&sha, "1"]);
    assert_eq!(page["text"], text);
    assert_eq!(page["document_sha256"], sha);
    assert_eq!(page["pdf_page"], 1);
    let paragraph = fixture.call("paragraph", &[&sha, "26"]);
    assert_eq!(paragraph["status"], "found_unconfirmed");
    assert_eq!(paragraph["second_reader"]["status"], "unavailable");
    assert_eq!(paragraph["candidate_count"], 1);
    let candidate = &paragraph["candidates"][0];
    assert_eq!(candidate["next_paragraph"], "27");
    assert_eq!(candidate["fragments"].as_array().unwrap().len(), 1);
    let fragment = &candidate["fragments"][0];
    assert_eq!(fragment["text"], text.lines().next().unwrap());
    assert_eq!(fragment["pdf_page"], 1);
    assert_eq!(fragment["start_line"], 1);
    assert_eq!(fragment["end_line"], 1);
    assert_eq!(fragment["page_text_sha256"], hash(text.as_bytes()));
}

/// Reading and statistics calls over the fabricated "new" PDF.
fn tool_calls(sha: &str) -> Vec<Value> {
    [
        (
            "search_aasb_pages",
            json!({"query":"cobalt","standard":"AASB 16","limit":5}),
        ),
        ("list_aasb_documents", json!({"standard":"AASB 16"})),
        (
            "read_aasb_paragraph",
            json!({"document_sha256":sha,"label":"26"}),
        ),
        (
            "verify_aasb_quote",
            json!({"document_sha256":sha,"page":1,"quote":"Fabricated cobalt"}),
        ),
        ("read_aasb_page", json!({"document_sha256":sha,"page":1})),
        ("get_aasb_stats", json!({})),
        ("browse_aasb_document", json!({"version":sha})),
    ]
    .into_iter()
    .zip(3..)
    .map(|((name, arguments), id)| {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":arguments}})
    })
    .collect()
}

fn mcp_lines(requests: &[Value]) -> String {
    requests.iter().map(|r| format!("{r}\n")).collect()
}

/// Run `mcp ROOT` on `requests` until stdin closes; return its replies and stderr.
fn mcp(root: &Path, requests: &[Value]) -> (Vec<Value>, String) {
    mcp_input(root, &mcp_lines(requests))
}

/// Run `mcp ROOT` on raw `input` lines until stdin closes; return its replies and stderr.
fn mcp_input(root: &Path, input: &str) -> (Vec<Value>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
        .arg("mcp")
        .arg(root)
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
    assert!(output.status.success());
    let replies = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (replies, String::from_utf8(output.stderr).unwrap())
}

fn tool_names(reply: &Value) -> Vec<&str> {
    reply["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect()
}

const CONTEXT_DOCUMENTS: [(&str, &str, &str, &str); 2] = [
    (
        "sequence",
        "AASB 16",
        "Fabricated sequence",
        "24 Fabricated opening paragraph.\n25 Fabricated second requirement.\n26 Fabricated amber lease requirement.\n27 Fabricated fourth requirement.\n28 Fabricated closing paragraph.",
    ),
    (
        "repeat",
        "AASB 1",
        "Fabricated repeat",
        "5 Fabricated opening note.\n6 Fabricated violet note.\n5 Fabricated repeated note.\n6 Fabricated violet guidance.",
    ),
];

/// The stderr of a command that must fail.
fn failure(arguments: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_aasb-corpus"))
        .args(arguments)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{arguments:?}");
    String::from_utf8(output.stderr).unwrap()
}

const CITING_DOCUMENTS: [(&str, &str, &str, &str); 4] = [
    (
        "leases-old",
        "AASB 16",
        "Fabricated older",
        "26 Fabricated amber lease requirement.\n27 Next fabricated paragraph.",
    ),
    (
        "leases-new",
        "AASB 16",
        "Fabricated newer",
        "26 Fabricated amber lease requirement.\n27 Next fabricated paragraph.",
    ),
    (
        "tier",
        "AASB 1060",
        "Fabricated tier",
        "1 Fabricated note; see paragraph 26 of AASB 16.\n2 Next fabricated note.",
    ),
    (
        "amending",
        "",
        "",
        "5 Paragraphs 26 and 27 of AASB 16 are fabricated.\n6 Next fabricated amendment.",
    ),
];

/// A catalogue that states periods, a tier title and an amending standard, as the
/// captured catalogue does.
fn citing_fixture() -> Fixture {
    let fixture = Fixture::with(&CITING_DOCUMENTS);
    let url = |name: &str| format!("https://example.invalid/{name}.pdf");
    write_json(
        &fixture.0.join("catalogue.json"),
        json!({"retrieved_date":"2026-10-15",
        "listings":[{"standard":"AASB 1060","title":"Fabricated Simplified Disclosures for Tier 2 Entities"}],
        "versions":[
            {"standard":"AASB 16","version_label":"Fabricated older","download_url":url("leases-old"),
             "applies_to_periods_text":"Applies to periods beginning on or after 1 January 2019 but before 1 January 2027"},
            {"standard":"AASB 16","version_label":"Fabricated newer","download_url":url("leases-new"),
             "applies_to_periods_text":"Applies to periods beginning on or after 1 January 2027"},
            {"standard":"AASB 1060","version_label":"Fabricated tier","download_url":url("tier")}],
        "amendments":[{"title":"AASB 2099-1 Amendments to Australian Accounting Standards – Fabricated",
            "download_url":url("amending"),"parent_standards":["AASB 16"]}]}),
    );
    fixture.call("build", &[]);
    fixture
}

/// A built snapshot of one fabricated AASB S2 PDF with 2 paragraphs that state a disclosure.
fn s2_fixture() -> (Fixture, String) {
    let fixture = Fixture::with(&[(
        "s2",
        "AASB S2",
        "Fabricated S2",
        "1 An entity shall disclose fabricated climate information.\n2 An entity shall also disclose fabricated targets.\n3 A fabricated note with no requirement.",
    )]);
    fixture.call("build", &[]);
    let sha = hash(&source("s2"));
    (fixture, sha)
}

/// A gap analysis that answers the first requirement as satisfied and the rest as not.
fn gap_answer(checklist: &Value, sha: &str) -> Value {
    let results: Vec<Value> = checklist["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(n, requirement)| {
            let id = requirement["id"].clone();
            if n == 0 {
                json!({"id":id,"status":"satisfied","quote":"Fabricated words","location":"page 1"})
            } else {
                json!({"id":id,"status":"not_satisfied","missing":"The fabricated element"})
            }
        })
        .collect();
    json!({"document_sha256":sha,"results":results})
}

fn context_labels(candidate: &Value, side: &str) -> Vec<String> {
    candidate["context"][side]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["paragraph"].as_str().unwrap().to_owned())
        .collect()
}

mod citations;
mod context;
mod dates;
mod disclosure;
mod examples;
mod mcp;
mod missing;
#[cfg(target_os = "linux")]
mod offline;
mod references;
