// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn continued_sentences_survive_heading_markup_across_pages() {
    for (first, rest) in [
        (
            "53A A statement in its",
            "## <u>original form must include</u>\n## <u>the amounts shown.</u>",
        ),
        (
            "53A An arrangement",
            "### acting as an example continues here.",
        ),
        (
            "53A Apply the conditions.",
            "## Paragraph B42 provides further guidance.",
        ),
        (
            "53A The following terms apply:",
            "**(d) the final condition.**\n## An entity shall disclose all other items.",
        ),
    ] {
        let pages = [
            page(1, first),
            page(2, &format!("{rest}\n# Another section\n53B Next.")),
        ];
        let spans = index(&pages, None);
        assert_eq!(spans[0].text, format!("{first}\n{rest}"));
        assert_eq!(spans[0].candidate["needs_review"], true);
        assert_eq!(spans[1].label, "53B");
    }
}

#[test]
fn headings_and_correspondence_footnotes_are_separate_from_paragraph_text() {
    let pages = [page(
        1,
        "157 A fabricated requirement.\n21 Corresponding AASB Standard: AASB 15.\n# Following section\n\n158 The next requirement.",
    )];
    let found = lookup(&pages, "157").unwrap();
    assert_eq!(found["status"], "found");
    assert_eq!(
        found["candidates"][0]["fragments"][0]["text"],
        "157 A fabricated requirement."
    );
    assert_eq!(found["candidates"][0]["reference_footnotes"][0]["line"], 2);
    assert_eq!(lookup(&pages, "21").unwrap()["status"], "not_found");
}

#[test]
fn copyright_notice_clauses_are_not_paragraphs() {
    let pages = [
        page(
            2,
            "COPYRIGHT\n1 Fabricated notice clause.\n2 Fabricated notice clause.\n3 Fabricated notice clause.",
        ),
        page(3, "4 Fabricated notice clause.\n**AASB 99 COPYRIGHT**"),
        page(5, "3 Fabricated scope paragraph.\n4 Next paragraph."),
    ];
    let found = lookup(&pages, "3").unwrap();
    assert_eq!(found["status"], "found");
    assert_eq!(found["candidates"][0]["fragments"][0]["pdf_page"], 5);
    assert_eq!(lookup(&pages, "4").unwrap()["candidate_count"], 1);
    assert_eq!(lookup(&pages, "1").unwrap()["status"], "not_found");
}

#[test]
fn a_label_after_a_deleted_marker_anchors_on_the_same_line() {
    let line = "C1 [Deleted by the AASB] AusC1.1 A fabricated effective date of 1 January";
    let pages = [page(
        1,
        &format!("{line}\n\n2025. Fabricated earlier application.\nC1A Next paragraph."),
    )];
    let found = lookup(&pages, "AusC1.1").unwrap();
    assert_eq!(found["status"], "found");
    let fragment = &found["candidates"][0]["fragments"][0];
    assert_eq!(
        (fragment["start_line"].clone(), fragment["end_line"].clone()),
        (json!(1), json!(3))
    );
    assert_eq!(fragment["start_column"], 26);
    assert!(fragment.get("end_column").is_none());
    assert_eq!(
        fragment["text"],
        format!("{}\n\n2025. Fabricated earlier application.", &line[25..])
    );
    let deleted = lookup(&pages, "C1").unwrap();
    assert_eq!(deleted["status"], "found");
    let fragment = &deleted["candidates"][0]["fragments"][0];
    assert_eq!(fragment["text"], "C1 [Deleted by the AASB]");
    assert_eq!(fragment["end_column"], 24);
    assert!(fragment.get("start_column").is_none());
    // Text after a marker that is not a label stays with the deleted paragraph.
    let plain = [page(
        1,
        "5 [Deleted by the AASB] Fabricated heading\n6 Next.",
    )];
    assert_eq!(lookup(&plain, "5").unwrap()["status"], "found");
    assert!(
        lookup(&plain, "5").unwrap()["candidates"][0]["fragments"][0]
            .get("end_column")
            .is_none()
    );
}

