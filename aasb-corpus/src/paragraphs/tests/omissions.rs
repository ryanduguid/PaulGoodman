// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn ambiguous_openings_and_bold_body_text_stay_intact() {
    let repeated = "These fabricated words start both passages in exactly the same way today.";
    let page = page(1, &format!("B2\n{repeated}\n\n{repeated}"));
    let reading = [format!("B2 {repeated}")];
    assert!(
        recovered_labels(&page, Some(&reading)).is_empty(),
        "the longer match still ties"
    );
    for body in [
        "An earlier sentence. **The following sentence stays.**",
        "A requirement with **Defined terms**",
        "A sentence. **Defined** terms **elsewhere**",
        "A sentence. **(b) A labelled condition**",
        "A sentence. **Part of a list; and**",
    ] {
        assert_eq!(split_inline_heading(body), None);
    }
    assert_eq!(
        split_inline_heading("**A complete sentence.** **Another heading (paragraph 3)**"),
        Some((
            "**A complete sentence.**",
            " **Another heading (paragraph 3)**"
        ))
    );
}

#[test]
fn an_imprint_does_not_attach_a_note_or_displaced_numbers_to_a_finished_paragraph() {
    let pages = [
        page(1, "B1 Finished.\nB2\n## APPENDIX B\nAuthorised Version 1"),
        page(
            2,
            "B3\nContinuation belongs elsewhere.\nB4 Open\n## STANDARD\nAuthorised Version 1\nNote.",
        ),
        page(3, "More unrelated text.\nB5 Next."),
    ];
    let entries = index(&pages, None);
    assert_eq!(entries[0].text, "B1 Finished.\nB2");
    assert_eq!(entries[1].text, "B4 Open");
    assert_eq!(entries[1].candidate["needs_review"], true);
}

#[test]
fn a_deleted_range_does_not_create_single_paragraphs_or_hide_its_successor() {
    let pages = [page(
        1,
        "58 A complete sentence. 58A– 60A [Deleted by the AASB] 60B Replacement. 60C [Deleted] 60D–60F [Deleted] 60G Later.\n60H Last.",
    )];
    let entries = index(&pages, None);
    let texts: Vec<_> = entries.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "58 A complete sentence.",
            "60B Replacement.",
            "60C [Deleted]",
            "60G Later.",
            "60H Last."
        ]
    );
    assert_eq!(entries[0].candidate["needs_review"], true);
    assert_eq!(entries[2].candidate["needs_review"], true);
    for line in [
        "9–7 [Deleted]",
        "B4–C5 [Deleted]",
        "2–4 [Revised]",
        "2–4 [Deleted] 7 Other.",
        "5–x [Deleted]",
    ] {
        assert_eq!(deleted_range(line), None, "{line}");
    }
    let page = page(1, "1 Plain. 2–4 [Deleted]\n5 Next.");
    assert_eq!(index(&[page], None)[0].text, "1 Plain.");
}

#[test]
fn a_compilation_number_on_the_cover_does_not_hide_a_body_label() {
    let pages = [
        page(
            1,
            "## Compiled AASB Standard 99\nCompilation no. 3 Compilation date: April.",
        ),
        page(
            2,
            "2 Fabricated body. 3 Fabricated follow-up. 4 [Deleted] 5 Final.",
        ),
    ];
    let entries = index(&pages, None);
    assert_eq!(entries[0].text, "2 Fabricated body.");
    assert_eq!(entries[1].text, "3 Fabricated follow-up.");
    assert_eq!(entries[2].text, "4 [Deleted]");
    assert_eq!(entries[3].text, "5 Final.");
}

#[test]
fn a_running_caption_and_misformatted_sentence_do_not_end_body_text() {
    for caption in ["## APPENDIX C", "**BASIS FOR CONCLUSIONS**", "## STANDARD"] {
        let pages = [
            page(
                1,
                &format!("B6 A requirement that\n\n{caption}\nAuthorised Version 1"),
            ),
            page(
                2,
                "## continues here and\n## ends on this page.\n## Next section\nB7 A different requirement.",
            ),
        ];
        let entries = index(&pages, None);
        assert_eq!(
            entries[0].text,
            "B6 A requirement that\n## continues here and\n## ends on this page."
        );
    }
    let pages = [page(
        1,
        "2 Genuine text.\n## APPENDIX A\nAdditional material.\n3 Next.",
    )];
    assert_eq!(index(&pages, None)[0].text, "2 Genuine text.");
}

