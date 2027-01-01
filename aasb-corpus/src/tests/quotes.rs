// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn quotation_is_case_sensitive_and_rejects_blank() {
    assert_eq!(grade("deduct from", "You can deduct from income"), "exact");
    assert_eq!(grade("Deduct from", "You can deduct from income"), "none");
    assert!(grade_quote("  ", "text").is_err());
}
#[test]
fn quoted_words_cannot_match_inside_a_different_word() {
    for (quote, text) in [
        ("recognise", "derecognise"),
        ("recognise", "recognised"),
        ("recognise", "érecognise"),
        ("recognise", "recognise_1"),
        ("9", "19"),
        ("cafe", "cafe\u{301}"),
        ("\u{301}", "e\u{301}"),
        ("office", "backof\u{fb01}ce"),
        ("oﬃce", "offices"),
        ("recognise this", "derecognise  this"),
    ] {
        assert_eq!(grade(quote, text), "none", "{quote} in {text}");
    }
    assert_eq!(
        grade("recognise", "derecognise, then (recognise)."),
        "exact"
    );
    assert_eq!(grade("net net", "xnet net net"), "exact");
    assert_eq!(grade("oﬃce", "The (office)."), "normalised");
    assert_eq!(grade("é é", "ré é é"), "exact");
    assert_eq!(grade("(a", "(ab (a)"), "exact");
    assert_eq!(grade("(a)", "12(a)ii"), "exact");
    assert_eq!(grade("office", "backoffice (of\u{fb01}ce)"), "normalised");
}

#[test]
fn compatibility_matching_preserves_the_tax_corpus_contract() {
    assert_eq!(grade("40-1", "40\u{2011}1"), "normalised");
    assert_eq!(grade("office", "of\u{fb01}ce"), "normalised");
    assert_eq!(
        grade("can deduct from", "You can\n deduct  from"),
        "normalised"
    );
}
#[test]
fn partial_grades_report_the_longest_run_of_quotation_words() {
    let text = "A fabricated lessee measures the lease liability at cost.";
    let partial = grade_quote(
        "Always: a lessee measures the lease liability at fair value.",
        text,
    )
    .unwrap();
    assert_eq!(partial["grade"], "partial");
    assert_eq!(partial["matched_words"], 6);
    assert_eq!(grade_rank(&partial), (1, 6));
    assert_eq!(partial["quote_words"], 10);
    assert_eq!(partial["first_matched_word"], 3);
    assert_eq!(grade("the lease liability differs", text), "none");
}
#[test]
fn a_quotation_over_the_limit_is_refused_before_grading() {
    let (root, connection, sha) = quote_fixture();
    // Characters, not bytes: 16,384 two-byte characters are still graded.
    let at_limit = "é".repeat(MAX_QUOTE_CHARS);
    let graded = verify_quote(&root, &connection, &sha, Some(2), &at_limit, None).unwrap();
    assert_eq!(graded["grade"], "none");
    let over = "word ".repeat(MAX_QUOTE_CHARS / 5 + 1);
    for page in [Some(2), None] {
        let error = verify_quote(&root, &connection, &sha, page, &over, None).unwrap_err();
        assert!(
            error.to_string().contains("over 16,384 characters"),
            "{error}"
        );
    }
}

#[test]
fn a_quotation_over_2048_words_is_refused_before_grading() {
    let (root, connection, sha) = quote_fixture();
    let at_limit = "word ".repeat(MAX_QUOTE_WORDS);
    let graded = verify_quote(&root, &connection, &sha, Some(2), &at_limit, None).unwrap();
    assert_eq!(graded["grade"], "none");
    let over = "word ".repeat(MAX_QUOTE_WORDS + 1);
    for page in [Some(2), None] {
        let error = verify_quote(&root, &connection, &sha, page, &over, None).unwrap_err();
        assert!(error.to_string().contains("over 2,048 words"), "{error}");
    }
}

#[test]
fn a_page_over_4096_words_is_refused() {
    let at_limit = distinct_words('p', MAX_PAGE_WORDS);
    assert_eq!(grade("p00000 p00001", &at_limit), "exact");
    let over = distinct_words('p', MAX_PAGE_WORDS + 1);
    let error = grade_quote("p00000 p00001", &over).unwrap_err();
    assert!(error.to_string().contains("over 4,096 words"), "{error}");
}

