// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn a_build_names_the_input_that_changed() {
    let zeros = "0".repeat(64);
    assert_eq!(
        build_error(|root, _| edit_json(root, "extracted/manifest.json", |m| {
            m["source_manifest_sha256"] = json!(zeros);
        })),
        "extraction failures or changed source manifest"
    );
    assert_eq!(
        build_error(|root, _| edit_json(root, "extracted/manifest.json", |m| {
            m["documents"] = json!([]);
        })),
        "extraction document coverage differs"
    );
    assert_eq!(
        build_error(|root, _| fs::write(root.join("source/sample.pdf"), b"Changed").unwrap()),
        "source changed: sample.pdf"
    );
    assert_eq!(
        build_error(|root, _| edit_json(root, "source/manifest.json", |m| {
            m["files"][0]["page_count"] = json!(2);
        })),
        "source and extraction page counts differ"
    );
    assert_eq!(
        build_error(|root, _| edit_json(root, "extracted/manifest.json", |m| {
            m["documents"][0]["pages_sha256"] = json!(zeros);
        })),
        "extracted pages changed"
    );
}

#[test]
fn replacing_a_file_after_reading_invalidates_the_pages() -> Result<()> {
    let root = fixture();
    let path = root
        .join("extracted")
        .join(hash(SOURCE))
        .join("pages.jsonl");
    let bytes = fs::read(&path)?;
    let consumed = Sha256::new_with_prefix(&bytes);
    fs::rename(&path, path.with_extension("previous"))?;
    fs::write(&path, b"replacement")?;
    assert!(!pages_match(&path, consumed, &hash(&bytes))?);
    Ok(())
}

#[test]
fn both_readers_reject_invalid_utf8_in_ignored_fields() -> Result<()> {
    let root = fixture();
    let sha = hash(SOURCE);
    let folder = root.join("extracted");
    let path = folder.join(&sha).join("pages.jsonl");
    let page = b"{\"page\":1,\"text\":\"text\",\"provenance\":\"native\",\"needs_review\":false,\"extra\":\"\xff\"}\n";
    fs::write(&path, page)?;
    edit_json(&root, "extracted/manifest.json", |m| {
        m["documents"][0]["pages_sha256"] = json!(hash(page));
    });
    let reader = SecondReaderIndex {
        reader_label: "test".into(),
        folder,
        documents: HashMap::from([(sha.clone(), (1, hash(page)))]),
        failures: HashSet::new(),
    };
    assert!(reader.reading(&sha, 1).is_err());
    assert!(build(&root).is_err());
    assert!(!root.join("index.sqlite3").exists());
    Ok(())
}

#[test]
fn indexing_refuses_pages_that_are_missing_reordered_or_changed_meanwhile() {
    let page = |number: u32| {
        format!(
            "{{\"page\":{number},\"text\":\"x\",\"provenance\":\"native\",\"needs_review\":false}}\n"
        )
    };
    let rewrite = |root: &Path, sha: &str, pages: &str| {
        fs::write(root.join("extracted").join(sha).join("pages.jsonl"), pages).unwrap();
        edit_json(root, "extracted/manifest.json", |m| {
            m["documents"][0]["pages_sha256"] = json!(hash(pages.as_bytes()));
        });
    };
    assert_eq!(
        build_error(|root, sha| rewrite(root, sha, &page(2))),
        "missing, duplicated or reordered page"
    );
    assert_eq!(
        build_error(|root, sha| rewrite(root, sha, &format!("{}{}", page(1), page(2)))),
        "page coverage differs or extraction changed during indexing"
    );
}

#[test]
fn a_damaged_index_fails_the_integrity_check() {
    let root = fixture();
    let path = root.join("scratch.sqlite3");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE t(a,b); CREATE INDEX i ON t(a); INSERT INTO t VALUES (1,2),(3,4);
                PRAGMA writable_schema=ON;
                UPDATE sqlite_master SET sql='CREATE INDEX i ON t(b)' WHERE name='i';",
        )
        .unwrap();
    check_integrity(&connection).unwrap();
    drop(connection);
    let error = check_integrity(&Connection::open(&path).unwrap()).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("SQLite integrity check failed: "),
        "{error}"
    );
}