#[test]
fn a_reversed_running_footer_does_not_cut_a_continuation_before_a_repeated_opening() {
    let pages = [
        page(
            1,
            "B31\nA fabricated sentence continues onto the next page\n**APPENDIX B** **AASB 99-compiled**",
        ),
        page(
            2,
            "B32\nB33\n(with further details).\n## Scope\nIn accordance with paragraph 9(a)(i), an entity provides more detail. In accordance with paragraph 9(a)(i), the entity discloses another item.\nA later fabricated paragraph is here.",
        ),
    ];
    let readings = [
            "B31 A fabricated sentence continues onto the next page".to_owned(),
            "(with further details).\nScope\nB32 In accordance with paragraph 9(a)(i), an entity provides more detail. In accordance with paragraph 9(a)(i), the entity discloses another item.\nB33 A later fabricated paragraph is here.".to_owned(),
        ];
    let entries = index(&pages, Some(&readings));
    let first = &entries[0];
    assert_eq!(first.label, "B31");
    assert_eq!(
        first.text,
        "A fabricated sentence continues onto the next page\n(with further details)."
    );
    assert_eq!(first.candidate["fragments"][1]["pdf_page"], 2);
    assert_eq!(first.candidate["review_reasons"][0], LOST);
    assert_eq!(first.candidate["next_paragraph"], "B32");
    assert_eq!(entries[1].candidate["review_reasons"][0], LOST);
    assert_eq!(entries[2].label, "B33");
}

#[test]
fn wrapped_citations_keep_their_numbers_in_the_body() {
    assert!(!wrapped_reference("See paragraph", "17"));
    for (first, second) in [
        ("For guidance see paragraph", "7.2.6 of this Standard."),
        ("See paragraphs 7.2.3–", "## 7.2.6 of this Standard."),
        ("**Paragraphs 7.2.3 and**", "**7.2.6 apply here.**"),
        ("Refer to paragraph NZ", "7.2.6 in the other guidance."),
    ] {
        let raw = format!("7.2.5 {first}\n\n{second}\n7.2.6 Separate body.");
        let spans = index(&[page(1, &raw)], None);
        assert_eq!(spans.len(), 2, "{raw}");
        assert!(spans[0].text.ends_with(second), "{}", spans[0].text);
        assert_eq!(spans[1].text, "7.2.6 Separate body.");
    }
    for previous in [
        "",
        "An amount of 10–",
        "The paragraph.",
        "The preceding year",
    ] {
        assert!(!wrapped_reference(previous, "7.2.6 of this Standard."));
    }
    assert!(!wrapped_reference(
        "See paragraph",
        "7.2.6 The new requirement."
    ));
}

#[test]
fn a_wrapped_reference_cannot_hide_a_real_number_on_the_same_page() {
    let pages = [page(
        1,
        "19.16 Earlier paragraph.\n## Disclosure\nThe entity provides a full account here.\n19.18 Information under paragraphs 19.12 or\n19.17 can be useful.",
    )];
    let readings = ["19.16 Earlier paragraph.\n19.17 The entity provides a full account here.\n19.18 Information under paragraphs 19.12 or\n19.17 can be useful.".into()];
    let items = index(&pages, Some(&readings));
    assert_eq!(items[1].label, "19.17");
    assert_eq!(items[1].text, "The entity provides a full account here.");
    assert_eq!(items.len(), 3);
    assert!(not_text(&["<u>6</u>"], 0, &[(1, 0, "6.1")]));
    assert!(!not_text(&["<u>6</u>"], 0, &[(1, 0, "6.2")]));
}

#[test]
fn omission_points_require_independent_evidence_and_retain_the_printed_column() {
    for prefix in ["... ", "… "] {
        let raw = format!(
            "{prefix}<u>C1A A fabricated amendment applies to all registered entities.</u>"
        );
        let pages = [page(1, &raw)];
        assert!(index(&pages, None).is_empty());
        let reading = ["C1A A fabricated amendment applies to all registered entities.".into()];
        let found = index(&pages, Some(&reading));
        assert_eq!(found[0].label, "C1A");
        assert_eq!(found[0].candidate["needs_review"], true);
        assert_eq!(
            found[0].candidate["fragments"][0]["start_column"],
            prefix.chars().count() + 1
        );
    }
}