#[test]
fn the_largest_accepted_grading_finishes_within_5_seconds() {
    // Worst case: no exact or normalised match, so every page word meets every
    // quotation word in the partial search; equal-length words force full comparisons.
    let page = distinct_words('p', MAX_PAGE_WORDS);
    let quote = distinct_words('q', MAX_QUOTE_WORDS);
    let started = std::time::Instant::now();
    assert_eq!(grade(&quote, &page), "none");
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn only_exact_matches_on_a_named_native_page_are_verified() {
    let (root, connection, sha) = quote_fixture();
    let verify_quote = |page, quote| verify_quote(&root, &connection, &sha, page, quote, None);
    let quote = "fabricated lease liability";
    let exact = verify_quote(Some(2), quote).unwrap();
    assert_eq!(exact["grade"], "exact");
    assert_eq!(exact["verified"], true);
    assert_eq!(exact["unverified_reasons"], json!([]));
    assert_eq!(exact["matches"], true);
    assert_eq!(exact["pdf_page"], 2);
    assert_eq!(
        exact["page_text_sha256"],
        hash(b"A fabricated lease liability is measured.")
    );
    assert_eq!(exact["document_sha256"], sha);
    for (page, grade) in [(1, "normalised"), (3, "exact")] {
        let found = verify_quote(Some(page), quote).unwrap();
        assert_eq!(found["grade"], grade);
        assert_eq!(found["verified"], false);
        assert_eq!(found["matches"], false);
        assert_eq!(found["unverified_reasons"].as_array().unwrap().len(), 1);
    }
    let searched = verify_quote(None, quote).unwrap();
    assert_eq!(searched["grade"], "exact");
    assert_eq!(searched["verified"], false);
    assert_eq!(searched["located_page_count"], 2);
    assert_eq!(searched["pages"][0]["pdf_page"], 2);
    let missing = verify_quote(None, "an unrelated quotation").unwrap();
    assert_eq!(missing["grade"], "none");
    assert_eq!(missing["pages"], json!([]));
    assert!(verify_quote(Some(4), quote).is_err());
    connection
        .execute("UPDATE pages SET text='changed' WHERE page=2", [])
        .unwrap();
    assert!(verify_quote(Some(2), quote).is_err());
}
#[test]
fn a_missing_or_replaced_source_pdf_is_never_verified() {
    let (root, connection, sha) = quote_fixture();
    let checked =
        || verify_quote(&root, &connection, &sha, Some(2), "lease liability", None).unwrap();
    assert_eq!(checked()["verified"], true);
    let source = root.join("source/sample.pdf");
    fs::write(&source, b"Replaced fabricated bytes").unwrap();
    let replaced = checked();
    assert_eq!(replaced["verified"], false);
    assert_eq!(replaced["matches"], false);
    assert!(
        replaced["unverified_reasons"][0]
            .as_str()
            .unwrap()
            .contains("no longer matches")
    );
    fs::remove_file(&source).unwrap();
    let removed = checked();
    assert_eq!(removed["verified"], false);
    assert!(
        removed["unverified_reasons"][0]
            .as_str()
            .unwrap()
            .contains("missing")
    );
}
#[test]
fn every_missing_or_replaced_source_file_is_reported() {
    let (root, connection, sha) = quote_fixture();
    connection
            .execute(
                "UPDATE documents SET aliases='[{\"filename\":\"sample.pdf\"},{\"filename\":\"copy.pdf\"}]'",
                [],
            )
            .unwrap();
    fs::write(root.join("source/sample.pdf"), b"Replaced fabricated bytes").unwrap();
    let checked = verify_quote(&root, &connection, &sha, Some(2), "lease liability", None).unwrap();
    assert_eq!(checked["verified"], false);
    assert_eq!(
        checked["unverified_reasons"],
        json!([
            "Source PDF file sample.pdf no longer matches the document hash.",
            "Source PDF file copy.pdf is missing or unreadable."
        ])
    );
}
