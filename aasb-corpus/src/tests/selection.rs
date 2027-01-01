// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn close_paragraphs_cross_the_page_boundary_within_one_version() {
    let connection = Connection::open_in_memory().unwrap();
    schema(&connection).unwrap();
    let (sha, other) = ("a".repeat(64), "b".repeat(64));
    for hash in [&sha, &other] {
        connection
            .execute("INSERT INTO documents VALUES(?1,1,'[]','[]',?1)", [hash])
            .unwrap();
    }
    // Put another document inside the row range. The final paragraph
    // is one word longer but introduces the query words together.
    let padding = "ordinary ".repeat(120);
    for i in 0..7 {
        let (hash, text) = match i {
            1 => (&other, "cash flow investing".to_owned()),
            6 => (&sha, format!("cash flow investing extra {padding}")),
            _ => (&sha, format!("cash {padding}flow investing")),
        };
        connection.execute(
                "INSERT INTO paragraphs(document_sha256,ordinal,label,pdf_page,needs_review,candidate,text)
                 VALUES(?1,?2,?2,1,0,'{}',?3)", params![hash,i,text]
            ).unwrap();
    }
    finish_tables(&connection, &json!({})).unwrap();
    let query = "cash flow investing";
    for stem in [false, true] {
        let mut options = QueryOptions {
            paragraphs: true,
            stem,
            version: Some(sha.clone()),
            limit: 5,
            ..Default::default()
        };
        let first = search(&connection, query, &options).unwrap();
        assert_eq!(first["results"][4]["ordinal"], 6);
        assert_eq!(first["next_offset"], 5);
        options.offset = 5;
        let next = search(&connection, query, &options).unwrap();
        assert_eq!(next["results"][0]["ordinal"], 5);
        assert_eq!(next["has_more"], false);
        options.offset = 0;
        options.limit = 6;
        let all = search(&connection, query, &options).unwrap();
        assert_eq!(all["results"][4], first["results"][4]);
        assert_eq!(all["results"][5], next["results"][0]);
        let reversed = search(&connection, "investing flow cash", &options).unwrap();
        assert_eq!(reversed["results"][4]["ordinal"], 5);
        assert_shortlist_slices(&connection, &sha, query, stem, &all);
    }
}

#[test]
fn ordered_paragraphs_keep_the_leaders_and_paginate_consistently() {
    let (connection, sha) = ordered_paragraph_fixture();
    let mut options = QueryOptions {
        paragraphs: true,
        stem: true,
        limit: 100,
        ..Default::default()
    };
    let query = "cash flow investing";
    let plain = search(&connection, query, &options).unwrap();
    assert_eq!(plain["results"][3]["ordinal"], 3);
    assert_eq!(plain["results"][19]["ordinal"], 19);
    options.version = Some(sha);
    for stem in [false, true] {
        options.stem = stem;
        options.limit = 100;
        options.offset = 0;
        let ranked = search(&connection, query, &options).unwrap();
        let hits = ranked["results"].as_array().unwrap();
        let ordinals: Vec<_> = hits
            .iter()
            .map(|h| h["ordinal"].as_u64().unwrap())
            .collect();
        let mut expected: Vec<_> = if stem {
            (0..25).collect()
        } else {
            vec![19, 20]
        };
        if stem {
            expected.swap(3, 19);
        }
        assert_eq!(ordinals, expected);
        assert!(hits[0]["snippet"].as_str().unwrap().contains("[cash]"));
        for limit in [1, 2, 3, 4, 19, 20] {
            options.limit = limit;
            for (i, chunk) in hits.chunks(limit as usize).enumerate() {
                options.offset = i as i64 * i64::from(limit);
                let page = search(&connection, query, &options).unwrap();
                assert_eq!(page["results"].as_array().unwrap(), chunk);
                assert_eq!(page["has_more"], (i + 1) * (limit as usize) < hits.len());
            }
        }
    }
}

