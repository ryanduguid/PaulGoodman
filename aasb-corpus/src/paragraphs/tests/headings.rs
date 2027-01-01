// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn a_wrapped_date_keeps_its_year_with_the_previous_paragraph() {
    let pages = [
        page(
            1,
            "39AH This applies on or after\n**STANDARD** **AASB 1-compiled**",
        ),
        page(
            2,
            "1 January 2023. Earlier application is permitted. 39AI A new provision.",
        ),
    ];
    let found = index(&pages, None);
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0].text,
        "39AH This applies on or after\n1 January 2023. Earlier application is permitted."
    );
    assert_eq!(found[1].label, "39AI");
    assert_eq!(label_at("## 14 April 2005."), None);
    assert_eq!(label_at("1 July invoices close."), Some("1"));
    assert_eq!(label_at("31 May 20262."), Some("31"));
    assert_eq!(label_at("32 May 2026."), Some("32"));
    assert_eq!(label_at("31 January 20X2, Debit Cash"), None);
    assert_eq!(label_at("1 February 20X0"), None);
    assert_eq!(label_at("1 February 20X22 balances"), Some("1"));
    assert_eq!(label_at("31 May 20XX amounts"), Some("31"));
}

#[test]
fn separately_underlined_numbers_still_need_a_confirmed_start() {
    let text = "<u>117A</u> <u>A separate provision applies here.</u>";
    assert_eq!(printed_label(text, Some("117"), None), Some("117A"));
    assert_eq!(printed_label(text, None, None), None);
    assert_eq!(label_at("<u>117AXY</u> Other words."), None);
    assert_eq!(label_at("117A</u> Other words."), None);
}

#[test]
fn a_markdown_note_does_not_break_a_continuation() {
    assert!(reference_footnote("[^*]: A separate note."));
    assert!(reference_footnote("[^<u>4A</u>]: An added note."));
    assert!(reference_footnote("[^<s>2</s>]: A deleted note."));
    assert!(reference_footnote("[^<u><s>1</s></u>]: A changed note."));
    assert!(reference_footnote("[^<s><u>2</u></s>]: A changed note."));
    assert!(reference_footnote("[^†]: A separate note."));
    assert!(reference_footnote("[^‡]: A separate note."));
    let pages = [
        page(
            1,
            "5 The first condition is\n[^AusCF3]: A note. 6 Inside the note.",
        ),
        page(2, "met on this page.\n6 The next condition."),
    ];
    let found = index(&pages, None);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].text, "5 The first condition is\nmet on this page.");
    assert_eq!(found[0].candidate["reference_footnotes"][0]["line"], 2);
    for line in [
        "[^x]: Lowercase.",
        "[^<u>2]: Unclosed.",
        "[^1</s>]: Mismatched.",
        "[^1]: ",
        "[^2]:no space",
        "[^3] is a reference.",
    ] {
        assert!(!reference_footnote(line));
    }
}

#[test]
fn a_printed_range_can_wrap_over_a_page() {
    let first = page(1, "BC10 Read paragraphs B12 and F20–\n## AASB 1 STANDARD");
    let pages = [first, page(2, "F27 require an explanation.\nBC11 Next.")];
    let found = index(&pages, None);
    assert_eq!(found.len(), 2);
    assert!(found[0].text.ends_with("F27 require an explanation."));
    for end in ["F20–</u>", "F20–  "] {
        let first = page(1, &format!("BC10 Read <u>paragraphs B12 and {end}"));
        let second = page(
            2,
            "## AASB 1 STANDARD\n\nF27 require an explanation.\nBC11 Next.",
        );
        let found = index(&[first, second], None);
        assert_eq!(found.len(), 2);
        assert!(found[0].text.ends_with("F27 require an explanation."));
    }
    for (before, after) in [
        ("B1 See paragraphs F20–", "G27 other words."),
        ("B1 See paragraphs F20–", "F27 This starts here."),
        ("B1 See trade items F20–", "F27 another matter."),
    ] {
        assert_eq!(index(&[page(1, before), page(2, after)], None).len(), 2);
    }
    assert!(wrapped_reference(
        "In paragraph",
        "5.7.5 (see paragraph 6.5.8)."
    ));
}

