// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Group manifest tests and check how the reader handles trailing data.

use super::*;

#[test]
fn local_json_requires_a_single_complete_value() {
    let root = fixture();
    let path = root.join("answer.json");
    fs::write(&path, "[1] \n").unwrap();
    assert_eq!(read_json::<Value>(&path).unwrap(), json!([1]));
    for invalid in ["[1", "{} {}", "null trailing"] {
        fs::write(&path, invalid).unwrap();
        assert!(read_json::<Value>(&path).is_err());
    }
}

#[test]
fn complete_build_verifies_and_refuses_to_replace_an_index() {
    let root = fixture();
    assert_eq!(build(&root).unwrap()["pages"], 1);
    let connection = open(&root).unwrap();
    let verified = verify(&root, &connection).unwrap();
    assert_eq!(verified["verified"], true);
    assert_eq!(
        verified["index_sha256"],
        file_hash(&root.join("index.sqlite3")).unwrap()
    );
    assert!(build(&root).is_err());
    fs::write(root.join("source/sample.pdf"), b"Changed source").unwrap();
    assert!(verify(&root, &connection).is_err());
}
#[test]
fn oversized_paragraphs_keep_their_search_text() {
    let text = format!(
        "35 A fabricated requirement {}.\nfabricatedmarker ends it.\n36 Next.",
        "word ".repeat(14_000)
    );
    let pages = [Page {
        page: 1,
        text,
        provenance: "native".into(),
        needs_review: false,
    }];
    let rows = paragraph_rows(&pages, None).unwrap();
    let (_, label, _, review, candidate, search) = &rows[0];
    assert_eq!(label, "35");
    assert!(review);
    assert_eq!(candidate["fragments"][0]["text"], Value::Null);
    assert!(search.starts_with("35 A fabricated requirement word"));
    assert!(search.ends_with("fabricatedmarker ends it."));
}

#[test]
fn verify_refuses_a_paragraph_table_that_differs_from_the_pages() {
    let root = fixture();
    build(&root).unwrap();
    let connection = Connection::open(root.join("index.sqlite3")).unwrap();
    assert_eq!(verify(&root, &connection).unwrap()["verified"], true);
    // The fixture page has no paragraph anchor, so any stored row is stale.
    connection
            .execute(
                "INSERT INTO paragraphs(document_sha256,ordinal,label,pdf_page,needs_review,candidate,text)
                SELECT sha256,0,'1',1,0,'{}','' FROM documents",
                [],
            )
            .unwrap();
    assert!(verify(&root, &connection).is_err());
}
#[test]
fn changed_extraction_cannot_publish_an_index() {
    let root = fixture();
    let extraction: Extraction = read_json(&root.join("extracted/manifest.json")).unwrap();
    fs::write(
        root.join("extracted")
            .join(&extraction.documents[0].sha256)
            .join("pages.jsonl"),
        "changed",
    )
    .unwrap();
    assert!(build(&root).is_err());
    assert!(!root.join("index.sqlite3").exists());
    // A failed build must not leave a staging file that blocks a corrected rebuild.
    assert!(!root.join("index.sqlite3.partial").exists());
}