#[test]
fn deleted_extracts_split_only_at_confirmed_openings_and_require_review() {
    let pages = [page(
        1,
        "30 An amendment.\n… 129 This quotation contains an amended requirement. 31 The following amendment adds a separate disclosure.\n32 Later.",
    )];
    let reading = ["129 This quotation contains an amended requirement.\n31 The following amendment adds a separate disclosure.".into()];
    let spans = index(&pages, Some(&reading));
    assert_eq!(spans[2].label, "31");
    let page_with_note = page(
        1,
        "## Deleted IFRS 1 text\n44G Earlier requirement.¹ 1 The note describes an editorial correction.",
    );
    let note = ["44G Earlier requirement.\n1 The note describes an editorial correction.".into()];
    assert_eq!(index(&[page_with_note], Some(&note)).len(), 1);
    let raw = "## Deleted IFRS 2 text\n2 First extract. 7 A fabricated provision applies to all entities. 10 Another illustration ends here.";
    let pages = [page(1, raw)];
    assert_eq!(index(&pages, None).len(), 1);
    let reading = ["2 First extract.\n7 A fabricated provision applies to all entities.".into()];
    let found = index(&pages, Some(&reading));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].text, "2 First extract.");
    assert!(found.iter().all(|p| {
        p.candidate["needs_review"] == true
            && p.candidate["review_reasons"]
                .as_array()
                .unwrap()
                .iter()
                .any(|reason| reason.as_str().unwrap().contains("deleted text"))
    }));
    let pages = [page(
        1,
        "4 Earlier text.\n<s>5</s> Struck provision.\n6 Later text.",
    )];
    let found = index(&pages, None);
    assert_eq!(found[1].label, "5");
    assert_eq!(found[1].text, "<s>5</s> Struck provision.");
    assert_eq!(found[1].candidate["needs_review"], true);
    assert!(label_at("**CO2 equivalent**").is_none());
    assert!(label_at("CU35 and CU40 are payable.").is_none());
}

#[test]
fn an_incomplete_column_or_short_note_keeps_the_apparent_marker() {
    for (first, tail, note) in [
        (
            "1\tReference.",
            "A provision can continue on another page.",
            "Some long words about a separate reference.",
        ),
        (
            "1 Reference.",
            "# A heading can cover an entire line",
            "Some long words about a separate reference.",
        ),
        (
            "1 Reference.",
            "A provision can continue on another page.",
            "Short reference.",
        ),
    ] {
        let pages = [page(1, &format!("{first}\n{tail}"))];
        let mut lines = lines_with(&pages, &HashMap::new(), &[vec![(1, 0, "2")]], None);
        assert_eq!(lines[0].anchor, Some("1"));
        assert!(lines[1].recovered);
        trim_displaced_note(&mut lines, &format!("Earlier.\n1 {note}"));
        assert_eq!(lines[0].anchor, Some("1"));
        assert!(!lines[0].skip);
        assert_eq!(lines[1].text, tail);
    }
}

#[test]
fn a_note_split_between_the_margin_and_the_page_foot_needs_every_word() {
    let body = "A provision that continues on the following page";
    let note = "These words are part of a separate";
    let raw = format!("BC1\n1 note.\n{body}\n\n{note}");
    for (ending, count) in [("note.", 1), ("requirement.", 2)] {
        let reading = [format!(
            "BC1 {body}\n1 {note} {ending}\nAuthorised Version F123"
        )];
        let spans = index(&[page(1, &raw)], Some(&reading));
        assert_eq!(spans.len(), count);
        if count == 1 {
            assert_eq!(spans[0].text, body);
        }
    }
    let raw = format!("BC1\n1 ED 111\n\n{body}<sup>1</sup>. *Title of a separate note.*");
    let reading = [format!("BC1 {body}\n1 ED 111 Title of a separate note.")];
    let spans = index(&[page(1, &raw)], Some(&reading));
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].text, format!("{body}<sup>1</sup>."));
}