#[test]
fn verify_names_the_stored_digest_or_count_that_differs() {
    for (change, expected) in [
        ("DELETE FROM pages", "indexed page count differs"),
        (
            "UPDATE pages SET text_sha256='0'",
            "indexed text digest differs",
        ),
    ] {
        let root = fixture();
        build(&root).unwrap();
        let writable = Connection::open(root.join("index.sqlite3")).unwrap();
        writable
            .execute_batch(&format!("PRAGMA writable_schema=ON; {change};"))
            .unwrap();
        assert_eq!(
            verify(&root, &writable).unwrap_err().to_string(),
            expected,
            "{change}"
        );
    }
    let root = fixture();
    build(&root).unwrap();
    let connection = open(&root).unwrap();
    let sha = hash(SOURCE);
    fs::write(root.join("extracted").join(&sha).join("pages.jsonl"), "{}").unwrap();
    assert_eq!(
        verify(&root, &connection).unwrap_err().to_string(),
        "extraction digest differs"
    );
}

#[test]
fn an_index_of_an_unknown_schema_is_not_opened() {
    let root = fixture();
    build(&root).unwrap();
    Connection::open(root.join("index.sqlite3"))
        .unwrap()
        .execute_batch("PRAGMA user_version=9")
        .unwrap();
    assert_eq!(
        open(&root).unwrap_err().to_string(),
        "unsupported corpus schema"
    );
}

#[test]
fn a_document_with_no_recorded_source_file_is_reported() {
    let root = fixture();
    let problems = source_problems(&root, &hash(SOURCE), &json!([])).unwrap();
    assert_eq!(
        problems,
        ["No source PDF file is recorded for this document."]
    );
}

#[test]
fn file_hash_streams_files_larger_than_one_chunk() {
    let root = fixture();
    let path = root.join("source/large.bin");
    let bytes: Vec<u8> = (0..200_000u32)
        .map(|i| (i.wrapping_mul(31) & 0xff) as u8)
        .collect();
    fs::write(&path, &bytes).unwrap();
    assert_eq!(file_hash(&path).unwrap(), hash(&bytes));
}

#[test]
fn sparse_dp_matches_dense_dp_across_pages_and_ties() {
    let cases = [
        ("a", "b"),
        ("a a b a a b", "a b"),
        ("x a b c a b c y", "a b c"),
        ("w0 w1 w2 w3 w4 w5", "w3 w4 w5"),
        ("w0 w1 w2 w3 w4 w5", "w0 w1 w2"),
        ("a b a b c d e f", "c d a b a b"),
        (
            "of\u{fb01}ce 40\u{2010}1 rule four five",
            "office 40-1 rule",
        ),
        ("a b c d e a b c d e", "z a b c d x a b c d"),
    ];
    for (quote, page) in cases {
        let norm_q = literal(quote);
        let norm_p = literal(page);
        let q_words: Vec<&str> = norm_q.split_whitespace().collect();
        let prepared = PreparedQuote::new(quote, &norm_q, &q_words).unwrap();
        let p_words: Vec<&str> = norm_p.split_whitespace().collect();
        let mut scratch = QuoteScratch::new(prepared.words.len());
        assert_eq!(
            prepared.longest_run(&p_words, &mut scratch),
            dense_longest_run(prepared.words, &p_words),
            "quote={quote:?} page={page:?}"
        );
        // A second page starting with the tail of 'quote' must not continue the
        // first page's run.
        let next_page = ["w4", "w5"];
        assert_eq!(
            prepared.longest_run(&next_page, &mut scratch),
            dense_longest_run(prepared.words, &next_page),
            "cross-page quote={quote:?}"
        );
    }
    assert!(PreparedQuote::new("  ", "  ", &[]).is_err());
    assert_eq!(grade("one two", "three four"), "none");
}

