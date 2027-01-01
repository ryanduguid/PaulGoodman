// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn lost_footnote_and_wrapped_numbers_do_not_anchor_whilst_new_series_recover() {
    let pages = [
        page(
            1,
            "3 Fabricated paragraph three applies here.\nThis is a fabricated footnote the reader numbers.\n",
        ),
        page(
            2,
            "4 Fabricated real paragraph four applies for the 2025\nAmendments to AASB fabricated text continue here.\n5 Fabricated fifth paragraph.\n105 Fabricated last main paragraph.\n",
        ),
        page(
            3,
            "# Appendix B\n\nFabricated appendix opening paragraph text applies here.\nB2 Fabricated second appendix paragraph.\n",
        ),
        page(
            4,
            "B31 Fabricated last B paragraph.\n\nFabricated appendix C opening text applies here.\nC2 Fabricated second C paragraph.\n",
        ),
    ];
    let readings: Vec<String> = vec![
            "3 Fabricated paragraph three applies here.\n4 This is a fabricated footnote the reader numbers.\n".into(),
            "4 Fabricated real paragraph four applies for the\n2025 Amendments to AASB fabricated text continue here.\n5 Fabricated fifth paragraph.\n105 Fabricated last main paragraph.\n".into(),
            "Appendix B\nB1 Fabricated appendix opening paragraph text applies here.\nB2 Fabricated second appendix paragraph.\n".into(),
            "B31 Fabricated last B paragraph.\nC1 Fabricated appendix C opening text applies here.\nC2 Fabricated second C paragraph.\n".into(),
        ];
    let labels: Vec<_> = index(&pages, Some(&readings))
        .into_iter()
        .map(|anchored| anchored.label)
        .collect();
    assert_eq!(
        labels,
        ["3", "4", "5", "105", "B1", "B2", "B31", "C1", "C2"]
    );
    assert_eq!(recovered(&pages, &readings, "4")["status"], "found");
    assert_eq!(recovered(&pages, &readings, "2025")["status"], "not_found");
    assert_eq!(
        recovered(&pages, &readings, "B1")["candidates"][0]["next_paragraph"],
        "B2"
    );
    assert_eq!(
        recovered(&pages, &readings, "C1")["candidates"][0]["next_paragraph"],
        "C2"
    );
}

#[test]
fn lost_footnote_is_suppressed_even_when_next_page_also_lost_its_label() {
    let pages = [
        page(
            1,
            "3 Fabricated paragraph three applies here.\nThis is a fabricated footnote the reader numbers.\n",
        ),
        page(
            2,
            "Fabricated real paragraph four continues on page two.\n5 Fabricated fifth paragraph.\n",
        ),
    ];
    let readings: Vec<String> = vec![
            "3 Fabricated paragraph three applies here.\n4 This is a fabricated footnote the reader numbers.\n".into(),
            "4 Fabricated real paragraph four continues on page two.\n5 Fabricated fifth paragraph.\n".into(),
        ];
    let labels: Vec<_> = index(&pages, Some(&readings))
        .into_iter()
        .map(|anchored| anchored.label)
        .collect();
    assert_eq!(labels, ["3", "4", "5"]);
    let four = recovered(&pages, &readings, "4");
    assert_eq!(four["candidate_count"], 1);
    assert_eq!(four["candidates"][0]["fragments"][0]["pdf_page"], 2);
}