#[test]
fn ranked_pages_keep_highlights_and_break_ties_across_documents() {
    let connection = search_fixture();
    let options = QueryOptions {
        limit: 2,
        offset: 2,
        ..Default::default()
    };
    let results = search(&connection, "lease", &options).unwrap();
    let hits = results["results"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    for (hit, document, page) in [(&hits[0], "a", 3), (&hits[1], "b", 1)] {
        assert_eq!(hit["document_sha256"], document.repeat(64));
        assert_eq!(hit["pdf_page"], page);
        assert!(hit["snippet"].as_str().unwrap().contains("[lease]"));
    }
    assert_eq!(results["next_offset"], 4);
}

#[test]
fn missing_documents_table_is_not_an_empty_catalogue() {
    let connection = Connection::open_in_memory().unwrap();
    let options = QueryOptions {
        version: Some("a".repeat(64)),
        ..Default::default()
    };
    let error = matching_documents(&connection, &options).unwrap_err();
    assert!(error.to_string().contains("no such table: documents"));
}

#[test]
fn standard_and_exact_version_filters_apply_before_pagination() {
    let connection = search_fixture();
    let mut options = QueryOptions {
        standard: Some("aasb16".into()),
        limit: 1,
        ..Default::default()
    };
    let first = search(&connection, "lease", &options).unwrap();
    assert_eq!(first["results"][0]["document_sha256"], "b".repeat(64));
    assert_eq!(
        first["results"][0]["version_metadata"][0]["standard"],
        "AASB 16"
    );
    assert_eq!(first["next_offset"], 1);
    options.version = Some("c".repeat(64));
    assert_eq!(
        catalogue(&connection, &options).unwrap()["total_documents"],
        1
    );
    assert_eq!(
        search(&connection, "lease", &options).unwrap()["results"][0]["document_sha256"],
        "c".repeat(64)
    );
    options.standard = Some("AASB 1".into());
    assert_eq!(
        search(&connection, "lease", &options).unwrap()["results"],
        json!([])
    );
    options.version = Some("d".repeat(64));
    assert!(search(&connection, "lease", &options).is_err());
}

#[test]
fn pagination_visits_every_filtered_result_once_and_signals_the_end() {
    let connection = search_fixture();
    let mut options = QueryOptions {
        standard: Some("AASB 16".into()),
        limit: 2,
        ..Default::default()
    };
    let mut identities = std::collections::BTreeSet::new();
    loop {
        let found = search(&connection, "lease", &options).unwrap();
        for result in found["results"].as_array().unwrap() {
            assert!(identities.insert((
                result["document_sha256"].as_str().unwrap().to_owned(),
                result["pdf_page"].as_u64().unwrap()
            )));
        }
        if let Some(next) = found["next_offset"].as_i64() {
            options.offset = next;
        } else {
            assert_eq!(found["has_more"], false);
            break;
        }
    }
    assert_eq!(identities.len(), 6);
    options.offset = 6;
    let end = search(&connection, "lease", &options).unwrap();
    assert_eq!(end["results"], json!([]));
    assert_eq!(end["next_offset"], Value::Null);
    let options = QueryOptions {
        limit: 2,
        ..Default::default()
    };
    assert_eq!(catalogue(&connection, &options).unwrap()["next_offset"], 2);
    store_paragraphs(&connection);
    assert_eq!(
        paragraph(
            Path::new("absent"),
            &connection,
            &"b".repeat(64),
            "35",
            None,
            None,
        )
        .unwrap()["status"],
        "ambiguous"
    );
}

#[test]
fn query_options_reject_invalid_or_ambiguous_arguments() {
    let parse = |args: &[&str]| {
        QueryOptions::parse(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    };
    for args in [
        vec!["--limit", "0"],
        vec!["--limit", "101"],
        vec!["--offset", "-1"],
        vec!["--offset", "9223372036854775807"],
        vec!["--limit"],
        vec!["--version", "bad"],
        vec!["--standard", " "],
        vec!["--unknown", "x"],
        vec!["--limit", "1", "--limit", "2"],
    ] {
        assert!(parse(&args).is_err(), "{args:?}");
    }
    let options = parse(&["--standard", "AASB 16", "--limit", "3", "--offset", "2"]).unwrap();
    assert_eq!(options.limit, 3);
    assert_eq!(options.offset, 2);
    let dated = parse(&["--standard", "AASB 16", "--as-at", "2027-06-01"]).unwrap();
    assert_eq!(dated.as_at.as_deref(), Some("2027-06-01"));
    assert!(parse(&["--as-at", "2026-02-29"]).is_err());
}