#[test]
fn an_unruled_note_ignores_skipped_lines_and_keeps_a_different_link() {
    let lead = "7 The passage ends in the";
    let note = "18 These six words complete the note.";
    let pages = [page(1, &format!("{lead} {note}\n## A title\nSkipped text"))];
    let mut lines = page_lines(&pages, None);
    lines[2].skip = true;
    trim_unruled_note(&mut lines, note);
    assert_eq!(lines[0].text, lead);

    let title = "The complete guide to a fabricated transaction";
    for (domain, remove) in [("example.org", true), ("example.com", false)] {
        let text = format!("7 Earlier.\n*{title}*\nPublisher, [https://example.org]");
        let pages = [page(1, &text)];
        let mut lines = page_lines(&pages, None);
        trim_unruled_note(&mut lines, &format!("8 Publisher {title} https://{domain}"));
        assert_eq!((lines[1].skip, lines[2].skip), (remove, remove));
    }
}

#[test]
fn footnote_numbers_and_body_lengths_have_independent_limits() {
    for (number, body, removed) in [
        ("18", "These six words complete the note.", true),
        ("123", "These six words complete the note.", false),
        ("18", "These five words stay here.", false),
    ] {
        let text = format!("7 The passage ends in the {number} {body}");
        let pages = [page(1, &text)];
        let mut lines = page_lines(&pages, None);
        trim_unruled_note(
            &mut lines,
            &format!("{number} {body}\n## AASB 99-compiled STANDARD"),
        );
        assert_eq!(
            lines[0].text,
            if removed {
                "7 The passage ends in the"
            } else {
                &text
            }
        );
    }
}

#[test]
fn a_note_without_a_rule_needs_an_independent_number_and_matching_words() {
    for (extracted, reading, expected) in [
        (
            "7 A sentence ending in the 3 The chart illustrates a single fictional transaction.",
            "7 A sentence ending in the\n3 The chart illustrates a single fictional transaction.",
            "7 A sentence ending in the",
        ),
        (
            "7 A sentence ending in the\n*Illustrative schedule of fabricated assets and liabilities*",
            "7 A sentence ending in the\n3Illustrative schedule of fabricated assets and liabilities",
            "7 A sentence ending in the",
        ),
        (
            "7 Earlier.\n*A guide to the illustrative amounts in a fabricated transaction*, published in July\nPublisher name, [https://example.org]",
            "7 Earlier.\n8 Publisher name, A guide to the illustrative amounts in a fabricated transaction, published in July",
            "7 Earlier.",
        ),
        (
            "7 Applies after 1 July 2026 to every reporting entity.",
            "7 Applies after\n1 July 2026 to every reporting entity.",
            "7 Applies after 1 July 2026 to every reporting entity.",
        ),
    ] {
        let found = index(&[page(1, extracted)], Some(&[reading.into()]));
        assert_eq!(found[0].text, expected);
    }
}

#[test]
fn a_detached_number_after_a_deletion_keeps_the_marker_separate() {
    let pages = [page(
        1,
        "D9\nD9A D9B\nThe first disclosure includes the following words. [Deleted] The last disclosure concerns a fabricated annual report.\nD10 Other.",
    )];
    let readings = ["D9 The first disclosure includes the following words.\nD9A [Deleted]\nD9B The last disclosure concerns a fabricated annual report.\nD10 Other.".into()];
    let found = index(&pages, Some(&readings));
    assert_eq!(
        found
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        ["D9", "D9A", "D9B", "D10"]
    );
    assert_eq!(found[1].label, "D9A");
    assert_eq!(found[1].text, "[Deleted]");
    assert_eq!(
        found[2].text,
        "The last disclosure concerns a fabricated annual report."
    );
}

#[test]
fn only_a_printed_margin_number_allows_a_word_split_in_the_other_reading() {
    let raw = "A fabricated financial statement contains specific disclosures.";
    let reading = ["BC1 A fabricated finan cial statement contains specific disclosures.".into()];
    assert!(index(&[page(1, raw)], Some(&reading)).is_empty());
    let text = format!("BC1\n{raw}\n[Not included]\nBC3 Other.");
    let found = index(&[page(1, &text)], Some(&reading));
    assert_eq!(found[0].label, "BC1");
    assert_eq!(found[0].text, raw);
}