#[test]
fn a_following_label_after_a_sentence_end_anchors_mid_line() {
    let first = "C1B Fabricated text. It ends here. C2 For the fabricated purposes.";
    let pages = [page(
        1,
        &format!(
            "{first}\n\nC3 Fabricated relief. C4 In the first fabricated period.\n(a) A condition.\nC5 Next."
        ),
    )];
    let c1b = lookup(&pages, "C1B").unwrap();
    assert_eq!(c1b["status"], "found");
    let fragment = &c1b["candidates"][0]["fragments"][0];
    assert_eq!(fragment["text"], "C1B Fabricated text. It ends here.");
    assert_eq!(fragment["end_column"], 34);
    let c2 = lookup(&pages, "C2").unwrap();
    assert_eq!(c2["status"], "found");
    let fragment = &c2["candidates"][0]["fragments"][0];
    assert_eq!(fragment["text"], &first[35..]);
    assert_eq!(fragment["start_column"], 36);
    assert_eq!(lookup(&pages, "C3").unwrap()["status"], "found");
    let c4 = lookup(&pages, "C4").unwrap();
    assert_eq!(c4["status"], "found");
    assert_eq!(
        c4["candidates"][0]["fragments"][0]["text"],
        "C4 In the first fabricated period.\n(a) A condition."
    );
}

#[test]
fn a_sentence_end_inside_bold_or_after_a_footnote_marker_anchors_mid_line() {
    let first = "**1 Fabricated aim for a test entity.¹** 2 This rule asks for fabricated words.";
    let third = "**3 Fabricated scope words.** 4 To meet it, an entity shall add words.";
    // A page-foot footnote numbered like a paragraph does not stop it anchoring mid-line.
    let pages = [
        page(
            1,
            &format!(
                "## Objective\n\n{first}\n\n## Scope\n\n{third}\n5 Next.\n1 Fabricated footnote words."
            ),
        ),
        page(
            2,
            "B1 Fabricated guidance words.\n\n2 Fabricated footnote words.\n\n**AASB S2-compiled APPENDIX B**",
        ),
    ];
    for (label, text) in [
        ("1", "**1 Fabricated aim for a test entity.¹**"),
        ("2", "2 This rule asks for fabricated words."),
        ("3", "**3 Fabricated scope words.**"),
        ("4", "4 To meet it, an entity shall add words."),
    ] {
        let found = lookup(&pages, label).unwrap();
        assert_eq!(found["status"], "found", "{label}");
        assert_eq!(found["candidates"][0]["fragments"][0]["text"], text);
    }
}

#[test]
fn mid_line_references_and_numbers_do_not_anchor() {
    for text in [
        // The same after a sentence end inside bold or after a footnote marker.
        "C3 Fabricated text.** C4 and C5 also apply.\nC4 Next.",
        "C3 Fabricated text.¹** C9 Applies instead.\nC4 Next.",
        // A reference that ends a sentence, then an unrelated number.
        "C3 See paragraph C4. 2025 was a year.\nC4 Next.",
        // The next label begins a sentence but is a reference: lower case follows it.
        "C3 Fabricated text. C4 and C5 also apply.\nC4 Next.",
        // A label out of sequence is a reference, not the next paragraph.
        "C3 Fabricated text. C9 Applies instead.\nC4 Next.",
        "C3 Fabricated text.\n| Cell ends. C4 In a table. |\nC4 Next.",
        // A label repeated elsewhere in the PDF, as reproduced text repeats it, stays
        // inside its line so that it cannot make a lookup ambiguous.
        "C3 Fabricated text. C4 In the main text.\nC5 Next.\n## Reproduced\nC4 Copy.\nC5 Next.",
        // A copy after bold leaves the main text's label its anchor.
        "C3 Fabricated text. C4 In the main text.\nC5 Next.\n## Reproduced\nC3 Copy.** C4 Copy.\nC5 Next.",
    ] {
        let pages = [page(1, text)];
        assert_eq!(
            lookup(&pages, "C4").unwrap()["candidate_count"],
            1,
            "{text}"
        );
        assert_eq!(
            lookup(&pages, "C9").unwrap()["status"],
            "not_found",
            "{text}"
        );
    }
    // A following label with lower case after it is still flagged for review.
    let flagged = lookup(
        &[page(
            1,
            "C3 Fabricated text. C4 and C5 also apply.\nC4 Next.",
        )],
        "C3",
    )
    .unwrap();
    let reasons = flagged["candidates"][0]["review_reasons"].to_string();
    assert!(reasons.contains("inside a line"), "{reasons}");
    // So is one after bold that reproduced text repeats.
    let copy = lookup(
            &[page(
                1,
                "C3 Fabricated text. C4 In the main text.\nC5 Next.\n## Reproduced\nC3 Copy.** C4 Copy.\nC5 Next.",
            )],
            "C3",
        )
        .unwrap();
    let reasons = copy["candidates"][1]["review_reasons"].to_string();
    assert!(reasons.contains("inside a line"), "{reasons}");
}