#[test]
fn an_amendment_can_introduce_a_lower_number_at_the_page_foot() {
    for intro in [
        "5 Paragraphs 2, 9C and 9D are added as follows:",
        "5 Paragraphs 2 and 9C are added as follows:",
        "5 Paragraph 2 is added as follows:",
        "5 Paragraphs 2–9 are amended as follows:",
    ] {
        let lines = [intro, "", "2 This table applies."];
        assert!(!footnote_at([Some("5"), Some("4")], &lines, 2));
    }
    let lines = [
        "5 Paragraphs 20, 21 and 22 are added as follows:",
        "2 A note.",
    ];
    assert!(footnote_at([Some("5"), Some("4")], &lines, 1));
    assert!(!heading("# *(a) IFRS 9 applies to contracts that*"));
    assert!(!heading("# *(a) the first condition*"));
    assert!(!heading("# *(a) Cash is transferred.*"));
    assert!(!heading("# *(a) the first condition"));
    assert!(!heading("## (a) the first condition"));
}

#[test]
fn running_compilation_details_identify_history_pages_only() {
    assert!(front_matter(&page(
        23,
        "|AASB 134-compiled||COMPILATION DETAILS|"
    )));
    assert!(front_matter(&page(
        68,
        "Aus4.1 Amended.\n## AASB 15-compiled 68 COMPILATION DETAILS"
    )));
    assert!(!front_matter(&page(
        2,
        "## COMPILATION DETAILS\n4 A substantive clause."
    )));
}

#[test]
fn repeated_insertions_need_the_exact_numbered_instruction_and_opening() {
    let text = "<u>AusCF1 These entities must disclose their annual revenue.</u>";
    let intro = "46 Paragraph AusCF1 is added before paragraph 1 as follows:";
    let reading = format!(
        "AusCF1 Earlier entities:\n{intro}\nAusCF1 These entities must disclose their annual revenue."
    );
    assert_eq!(
        printed_label(text, Some("46"), Some(&reading)),
        Some("AusCF1")
    );
    for earlier in ["45", "BC46"] {
        assert_eq!(printed_label(text, Some(earlier), Some(&reading)), None);
    }
    for other in [
        reading.replace("annual", "monthly"),
        reading.replace("AusCF1 is", "AusCF10 is"),
        format!("{reading}\n{intro}\nAusCF1 Other."),
    ] {
        assert_eq!(printed_label(text, Some("46"), Some(&other)), None);
    }
}

#[test]
fn underlined_amendments_allow_one_split_word_in_a_unique_reading() {
    let text = "<u>20A Items may be produced during installation.</u>";
    let printed =
        "20A Items may be produced dur ing installation.\nSee paragraph\n20A for the detail.";
    assert_eq!(printed_label(text, Some("17"), Some(printed)), Some("20A"));
    for other in [
        printed.replace("dur ing", "du ring X"),
        printed.replace("See paragraph", "Another heading"),
        printed.replace("dur ing", "dur\ning"),
    ] {
        assert_eq!(printed_label(text, Some("17"), Some(&other)), None);
    }
}

#[test]
fn a_deleted_text_running_title_does_not_break_a_citation() {
    let pages = [
        page(
            1,
            "39P Follow the rules in *Accounting Policies, Changes in*\n## DELETED IFRS 1 TEXT\n## AASB 1-compiled",
        ),
        page(
            2,
            "*Accounting Estimates and Errors* when applying the change.\n39Q Later.",
        ),
    ];
    let found = index(&pages, None);
    assert_eq!(
        found[0].text,
        "39P Follow the rules in *Accounting Policies, Changes in*\n*Accounting Estimates and Errors* when applying the change."
    );
}

#[test]
fn an_attached_word_requires_an_unambiguous_detached_margin_label() {
    let a = "Improvements to the guidance apply prospectively.";
    let b = "Earlier application is permitted for all entities.";
    let reading = [format!("39E{a}\n39F {b}")];
    let raw = format!("39E\n39F\n{a} {b}");
    let found = index(&[page(1, &raw)], Some(&reading));
    assert_eq!(found[0].label, "39E");
    assert_eq!(found[0].text, a);
    assert_eq!(found[0].candidate["needs_review"], true);
    assert!(joined_opening("39EIFRS", &["39E", "39EI"]).is_none());
    assert!(joined_opening("39EImprovements", &["39"]).is_none());
    assert!(joined_opening("39Eimprovements", &["39E"]).is_none());
}