#[test]
fn sparse_dp_matches_dense_dp_on_random_inputs() {
    let vocab = ["a", "b", "c", "d"];
    let mut seed = 0x1234_5678_9abc_def0u64;
    let mut next_word = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        vocab[((seed >> 32) as usize) % vocab.len()]
    };
    for _ in 0..40 {
        let quote = (0..18).map(|_| next_word()).collect::<Vec<_>>().join(" ");
        let norm_q = literal(&quote);
        let q_words: Vec<&str> = norm_q.split_whitespace().collect();
        let prepared = PreparedQuote::new(&quote, &norm_q, &q_words).unwrap();
        let mut scratch = QuoteScratch::new(prepared.words.len());
        for _ in 0..5 {
            let page: Vec<&str> = (0..25).map(|_| next_word()).collect();
            assert_eq!(
                prepared.longest_run(&page, &mut scratch),
                dense_longest_run(prepared.words, &page)
            );
        }
    }
}

#[test]
fn build_and_verify_reuse_second_reader_index() {
    let root = fixture();
    let sha = hash(SOURCE);
    let folder = root.join("second-reader");
    fs::create_dir_all(folder.join(&sha)).unwrap();
    let reading = "{\"page\":1,\"text\":\"A fabricated lease liability\"}\n";
    fs::write(folder.join(&sha).join("pages.jsonl"), reading).unwrap();
    let manifest = json!({
        "schema_version": 1,
        "reader": "pypdf",
        "reader_version": "0-test",
        "source_manifest_sha256": file_hash(&root.join("source/manifest.json")).unwrap(),
        "documents": [{
            "sha256": sha,
            "page_count": 1,
            "pages_sha256": hash(reading.as_bytes()),
        }],
        "failures": [],
    });
    fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
    build(&root).unwrap();
    let connection = open(&root).unwrap();
    assert_eq!(verify(&root, &connection).unwrap()["verified"], true);
}

#[test]
fn matching_digest_does_not_make_a_source_manifest_valid() -> Result<()> {
    let root = fixture();
    let path = root.join("source/manifest.json");
    let original: Value = read_json(&path)?;
    let sha = hash(SOURCE);
    let check = |bytes: &[u8], digest: &str| {
        fs::write(&path, bytes)?;
        let manifest = SecondReader {
            schema_version: 1,
            reader: "pypdf".into(),
            reader_version: "test".into(),
            source_manifest_sha256: hash(bytes),
            documents: vec![],
            failures: vec![ReaderFailure {
                sha256: digest.to_owned(),
            }],
        };
        check_second_reader(&root, &manifest)
    };
    check(format!(" \n{original}\t").as_bytes(), &sha)?;
    let sequence = json!([null, original["files"]]);
    assert!(check(sequence.to_string().as_bytes(), &sha).is_err());
    assert!(check(format!("{original} {{}}").as_bytes(), &sha).is_err());
    let file = &original["files"][0];
    let mut aliases = json!({"files": [file, file]});
    check(aliases.to_string().as_bytes(), &sha)?;
    aliases["files"][1]["page_count"] = json!(2);
    assert!(check(aliases.to_string().as_bytes(), &sha).is_err());
    for (field, value) in [
        ("filename", json!("../outside.pdf")),
        ("sha256", json!("invalid")),
        ("page_count", json!(0)),
    ] {
        let mut changed = original.clone();
        changed["files"][0][field] = value;
        let digest = changed["files"][0]["sha256"]
            .as_str()
            .expect("fixture digest");
        assert!(
            check(changed.to_string().as_bytes(), digest).is_err(),
            "{field}"
        );
    }
    Ok(())
}

#[test]
fn read_bounded_enforces_byte_limit() {
    let root = fixture();
    let path = root.join("bounded.json");
    fs::write(&path, b"12345678").unwrap();
    assert_eq!(read_bounded(&path, 8).unwrap(), b"12345678");
    fs::write(&path, b"123456789").unwrap();
    assert_eq!(
        read_bounded(&path, 8).unwrap_err().to_string(),
        "Download manifest exceeds 8 bytes"
    );
}