#[test]
fn out_of_sequence_footnotes_at_a_page_foot_are_not_paragraphs() {
    let pages = [
        page(5, "3 Fabricated scope paragraph.\n4 Next paragraph."),
        page(
            9,
            "BC28 Fabricated basis.\nBC29 Fabricated feedback.\n\n3 *Fabricated Act 2001*, section 1. Fabricated\nconvention continues.\n\n**AASB 99-compiled BASIS FOR CONCLUSIONS**",
        ),
        page(10, "BC30 Next basis."),
    ];
    let found = lookup(&pages, "3").unwrap();
    assert_eq!(found["status"], "found");
    assert_eq!(found["candidates"][0]["fragments"][0]["pdf_page"], 5);
    let bc29 = lookup(&pages, "BC29").unwrap();
    assert_eq!(bc29["status"], "found");
    assert_eq!(bc29["candidates"][0]["next_paragraph"], "BC30");
    let text = bc29["candidates"][0]["fragments"].to_string();
    assert!(
        !text.contains("Fabricated Act") && !text.contains("convention"),
        "{text}"
    );
}

#[test]
fn paragraphs_at_a_page_foot_that_are_not_footnotes_still_anchor() {
    for (text, label) in [
        // A gap in the sequence: a later number is not a footnote.
        (
            "12 Fabricated text.\n13 Fabricated text.\n\n15 Fabricated later paragraph.",
            "15",
        ),
        // A series that restarts after a heading.
        (
            "BC29 Fabricated basis.\n\n## Fabricated heading\n\n1 Fabricated objective.",
            "1",
        ),
        // A footnote is not followed by a lettered paragraph on its page.
        (
            "BC29 Fabricated basis.\n3 Fabricated text.\nB1 Fabricated guidance.",
            "3",
        ),
    ] {
        let found = lookup(&[page(1, text)], label).unwrap();
        assert_eq!(found["candidate_count"], 1, "{text}");
    }
    // A page of numbered paragraphs with no anchor above them holds no footnote.
    let pages = [
        page(1, "C9 Fabricated transition."),
        page(
            2,
            "# Fabricated deleted text\n*Fabricated note.*\n47 Fabricated text.\n48 Fabricated text.",
        ),
    ];
    assert_eq!(lookup(&pages, "47").unwrap()["status"], "found");
    // An amending standard numbers its instructions between reproduced paragraphs; an
    // instruction followed by an underlined inserted paragraph is not a footnote.
    let pages = [
        page(
            5,
            "5 Paragraph 93 is amended.\n28 Fabricated reproduced text.",
        ),
        page(
            6,
            "93 Fabricated reproduced text.\n\n6 Paragraph AusC6.1 is added.\n\n<u>AusC6.1 Fabricated inserted text.</u>\n\n## AASB 9999-9 STANDARD",
        ),
        page(7, "7 Paragraph 99 is deleted."),
    ];
    assert_eq!(lookup(&pages, "6").unwrap()["status"], "found");
}

#[test]
fn footnote_continuations_and_embedded_paragraph_labels_are_distinguished() {
    let wrapped = ["Body text.", "91 Fabricated footnote.", "Continuation."];
    assert!(at_page_foot(true, &wrapped, 1, 0, "91"));
    let followed_by_label = [wrapped[0], wrapped[1], "92 Next paragraph."];
    assert!(!at_page_foot(true, &followed_by_label, 1, 0, "91"));
    assert_eq!(
        later_line_labels(None, "Body text. C4 Next paragraph.", 0, &[]),
        ["C4"]
    );
    assert!(later_line_labels(None, "Body text.** C4 Next paragraph.", 0, &[]).is_empty());
}

#[test]
fn review_flag_accepts_legacy_candidates_without_a_reason_list() {
    let mut result = json!({"status":"found","candidates":[{"needs_review":false}]});
    flag_for_review(&mut result, "Fragment has no words.");
    assert_eq!(result["status"], "needs_review");
    assert_eq!(result["candidates"][0]["needs_review"], true);
}

