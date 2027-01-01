// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn derived_checks_reject_invalid_stored_row_types() {
    let (root, connection, sha) = paragraph_fixture();
    connection
        .execute("UPDATE pages SET provenance=x'FF'", [])
        .unwrap();
    let page_error = document_pages(&connection, &sha).err().unwrap();
    connection
        .execute_batch("UPDATE pages SET provenance='native'; UPDATE documents SET metadata=x'FF';")
        .unwrap();
    let metadata_error = check_derived(&root, &connection).unwrap_err();
    connection
            .execute(
                "INSERT INTO citations(citing_document_sha256,pdf_page,line,cited_standard,cited_label,kind)
                 VALUES(?1,'invalid',1,'AASB 16','35','standard')",
                [&sha],
            )
            .unwrap();
    let citation_error = check_citations(&connection, &sha, "[]", &[]).unwrap_err();
    for (error, column) in [
        (page_error, "provenance"),
        (metadata_error, "metadata"),
        (citation_error, "pdf_page"),
    ] {
        assert!(
            matches!(error.downcast_ref::<rusqlite::Error>(),
                    Some(rusqlite::Error::InvalidColumnType(_, name, _)) if name == column),
            "{error}"
        );
    }
}

#[test]
fn ordered_terms_require_distinct_plain_words_in_one_version() {
    let options = QueryOptions {
        stem: true,
        paragraphs: true,
        version: Some("a".repeat(64)),
        ..Default::default()
    };
    for query in [
        "cash flow",
        "cash AND flow",
        "cash OR flow",
        "cash NOT flow",
        "cash flow Cash",
        "cash flow invest*",
        "cash \"flow from\" investing",
        "one two three four five six seven eight nine",
    ] {
        assert!(order_terms(query, &options).is_none(), "{query}");
    }
    let words = order_terms("Cash  flow\tinvesting", &options).unwrap();
    assert_eq!(
        wording("26 cash and cash FLOW from investing.", &words),
        Wording::InOrder(5)
    );
    assert_eq!(
        wording("flows, cashflow and investing", &words),
        Wording::StemOnly
    );
    assert_eq!(
        wording("Flow then cash flow from investing", &words),
        Wording::Literal(5)
    );
}

#[test]
fn wording_prefers_query_order_without_displacing_literal_hits() {
    use Wording::{InOrder, Literal, StemOnly};
    let mut matches = [
        StemOnly,
        StemOnly,
        StemOnly,
        Literal(4),
        StemOnly,
        Literal(4),
        InOrder(4),
    ];
    assert_eq!(wording_swap(&matches), Some((4, 6)));
    assert_eq!(wording_swap(&matches[..6]), None);
    matches[3] = StemOnly;
    assert_eq!(wording_swap(&matches[..6]), Some((3, 5)));
    matches[0] = InOrder(4);
    assert_eq!(wording_swap(&matches), None);
}

#[test]
fn shortlist_requires_a_tighter_ordered_match_and_a_small_score_gap() {
    use Wording::{InOrder, Literal};
    let mut pair = [InOrder(10), InOrder(9)];
    assert!(near_tie(&pair, [200.0, 199.0]));
    assert!(!near_tie(&pair, [200.0, 198.9]));
    assert!(!near_tie(&pair, [200.0, 200.0]));
    assert!(!near_tie(&pair[..1], [200.0, 199.0]));
    pair[0] = Literal(12);
    assert!(near_tie(&pair, [200.0, 199.0]));
    pair[1] = InOrder(12);
    assert!(!near_tie(&pair, [200.0, 199.0]));
    pair[1] = Literal(4);
    assert!(!near_tie(&pair, [200.0, 199.0]));
}

#[test]
fn document_bounds_cache_pages_paragraphs_and_empty_documents() {
    let connection = search_fixture();
    let empty = "e".repeat(64);
    connection
        .execute("INSERT INTO documents VALUES(?1,0,'[]','[]',?1)", [&empty])
        .unwrap();
    let sha = "a".repeat(64);
    let mut cache = SearchCache::default();
    let page_bounds = document_bounds(&connection, "pages", &sha, Some(&mut cache)).unwrap();
    assert!(page_bounds.is_some());
    assert_eq!(cache.pages.get(&sha).copied(), Some(page_bounds));
    assert_eq!(
        document_bounds(&connection, "pages", &sha, Some(&mut cache)).unwrap(),
        page_bounds
    );
    let para_bounds = document_bounds(&connection, "paragraphs", &sha, Some(&mut cache)).unwrap();
    assert!(para_bounds.is_some());
    assert_eq!(
        document_bounds(&connection, "paragraphs", &sha, Some(&mut cache)).unwrap(),
        para_bounds
    );
    for _ in 0..2 {
        assert_eq!(
            document_bounds(&connection, "paragraphs", &empty, Some(&mut cache)).unwrap(),
            None
        );
    }
}