#[test]
fn a_detached_pair_can_resume_after_a_gap_within_a_line() {
    let a = "This amendment applies to the following reporting periods.";
    let b = "Another adjustment takes effect in the following year.";
    let earlier = "103R Earlier provisions continue to apply.";
    let reading = [format!("{earlier}\n108C {a}\n108D {b}")];
    for (column, count) in [("108C\n108D", 3), ("108C", 1), ("108D\n108C", 1), ("", 1)] {
        let raw = format!("{column}\n{earlier} {a} {b}");
        let spans = index(&[page(1, &raw)], Some(&reading));
        assert_eq!(spans.len(), count, "{column}");
        if count == 3 {
            assert_eq!(spans[0].text, earlier);
            assert_eq!(spans[1].label, "108C");
            assert_eq!(spans[1].text, a);
            assert_eq!(spans[2].text, b);
            assert_eq!(spans[1].candidate["needs_review"], true);
        }
    }
}

#[test]
fn quoted_clauses_do_not_turn_a_later_amendment_into_a_note() {
    let start = "Paragraph AusC9A.1 is added to the appendix.";
    let text = format!(
        "{start}\n14 Next amendment.\nAusC34.1 First quotation.\nAusC34.2 Second quotation.\n15 Appendix E is added as set out below."
    );
    let pages = [page(1, "B121 Earlier."), page(2, &text)];
    let reading = [String::new(), format!("13 {text}")];
    let spans = index(&pages, Some(&reading));
    assert_eq!(spans[1].label, "13");
    assert_eq!(spans[1].text, start);
    assert_eq!(spans.last().unwrap().label, "15");
    assert!(footnote_at(
        [Some("B121"), None],
        &["Body.", "15 Appendix E is added."],
        1
    ));
}

#[test]
fn an_instruction_after_two_extracts_can_introduce_the_next_page() {
    for intro in [
        "7 Paragraphs Aus1.2.1 and Aus1.3.1 are added. Other text is included for ease of reference:",
        "7 Paragraphs Aus1.2.1 and Aus1.3.1 are added. For ease of reference. Notes are omitted:",
    ] {
        let text = format!(
            "6 Paragraph 12 is amended.\nSP1.5 First quotation.\nAusSP1.5.1 Second quotation.\n{intro}\n## AASB 1 STANDARD"
        );
        let found = index(&[page(1, &text), page(2, "1.2 Another extract.")], None);
        assert_eq!(found[3].label, "7");
        assert_eq!(found[3].text, intro);
        assert!(footnote_at([Some("SP1.5"), None], &["Body.", intro], 1));
    }
}

#[test]
fn separate_amendment_instructions_do_not_extend_a_requirement() {
    for notice in [
        "Paragraphs B21–B22, B24 and B28 are amended. New text is underlined.",
        "Paragraphs C1A–C1B and C6 and its subheading are added.",
        "Paragraph Aus1.2(a) is deleted, and the heading changes.",
        "Paragraph 2 is replaced.",
        "Paragraphs 8 and 9 are renumbered.",
    ] {
        let pages = [
            page(1, "B63A An inserted provision"),
            page(
                2,
                &format!("<u>continues here.</u>\n{notice}\n## Appendix C\nC1A Next."),
            ),
        ];
        let spans = index(&pages, None);
        assert_eq!(
            spans[0].text,
            "B63A An inserted provision\n<u>continues here.</u>"
        );
        assert_eq!(spans[0].candidate["needs_review"], true);
    }
    for body in [
        "Paragraph 12 is applied as follows.",
        "Paragraphs 3 and 4 are not amended.",
        "Paragraph headings are amended.",
        "Paragraph 4 is retained. Other requirements are amended.",
    ] {
        let pages = [page(1, &format!("3 A requirement.\n{body}\n4 Next."))];
        assert!(index(&pages, None)[0].text.ends_with(body));
    }
    let pages = [page(
        1,
        "3 This also applies when\nParagraph 2 is amended.\n4 Next.",
    )];
    assert!(index(&pages, None)[0].text.contains("Paragraph 2"));
}

#[test]
fn a_repeal_ends_before_an_out_of_order_appendix_preface() {
    for marker in OMISSIONS {
        let first = format!("## Aus37.2 {marker}");
        let pages = [
            page(1, &first),
            page(
                2,
                "*This appendix is an integral part of a standard.*\n## Appendix A\nA1 Next.",
            ),
        ];
        let spans = index(&pages, None);
        assert_eq!(spans[0].text, first);
        assert_eq!(spans[0].candidate["needs_review"], true);
    }
    let pages = [page(
        1,
        "8 [Repealed] in part.\nThe rest still applies.\n9 Next.",
    )];
    assert!(
        index(&pages, None)[0]
            .text
            .contains("The rest still applies.")
    );
}