#[test]
fn a_label_alone_in_a_table_rows_first_cell_anchors_in_sequence() {
    // The shape extraction gives a paragraph laid out beside a table's last row.
    let text = "**3 This Standard applies to:**\n\n**(a) fabricated risks, which are:**\n\n|||(i)|fabricated physical risks; and|\n|---|---|---|---|\n||(b)|(ii) fabricated opportunities.|fabricated transition risks; and|\n|4|Fabricated risks that cannot affect prospects are outside its scope.|||\n\n## Fabricated heading\n\n**5 The fabricated objective.**";
    let pages = [page(7, text)];
    let four = lookup(&pages, "4").unwrap();
    assert_eq!(four["status"], "found");
    assert_eq!(
        four["candidates"][0]["fragments"][0]["text"],
        "|4|Fabricated risks that cannot affect prospects are outside its scope.|||"
    );
    // Paragraph 3 now ends at 4, but its own garbled table rows still need review.
    let three = &lookup(&pages, "3").unwrap()["candidates"][0];
    assert_eq!(three["next_paragraph"], "4");
    let reasons = three["review_reasons"].to_string();
    assert!(!reasons.contains("No adjacent"), "{reasons}");
    assert!(reasons.contains("table"), "{reasons}");
    // A Basis for Conclusions table listing a paragraph does not stop the paragraph
    // anchoring inside a line.
    let pages = [
        page(
            9,
            "Aus1.15 Fabricated text. Aus1.15.1 In respect of fabricated entities.\nAus1.16 Next.",
        ),
        page(
            57,
            "BC5 Fabricated basis.\n|Aus1.15.1|To clarify fabricated text.|",
        ),
    ];
    assert_eq!(lookup(&pages, "Aus1.15.1").unwrap()["status"], "found");
    // A row whose other cells hold text anchors but stays a review item.
    let row = "3 Fabricated text.\n|4|Fabricated cell.|Other cell.|\n5 Next.";
    assert_eq!(
        lookup(&[page(1, row)], "4").unwrap()["status"],
        "needs_review"
    );
}

#[test]
fn ordinary_numbered_table_rows_do_not_anchor() {
    for text in [
        // Out of sequence with the current paragraph.
        "12 Fabricated text.\n|1|Revenue|100|\n|2|Expenses|50|\n13 Next.",
        // Lower case after the number: a quantity, not a paragraph.
        "3 Fabricated text.\n|4|units sold|\n5 Next.",
        // The label also starts a line elsewhere, so the row would make it ambiguous.
        "3 Fabricated text.\n|4|Fabricated cell.|\n4 Fabricated paragraph.\n5 Next.",
        // The same when it starts a sentence after closing bold.
        "3 Fabricated text.\n|4|Fabricated cell.|\n## Reproduced\n**3 Fabricated rule.** 4 Fabricated paragraph.\n5 Next.",
        // The first cell holds more than a label.
        "3 Fabricated text.\n|4 and 5|Fabricated cell.|\n6 Next.",
    ] {
        let pages = [page(1, text)];
        for label in ["1", "2", "4"] {
            let found = lookup(&pages, label).unwrap();
            let expected = u64::from(label == "4" && text.contains("\n4 Fabricated"));
            assert_eq!(found["candidate_count"], expected, "{label} in {text}");
        }
    }
}

#[test]
fn series_continue_until_the_label_prefix_changes_or_restarts() {
    for (a, b) in [
        ("25", "Aus25.1"),
        ("Aus25.1", "27"),
        ("B1", "B9"),
        ("C1", "AusC1.1"),
    ] {
        assert!(same_series(a, b), "{a} -> {b}");
    }
    for (a, b) in [("105", "B1"), ("C6", "C1"), ("5", "1"), ("BC9", "B10")] {
        assert!(!same_series(a, b), "{a} -> {b}");
    }
}

#[test]
fn oversized_and_repeated_candidates_keep_references_without_unbounded_text() {
    let text = format!(
        "35 A fabricated requirement.\n21 Corresponding AASB Standard: {}.\n36 Next.",
        "a".repeat(66_000)
    );
    let found = lookup(&[page(1, &text)], "35").unwrap();
    assert_eq!(found["status"], "needs_review");
    assert_eq!(found["candidates"][0]["fragments"][0]["text"], Value::Null);
    assert_eq!(
        found["candidates"][0]["reference_footnotes"][0]["text"],
        Value::Null
    );
    let pages: Vec<_> = (1..=21)
        .map(|n| page(n, "35 A fabricated requirement.\n36 Next."))
        .collect();
    let found = lookup(&pages, "35").unwrap();
    assert_eq!(found["candidate_count"], 21);
    assert_eq!(found["candidates"].as_array().unwrap().len(), 20);
    assert_eq!(found["candidates_truncated"], true);
    assert_eq!(found["status"], "ambiguous");
}

#[test]
fn recovery_reads_only_the_requested_normalised_words() {
    let lines = ["skip", "4 oﬃce‐fit e\u{301}", "１０ next term", "another"];
    assert_eq!(first_words(&lines, 1, 2, 4), ["office", "fit", "é", "10"]);
    assert!(first_words(&lines, 0, 0, 0).is_empty());
    assert_eq!(
        first_words(&["<u>Indi</u>vidual <u>clauses</u> continue."], 0, 0, 3),
        ["Individual", "clauses", "continue"]
    );
}
