// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn source_names_cannot_escape_the_snapshot() {
    for name in ["", ".", "..", "../a.pdf", "a/b.pdf", "a\\b.pdf", "C:foo"] {
        assert!(filename(name).is_err());
    }
    assert_eq!(filename("001-source.pdf").unwrap(), "001-source.pdf");
}
#[test]
fn fts_search_and_page_lookup_preserve_citations() {
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    let sha = "a".repeat(64);
    connection.execute("INSERT INTO documents VALUES(?1,1,?2,'[]',?1)",params![sha,"[{\"filename\":\"sample.pdf\",\"source_url\":\"https://example.invalid/sample.pdf\"}]"]).unwrap();
    connection
        .execute(
            "INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review)
            VALUES(?1,1,'A lease liability is measured here',?2,'native',0)",
            params![sha, hash(b"A lease liability is measured here")],
        )
        .unwrap();
    connection
        .execute("INSERT INTO pages_fts(pages_fts) VALUES('rebuild')", [])
        .unwrap();
    let found = search(&connection, "\"lease liability\"", &QueryOptions::default()).unwrap();
    assert_eq!(found["results"][0]["pdf_page"], 1);
    assert_eq!(found["results"][0]["sources"][0]["filename"], "sample.pdf");
    assert_eq!(
        page(&connection, &sha, 1, None).unwrap()["text"],
        "A lease liability is measured here"
    );
    assert!(page(&connection, &sha, 2, None).is_err());
    assert!(search(&connection, "   ", &QueryOptions::default()).is_err());
    assert!(search(&connection, "\"", &QueryOptions::default()).is_err());
}
#[test]
fn paragraph_lookup_requires_an_unchanged_second_reading() {
    let (root, connection, sha) = paragraph_fixture();
    let source_manifest = root.join("source/manifest.json");
    let status = || lookup_35(&root, &connection, &sha).map(|r| r["status"].clone());
    assert_eq!(status().unwrap(), "found_unconfirmed");
    let folder = root.join("second-reader");
    fs::create_dir_all(folder.join(&sha)).unwrap();
    let entry = |digest: &str| json!([{"sha256":sha,"page_count":1,"pages_sha256":digest}]);
    let write = |pages: &str, change: &dyn Fn(&mut Value)| {
        fs::write(folder.join(&sha).join("pages.jsonl"), pages).unwrap();
        let mut manifest = json!({"schema_version":1,"reader":"pypdf","reader_version":"0-test",
                "source_manifest_sha256":file_hash(&source_manifest).unwrap(),
                "documents":entry(&hash(pages.as_bytes())),"failures":[]});
        change(&mut manifest);
        fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
    };
    let reading = "{\"page\":1,\"text\":\"35 A fabri cated requirement. 36 Next\"}\n";
    write(reading, &|_| {});
    assert_eq!(status().unwrap(), "found");
    let other = "{\"page\":1,\"text\":\"35 Another requirement. 36 Next\"}\n";
    write(other, &|_| {});
    assert_eq!(status().unwrap(), "needs_review");
    // A recorded pypdf failure for this PDF is the only other unavailable case.
    write(reading, &|m| {
        m["documents"] = json!([]);
        m["failures"] = json!([{"filename":"sample.pdf","sha256":sha,"error":"fabricated"}]);
    });
    assert_eq!(status().unwrap(), "found_unconfirmed");
    let stale: [&dyn Fn(&mut Value); 7] = [
        &|m| m["documents"] = entry(&hash(other.as_bytes())),
        &|m| m["documents"] = json!([]),
        &|m| m["failures"] = json!([{"sha256":sha}]),
        &|m| m["schema_version"] = json!(2),
        &|m| m["reader"] = json!("another reader"),
        &|m| m["source_manifest_sha256"] = json!("0".repeat(64)),
        &|m| m["documents"][0]["page_count"] = json!(2),
    ];
    for change in stale {
        write(reading, change);
        assert!(status().is_err());
    }
    let two = format!("{reading}{{\"page\":2,\"text\":\"\"}}\n");
    write(&two, &|_| {});
    assert!(status().is_err());
    write("{\"page\":2,\"text\":\"\"}\n", &|_| {});
    assert!(status().is_err());
    write(reading, &|_| {});
    check_changed_reader(&source_manifest, &folder, status);
}