#[test]
fn reused_labels_in_tables_bold_and_deleted_text_do_not_suppress_recovery() {
    let p22 =
        "21 Fabricated earlier paragraph.\n\nFabricated lost paragraph twenty-two at page foot.\n";
    let r22 =
        "21 Fabricated earlier paragraph.\n22 Fabricated lost paragraph twenty-two at page foot.\n";
    let pages = [
        page(1, p22),
        page(
            2,
            "AASB S2 STANDARD\n|22|Fabricated BC table row.|\n## Deleted IFRS 16 text\n22 Deleted IFRS 16 paragraph.\n",
        ),
    ];
    let readings = [
        r22.into(),
        "Deleted IFRS 16 text\n22 Deleted IFRS 16 paragraph.\n".into(),
    ];
    let found = recovered(&pages, &readings, "22");
    assert_eq!(found["candidates"][0]["fragments"][0]["pdf_page"], 1);
    assert_eq!(found["candidates"][0]["review_reasons"][1], LOST);

    let copyright_pages = [page(1, p22), page(2, "COPYRIGHT\n22 Notice clause.\n")];
    let copyright_readings = [r22.into(), "COPYRIGHT\n22 Notice clause.\n".into()];
    assert_eq!(
        recovered(&copyright_pages, &copyright_readings, "22")["candidates"][0]["fragments"][0]["pdf_page"],
        1
    );

    let footer_only = [page(1, p22), page(2, "AASB 16 STANDARD\n")];
    let footer_readings = [r22.into(), "AASB 16 STANDARD\n".into()];
    assert_eq!(
        recovered(&footer_only, &footer_readings, "22")["status"],
        "needs_review"
    );
}

#[test]
fn appendix_footnotes_and_wrapped_numbers_do_not_suppress_earlier_recovery() {
    let pages = [
        page(
            1,
            "1 Fabricated first paragraph.\n\nFabricated lost paragraph two at the foot of page one.\n",
        ),
        page(
            2,
            "3 Fabricated third.\n4 Fabricated fourth.\n5 Fabricated fifth.** 2 Reproduced bold label. This applies from\n22 January 2027.\n2 This is footnote two.\n",
        ),
        page(3, "# Appendix D\n2 Appendix reuse.\n"),
        page(4, "## Deleted IFRS 16 text\n2 Deleted reuse.\n"),
    ];
    let readings = [
            "1 Fabricated first paragraph.\n2 Fabricated lost paragraph two at the foot of page one.\n".into(),
            "3 Fabricated third.\n4 Fabricated fourth.\n5 Fabricated fifth applies from 22 January 2027.\n2 This is footnote two.\n".into(),
            "Appendix D\n2 Appendix reuse.\n".into(),
            "Deleted IFRS 16 text\n2 Deleted reuse.\n".into(),
        ];
    let two = recovered(&pages, &readings, "2");
    assert_eq!(two["candidates"][0]["fragments"][0]["pdf_page"], 1);
    assert_eq!(two["candidates"][0]["review_reasons"][0], LOST);
    assert_eq!(two["candidates"][0]["next_paragraph"], "3");

    let app_pages = [
        page(1, "21 Earlier.\n\nLost twenty-two at page foot.\n"),
        page(2, "# Appendix D\n22 Appendix reuse.\n"),
    ];
    let app_readings = [
        "21 Earlier.\n22 Lost twenty-two at page foot.\n".into(),
        "Appendix D\n22 Appendix reuse.\n".into(),
    ];
    assert_eq!(
        recovered(&app_pages, &app_readings, "22")["candidates"][0]["fragments"][0]["pdf_page"],
        1
    );
}

#[test]
fn plus_two_jump_still_suppresses_lost_footnote_after_intervening_labels() {
    let pages = [
        page(
            1,
            "2 Fabricated paragraph two applies here.\nThis is a fabricated footnote the reader numbers.\n",
        ),
        page(
            2,
            "AASB 16 STANDARD\n1 January 2027.\nAppendix B sets out the requirements.\nAus2.1 Fabricated Aus paragraph.\n3 Fabricated paragraph three.\n4 Fabricated real paragraph four.\n5 Fabricated fifth.\n",
        ),
    ];
    let readings = [
            "2 Fabricated paragraph two applies here.\n4 This is a fabricated footnote the reader numbers.\n".into(),
            "AASB 16 STANDARD\n1 January 2027.\nAppendix B sets out the requirements.\nAus2.1 Fabricated Aus paragraph.\n3 Fabricated paragraph three.\n4 Fabricated real paragraph four.\n5 Fabricated fifth.\n".into(),
        ];
    let labels: Vec<_> = index(&pages, Some(&readings))
        .into_iter()
        .map(|anchored| anchored.label)
        .collect();
    assert_eq!(labels, ["2", "Aus2.1", "3", "4", "5"]);
    assert_eq!(recovered(&pages, &readings, "1")["status"], "not_found");
    assert_eq!(recovered(&pages, &readings, "4")["status"], "found");
}