#[test]
fn search_cache_covers_version_and_standard_lookups() {
    let connection = search_fixture();
    let rebuild = "INSERT INTO paragraphs_stem(paragraphs_stem) VALUES('rebuild')";
    connection.execute(rebuild, []).unwrap();
    let (sha, doc_b) = ("a".repeat(64), "b".repeat(64));
    let mut cache = SearchCache::default();
    let run = |o: &QueryOptions, c: &mut SearchCache| {
        search_with_cache(&connection, "lease", o, Some(c)).unwrap()
    };
    let mut opts = QueryOptions {
        paragraphs: true,
        stem: true,
        version: Some(sha.clone()),
        ..Default::default()
    };
    let first = run(&opts, &mut cache);
    assert_eq!(cache.schema_version, Some(4));
    assert!(cache.known_versions.contains(&sha) && cache.documents.contains_key(&sha));
    assert_eq!(first, run(&opts, &mut cache));
    opts.standard = Some("AASB 16".into());
    assert_eq!(run(&opts, &mut cache)["results"], json!([]));
    opts.version = Some(doc_b.clone());
    let b_miss = run(&opts, &mut cache);
    assert_eq!(b_miss["results"][0]["document_sha256"], doc_b);
    assert_eq!(b_miss, run(&opts, &mut cache));
    opts.version = None;
    opts.standard = Some("aasb16".into());
    let std_miss = run(&opts, &mut cache);
    assert!(cache.standards.contains_key("AASB16"));
    assert_eq!(std_miss, run(&opts, &mut cache));
    opts.standard = Some("AASB 999".into());
    assert_eq!(run(&opts, &mut cache)["results"], json!([]));
    assert!(!cache.standards.contains_key("AASB999"));
}

#[test]
fn search_cache_reports_missing_versions_empty_docs_and_missing_tables() {
    let connection = search_fixture();
    let rebuild = "INSERT INTO paragraphs_stem(paragraphs_stem) VALUES('rebuild')";
    connection.execute(rebuild, []).unwrap();
    let empty = "e".repeat(64);
    connection
        .execute("INSERT INTO documents VALUES(?1,0,'[]','[]',?1)", [&empty])
        .unwrap();
    let mut cache = SearchCache::default();
    let mut opts = QueryOptions {
        paragraphs: true,
        stem: true,
        version: Some("f".repeat(64)),
        ..Default::default()
    };
    for standard in [Some("AASB 16".into()), None] {
        opts.standard = standard;
        let err = search_with_cache(&connection, "lease", &opts, Some(&mut cache)).unwrap_err();
        assert_eq!(err.to_string(), "version is not present in this snapshot");
    }
    assert!(catalogue(&connection, &opts).is_err());
    opts.version = Some(empty);
    let empty_res = search_with_cache(&connection, "lease", &opts, Some(&mut cache)).unwrap();
    assert_eq!(empty_res["results"], json!([]));
    let missing_docs = Connection::open_in_memory().unwrap();
    for standard in [None, Some("AASB 16".into())] {
        let missing = QueryOptions {
            version: Some("a".repeat(64)),
            standard,
            ..Default::default()
        };
        let err = selected_documents(&missing_docs, &missing, None).unwrap_err();
        assert!(err.to_string().contains("no such table: documents"));
    }
}

#[test]
fn label_lookup_skips_unrelated_rows_and_preserves_reading_order() -> Result<()> {
    use rusqlite::StatementStatus;

    let (connection, sha) = ordered_paragraph_fixture();
    for ordinal in [27, 26, -1] {
        connection.execute(
            "INSERT INTO paragraphs VALUES(NULL,?1,?2,'35',1,0,'{}','')",
            params![sha, ordinal],
        )?;
    }
    let range = (0, i64::MAX);
    let lookup = || stored_paragraphs(&connection, &sha, Some("35"), range);
    let rows = lookup()?;
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [26, 27]);

    let miss_steps = || -> Result<i32> {
        let label = Some("99");
        let mut query = connection.prepare(stored_paragraph_sql(label))?;
        let found = query.exists(params![sha, label, range.0, range.1])?;
        assert!(!found, "the fixture has no paragraph 99");
        Ok(query.get_status(StatementStatus::VmStep))
    };
    let indexed = miss_steps()?;
    connection.execute_batch("DROP INDEX paragraphs_label; PRAGMA user_version=3;")?;
    assert_eq!(lookup()?, rows);
    assert!(
        indexed < miss_steps()?,
        "a missing label should use the index"
    );
    Ok(())
}