fn check_changed_reader(source_manifest: &Path, folder: &Path, status: impl Fn() -> Result<Value>) {
    let original = fs::read(source_manifest).unwrap();
    fs::write(source_manifest, [original.as_slice(), b" "].concat()).unwrap();
    assert!(status().is_err());
    fs::write(source_manifest, original).unwrap();
    assert_eq!(status().unwrap(), "found");
    fs::remove_file(folder.join("manifest.json")).unwrap();
    assert!(status().is_err());
}
#[test]
fn source_problems_are_reported_when_a_wordless_fragment_needs_review() {
    let (root, connection, sha) = paragraph_fixture();
    let first = "35 A fabricated requirement.";
    connection
        .execute(
            "UPDATE pages SET text=?1,text_sha256=?2",
            params![first, hash(first.as_bytes())],
        )
        .unwrap();
    let second = "--\n36 Next requirement.";
    connection.execute("INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review) VALUES(?1,2,?2,?3,'native',0)",
            params![sha, second, hash(second.as_bytes())]).unwrap();
    store_paragraphs(&connection);
    fs::write(root.join("source/sample.pdf"), b"Replaced fabricated bytes").unwrap();
    let result = paragraph(&root, &connection, &sha, "35", None, None).unwrap();
    assert_eq!(result["candidates"][0]["fragments"][1]["text"], "--");
    assert_eq!(result["status"], "needs_review");
    assert_eq!(result["second_reader"]["status"], "source_changed");
    assert_eq!(
        result["second_reader"]["reasons"],
        json!(["Source PDF file sample.pdf no longer matches the document hash."])
    );
}
#[test]
fn a_replaced_or_removed_source_pdf_is_never_confirmed() {
    let (root, connection, sha) = paragraph_fixture();
    let folder = root.join("second-reader");
    fs::create_dir_all(folder.join(&sha)).unwrap();
    let pages = "{\"page\":1,\"text\":\"35 A fabricated requirement. 36 Next\"}\n";
    fs::write(folder.join(&sha).join("pages.jsonl"), pages).unwrap();
    let manifest = json!({"schema_version":1,"reader":"pypdf","reader_version":"0-test",
            "source_manifest_sha256":file_hash(&root.join("source/manifest.json")).unwrap(),
            "documents":[{"sha256":sha,"page_count":1,"pages_sha256":hash(pages.as_bytes())}],
            "failures":[]});
    fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
    let lookup = || paragraph(&root, &connection, &sha, "35", None, None).unwrap();
    assert_eq!(lookup()["status"], "found");
    let source = root.join("source/sample.pdf");
    fs::write(&source, b"Replaced fabricated bytes").unwrap();
    let replaced = lookup();
    assert_eq!(replaced["status"], "found_unconfirmed");
    assert_eq!(replaced["second_reader"]["status"], "source_changed");
    assert_eq!(
        replaced["second_reader"]["reasons"],
        json!(["Source PDF file sample.pdf no longer matches the document hash."])
    );
    fs::remove_file(&source).unwrap();
    let removed = lookup();
    assert_eq!(removed["status"], "found_unconfirmed");
    assert_eq!(
        removed["second_reader"]["reasons"],
        json!(["Source PDF file sample.pdf is missing or unreadable."])
    );
}
#[test]
fn whitespace_pages_are_counted_for_review() {
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    let sha = "b".repeat(64);
    connection
        .execute("INSERT INTO documents VALUES(?1,1,'[]','[]',?1)", [&sha])
        .unwrap();
    for (page, text) in [(1, "\n\t\u{a0}"), (2, "Reviewable text")] {
        connection
            .execute(
                "INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review)
                    VALUES(?1,?2,?3,?4,'native',1)",
                params![sha, page, text, hash(text.as_bytes())],
            )
            .unwrap();
    }
    assert_eq!(stats(&connection).unwrap()["empty_pages"], 1);
}

#[test]
fn catalogue_handles_legacy_documents_and_caps_citations_by_kind() {
    let connection = search_fixture();
    connection.execute_batch("PRAGMA user_version=3;").unwrap();
    let documents = matching_documents(&connection, &QueryOptions::default()).unwrap();
    assert_eq!(documents.len(), 3);
    assert!(documents[0].get("validity").is_none());

    for (line, kind) in (1..=21)
        .map(|line| (line, "standard"))
        .chain([(1, "other")])
    {
        connection
                .execute(
                    "INSERT INTO citations(citing_document_sha256,pdf_page,line,cited_standard,cited_label,kind)
                    VALUES(?1,1,?2,'AASB16','35',?3)",
                    params!["a".repeat(64), line, kind],
                )
                .unwrap();
    }
    let citations = cited_by(&connection, &[json!({"standard":"AASB 16"})], "35").unwrap();
    assert_eq!(citations["total"], 22);
    assert_eq!(citations["truncated"], true);
    assert_eq!(citations["standards"].as_array().unwrap().len(), 20);
    assert_eq!(citations["other"].as_array().unwrap().len(), 1);
}
