// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Group the original fixtures and tests by subject.

use super::build::{finish_tables, insert_paragraphs, schema};
use super::lookup::{stored_paragraph_sql, stored_paragraphs};
use super::quote::MAX_PAGE_WORDS;
use super::ranking::{Wording, near_tie, order_terms, wording, wording_swap};
use super::search::selected_documents;
use super::second_reader::{ReaderFailure, SecondReader, check_second_reader};
use super::verify::{check_citations, check_derived};
use super::*;

/// Fixture snapshot folder, removed when the test finishes.
struct Fixture(std::path::PathBuf);
impl std::ops::Deref for Fixture {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn fixture() -> Fixture {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-data")
        .join(format!("{}-{unique}-{count}", std::process::id()));
    fs::create_dir_all(root.join("source")).unwrap();
    let content =
        b"Fabricated source bytes from the Croft Manor library for an index contract test";
    let sha = hash(content);
    fs::write(root.join("source/sample.pdf"), content).unwrap();
    let sources = json!({"files":[{"filename":"sample.pdf","source_url":"https://example.invalid/sample.pdf","sha256":sha,"page_count":1}]});
    fs::write(
        root.join("source/manifest.json"),
        serde_json::to_vec(&sources).unwrap(),
    )
    .unwrap();
    let folder = root.join("extracted").join(&sha);
    fs::create_dir_all(&folder).unwrap();
    let pages = "{\"page\":1,\"text\":\"A fabricated lease liability\",\"provenance\":\"native\",\"needs_review\":false}\n";
    fs::write(folder.join("pages.jsonl"), pages).unwrap();
    let extraction = json!({"source_manifest_sha256":file_hash(&root.join("source/manifest.json")).unwrap(),
            "documents":[{"sha256":sha,"page_count":1,"pages_sha256":hash(pages.as_bytes())}],"failures":[]});
    fs::write(
        root.join("extracted/manifest.json"),
        serde_json::to_vec(&extraction).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("catalogue.json"),
        "{\"versions\":[],\"amendments\":[]}",
    )
    .unwrap();
    Fixture(root)
}
fn grade_quote(quote: &str, text: &str) -> Result<Value> {
    let norm = literal(quote);
    let words: Vec<&str> = norm.split_whitespace().collect();
    let prepared = PreparedQuote::new(quote, &norm, &words)?;
    let mut scratch = QuoteScratch::new(prepared.words.len());
    prepared.grade(text, &mut scratch)
}
fn grade(quote: &str, text: &str) -> Value {
    grade_quote(quote, text).unwrap()["grade"].clone()
}

/// Fixture snapshot whose only source PDF is indexed with 3 fabricated pages.
fn quote_fixture() -> (Fixture, Connection, String) {
    let root = fixture();
    let sources: Sources = read_json(&root.join("source/manifest.json")).unwrap();
    let sha = sources.files[0].sha256.clone();
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    connection
        .execute(
            "INSERT INTO documents VALUES(?1,3,'[{\"filename\":\"sample.pdf\"}]','[]',?1)",
            [&sha],
        )
        .unwrap();
    for (number, text, provenance) in [
        (1, "A fabricated lease\nliability is measured.", "native"),
        (2, "A fabricated lease liability is measured.", "native"),
        (3, "A fabricated lease liability is measured.", "ocr"),
    ] {
        connection.execute("INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review) VALUES(?1,?2,?3,?4,?5,?6)",
                params![sha,number,text,hash(text.as_bytes()),provenance,provenance == "ocr"]).unwrap();
    }
    (root, connection, sha)
}

/// `count` distinct 6-character words with the given first letter.
fn distinct_words(letter: char, count: usize) -> String {
    (0..count).map(|n| format!("{letter}{n:05} ")).collect()
}
fn paragraph_fixture() -> (Fixture, Connection, String) {
    let root = fixture();
    let sources: Sources = read_json(&root.join("source/manifest.json")).unwrap();
    let sha = sources.files[0].sha256.clone();
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    let text = "35 A fabricated requirement.\n36 Next requirement.";
    connection
        .execute(
            "INSERT INTO documents VALUES(?1,1,'[{\"filename\":\"sample.pdf\"}]','[]',?1)",
            [&sha],
        )
        .unwrap();
    connection.execute("INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review) VALUES(?1,1,?2,?3,'native',0)",
            params![sha, text, hash(text.as_bytes())]).unwrap();
    store_paragraphs(&connection);
    (root, connection, sha)
}
fn lookup_35(root: &Path, connection: &Connection, sha: &str) -> Result<Value> {
    paragraph(root, connection, sha, "35", None, None)
}
/// Stores the paragraphs and document facts of what was inserted so far, as `build` does.
fn store_paragraphs(connection: &Connection) {
    connection
        .execute_batch("DELETE FROM paragraphs; DELETE FROM document_facts;")
        .unwrap();
    insert_facts(connection, &json!({})).unwrap();
    let mut statement = connection.prepare("SELECT sha256 FROM documents").unwrap();
    let documents: Vec<String> = statement
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<std::result::Result<_, _>>()
        .unwrap();
    for sha in documents {
        let pages = document_pages(connection, &sha).unwrap();
        insert_paragraphs(connection, &sha, &pages, None).unwrap();
    }
}

fn search_fixture() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    for (id, standard) in [('a', "AASB 1"), ('b', "AASB 16"), ('c', "AASB 16")] {
        let sha = id.to_string().repeat(64);
        let metadata = json!([{"standard":standard,"version_label":format!("Fabricated {id}"),"applies_to_periods_text":"Fabricated period"}]);
        connection
            .execute(
                "INSERT INTO documents VALUES(?1,3,'[]',?2,?1)",
                params![sha, metadata.to_string()],
            )
            .unwrap();
        for number in 1..=3 {
            let text = "35 A fabricated lease liability requirement.\n36 Next requirement.";
            connection.execute("INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review) VALUES(?1,?2,?3,?4,'native',0)",
                    params![sha,number,text,hash(text.as_bytes())]).unwrap();
        }
    }
    connection
        .execute("INSERT INTO pages_fts(pages_fts) VALUES('rebuild')", [])
        .unwrap();
    store_paragraphs(&connection);
    connection
}