#[test]
fn duplicate_ocr_and_uncertain_spans_are_never_silently_resolved() {
    let mut ocr = page(2, "35 Another fabricated occurrence.\n36 Next requirement.");
    ocr.needs_review = true;
    ocr.provenance = "ocr".into();
    let pages = [
        page(1, "35 A fabricated occurrence.\n36 Next requirement."),
        ocr,
    ];
    assert_eq!(lookup(&pages, "35").unwrap()["status"], "ambiguous");
    assert_eq!(lookup(&pages[1..], "35").unwrap()["status"], "needs_review");
    for text in [
        "35 Final unbounded text.",
        "35 Text.\n# New section\nUnanchored content.\n36 Next.",
        "35 Text.\n39 Gap.",
        "35 Text.\n| Column | Value |\n36 Next.",
    ] {
        assert_eq!(
            lookup(&[page(1, text)], "35").unwrap()["status"],
            "needs_review"
        );
    }
    assert_eq!(
        lookup(
            &[page(1, "35 Begins here."), page(3, "Continues.\n36 Next.")],
            "35"
        )
        .unwrap()["status"],
        "needs_review"
    );
}

#[test]
fn heading_markup_on_subparagraphs_keeps_the_parent_complete() {
    for text in [
        "67 The requirement includes:\n## <u>(a) First condition</u>\n## <u>(b) Second condition.</u>\n68 Next requirement.",
        "## 67 Fabricated requirement:\n\n## (a) First condition\n\n## (b) Second condition\n\n68 Next requirement.",
        "67 Fabricated requirement:\n**(a) First condition**\n**(b) Second condition**\n**(iv) Nested condition**\n68 Next requirement.",
    ] {
        let found = lookup(&[page(1, text)], "67").unwrap();
        assert_eq!(found["status"], "found");
        assert_eq!(found["candidates"][0]["next_paragraph"], "68");
        let retained = found["candidates"][0]["fragments"][0]["text"]
            .as_str()
            .unwrap();
        assert_eq!(
            retained,
            text.split("\n68 Next requirement.")
                .next()
                .unwrap()
                .trim_end()
        );
    }
}

#[test]
fn heading_markup_does_not_hide_an_underlined_number() {
    let pages = [page(
        1,
        "24 The first statement.\n## <u>25 The short statement.</u>\n26 The next statement.",
    )];
    let spans = index(&pages, None);
    assert_eq!(spans[0].text, "24 The first statement.");
    assert_eq!(spans[1].label, "25");
    assert_eq!(spans[1].text, "## <u>25 The short statement.</u>");
    assert_eq!(spans[2].label, "26");
    let pages = [page(
        1,
        "3.1.1 End.\n## <u>3.2 A new section with six or more words</u>\n\n### A subtitle\n3.2.1 Start.\n## <u>Rules in paragraphs16A–</u>\n\n## <u>16B or paragraphs 16C to 16D in a title</u>\n3.2.2 End.",
    )];
    let reading = ["3.2 A new section with six or more words\n3.2.1 Start.\n16B or paragraphs 16C to 16D in a title".to_owned()];
    let spans = index(&pages, Some(&reading));
    assert_eq!(
        spans.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
        ["3.1.1", "3.2.1", "3.2.2"]
    );
    assert_eq!(
        printed_label("## <u>3.1 Initial recognition</u>", None, None),
        None
    );
}

#[test]
fn a_numbered_omission_is_a_paragraph_even_before_a_local_insertion() {
    for marker in OMISSIONS {
        let omitted = format!("## <u>25 {marker}</u>");
        for gap in ["", "Other content.\n"] {
            let pages = [page(
                1,
                &format!(
                    "24 Earlier.\n{omitted}\n{gap}25.1 A local replacement starts here.\n26 Later."
                ),
            )];
            let spans = index(&pages, None);
            assert_eq!(spans[1].label, "25");
            assert_eq!(spans[1].text, omitted);
            assert_eq!(spans[2].label, "25.1");
        }
    }
}

#[test]
fn a_numbered_clause_can_start_with_a_lowercase_identifier() {
    let pages = [page(
        1,
        "24 Earlier.\n## <u>25 iXBRL reports must include all declared periods.</u>\n26 Later.",
    )];
    let spans = index(&pages, None);
    assert_eq!(spans[1].label, "25");
    assert_eq!(
        spans[1].text,
        "## <u>25 iXBRL reports must include all declared periods.</u>"
    );
}