fn ordered_paragraph_fixture() -> (Connection, String) {
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    let sha = "a".repeat(64);
    connection
        .execute("INSERT INTO documents VALUES(?1,1,'[]','[]',?1)", [&sha])
        .unwrap();
    for i in 0..25 {
        let text = if i == 19 || i == 20 {
            "cash flow investing"
        } else {
            "investing cash flows"
        };
        connection.execute(
                "INSERT INTO paragraphs(document_sha256,ordinal,label,pdf_page,needs_review,candidate,text)
                 VALUES(?1,?2,?2,1,0,'{}',?3)", params![sha,i,text]
            ).unwrap();
    }
    finish_tables(&connection, &json!({})).unwrap();
    (connection, sha)
}

fn assert_shortlist_slices(
    connection: &Connection,
    sha: &str,
    query: &str,
    stem: bool,
    all: &Value,
) {
    let mut options = QueryOptions {
        paragraphs: true,
        stem,
        version: Some(sha.to_owned()),
        ..Default::default()
    };
    for (offset, limit) in [(3, 2), (4, 1), (4, 2), (5, 1)] {
        options.offset = offset;
        options.limit = limit;
        let slice = search(connection, query, &options).unwrap();
        let start = offset as usize;
        let end = (start + limit as usize).min(6);
        assert_eq!(
            slice["results"].as_array().unwrap(),
            &all["results"].as_array().unwrap()[start..end],
            "stem={stem} offset={offset} limit={limit}"
        );
        assert_eq!(slice["has_more"], end < 6);
    }
}

const SOURCE: &[u8] =
    b"Fabricated source bytes from the Croft Manor library for an index contract test";

/// The error of a build over `fixture()` after `change` rewrites its files.
fn build_error(change: impl FnOnce(&Path, &str)) -> String {
    let root = fixture();
    change(&root, &hash(SOURCE));
    let error = build(&root).unwrap_err().to_string();
    assert!(!root.join("index.sqlite3").exists());
    error
}

/// Edits the JSON file at `path` and, for the source manifest, keeps the extraction's
/// record of its digest current.
fn edit_json(root: &Path, path: &str, change: impl FnOnce(&mut Value)) {
    let mut value: Value = read_json(&root.join(path)).unwrap();
    change(&mut value);
    fs::write(root.join(path), value.to_string()).unwrap();
    if path == "source/manifest.json" {
        let digest = file_hash(&root.join(path)).unwrap();
        let record = root.join("extracted/manifest.json");
        let mut extraction: Value = read_json(&record).unwrap();
        extraction["source_manifest_sha256"] = json!(digest);
        fs::write(record, extraction.to_string()).unwrap();
    }
}

/// Reference dense DP matching the original `grade_quote` recurrence and tie-breaking.
fn dense_longest_run(quote_words: &[&str], page_words: &[&str]) -> (usize, usize) {
    let (mut length, mut end) = (0, 0);
    let mut run = vec![0; quote_words.len() + 1];
    for &word in page_words {
        for j in (1..=quote_words.len()).rev() {
            run[j] = if quote_words[j - 1] == word {
                run[j - 1] + 1
            } else {
                0
            };
            if run[j] > length {
                (length, end) = (run[j], j);
            }
        }
    }
    (length, end)
}

mod manifests;
mod paragraphs;
mod quotes;
mod search;
mod selection;
mod verification;
