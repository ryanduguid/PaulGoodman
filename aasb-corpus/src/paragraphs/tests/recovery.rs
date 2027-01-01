// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn second_reader_places_a_margin_label_extraction_dropped() {
    // As AASB S2 (September 2024) paragraphs 22 and 29: the margin number is missing.
    let pages = [
        page(
            1,
            "21 An entity shall state the fabricated first requirement.\n",
        ),
        page(
            2,
            "# Fabricated resilience\n\nAn entity shall disclose fabricated resilience information for users.\n\n(a) the first part; and\n(b) the second part for the year ended 30 June 2025 fabricated words appear here.\n",
        ),
        page(3, "23 Fabricated next paragraph text here.\n"),
    ];
    let readings: Vec<String> = [
            "AASB S2 1 STANDARD\n21 An entity shall state the fabricated first requirement.\n",
            "AASB S2 2 STANDARD\nFabricated resilience\n22 An entity shall disclose fabricated resilience\ninformation for users.\n(a) the first part; and\n(b) the second part for the year ended\n30 June 2025 fabricated words appear here.\n",
            "AASB S2 3 STANDARD\n23 Fabricated next paragraph text here.\n",
        ]
        .map(String::from)
        .into();
    assert_eq!(lookup(&pages, "22").unwrap()["status"], "not_found");
    let found = recovered(&pages, &readings, "22");
    assert_eq!(found["status"], "needs_review");
    let candidate = &found["candidates"][0];
    assert_eq!(candidate["review_reasons"], json!([LOST]));
    assert_eq!(candidate["next_paragraph"], "23");
    assert_eq!(candidate["fragments"][0]["pdf_page"], 2);
    assert_eq!(candidate["fragments"][0]["start_line"], 3);
    assert!(
        candidate["fragments"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("fabricated words appear here.")
    );
    let earlier = recovered(&pages, &readings, "21");
    assert_eq!(earlier["status"], "found");
    assert_eq!(earlier["candidates"][0]["next_paragraph"], "22");
    // A date the reader wraps to a line start is not a paragraph.
    assert_eq!(recovered(&pages, &readings, "30")["status"], "not_found");
}

#[test]
fn a_repeated_number_with_an_explicit_deletion_still_ends_the_previous_paragraph() {
    let pages = [
        page(
            1,
            "A fabricated disclosure is required here. 23 [Deleted by the AASB] Aus23.1 Replacement.\n24 Next.",
        ),
        page(2, "# Appendix D\n23 Reproduced wording."),
    ];
    let readings = ["22 A fabricated disclosure is required here.\n23 [Deleted by the AASB]\nAus23.1 Replacement.\n24 Next.".to_owned()];
    let found = recovered(&pages, &readings, "22");
    assert_eq!(found["status"], "needs_review");
    let candidate = &found["candidates"][0];
    assert_eq!(candidate["next_paragraph"], "23");
    assert_eq!(
        candidate["fragments"][0]["text"],
        "A fabricated disclosure is required here."
    );
    assert_eq!(candidate["fragments"][0]["end_column"], 41);
    let repeated = recovered(&pages, &readings, "23");
    assert_eq!(repeated["status"], "ambiguous");
    assert_eq!(candidate["needs_review"], true);
    assert_eq!(
        repeated["candidates"][0]["fragments"][0]["text"],
        "23 [Deleted by the AASB]"
    );
    assert_eq!(repeated["candidates"][1]["fragments"][0]["pdf_page"], 2);
    assert_eq!(
        recovered(&pages, &readings, "Aus23.1")["candidates"][0]["fragments"][0]["text"],
        "Aus23.1 Replacement."
    );
}

#[test]
fn inline_headings_before_restored_labels_leave_exact_unicode_columns() {
    let pages = [page(
        1,
        "B26\nB27\nB28\nB29\nThe café has six fabricated items here. **First heading** Another six fabricated items go here. **Second heading** The third fabricated sentence is here. **Third heading** A fourth fabricated sentence goes here.",
    )];
    let readings = ["B26 The café has six fabricated items here.\nFirst heading\nB27 Another six fabricated items go here.\nSecond heading\nB28 The third fabricated sentence is here.\nThird heading\nB29 A fourth fabricated sentence goes here.".to_owned()];
    let entries = index(&pages, Some(&readings));
    assert_eq!(entries.len(), 4);
    for (entry, expected) in entries.iter().zip([
        "The café has six fabricated items here.",
        "Another six fabricated items go here.",
        "The third fabricated sentence is here.",
        "A fourth fabricated sentence goes here.",
    ]) {
        assert_eq!(entry.text, expected);
        let reasons = entry.candidate["review_reasons"]
            .as_array()
            .expect("review reasons");
        assert!(reasons.iter().any(|reason| reason == LOST), "{reasons:?}");
        let fragment = &entry.candidate["fragments"][0];
        let start = fragment["start_column"].as_u64().unwrap_or(1) - 1;
        let line = pages[0].text.lines().nth(4).expect("fabricated body");
        let end = fragment["end_column"]
            .as_u64()
            .unwrap_or(line.chars().count() as u64);
        let span: String = line
            .chars()
            .skip(start as usize)
            .take((end - start) as usize)
            .collect();
        assert_eq!(span, expected);
    }
}

#[test]
fn a_reader_can_distinguish_a_reproduced_sentence_without_resolving_the_ambiguity() {
    let pages = [
        page(
            1,
            "B9 Earlier paragraph. B10 These fabricated opening words apply here.\nB11 Next.",
        ),
        page(2, "B10 Reproduction."),
    ];
    let reading = [
        "B9 Earlier paragraph.\nB10 These fabricated opening words apply here.\nB11 Next."
            .to_owned(),
    ];
    let found = recovered(&pages, &reading, "B10");
    assert_eq!(found["status"], "ambiguous");
    assert_eq!(recovered(&pages, &reading, "B9")["status"], "needs_review");
    assert_eq!(
        found["candidates"][0]["fragments"][0]["text"],
        "B10 These fabricated opening words apply here."
    );
    assert_eq!(lookup(&pages, "B10").expect("lookup")["candidate_count"], 1);
    for bad in [
        "B10 These words do not match the same opening.",
        "B10 These fabricated opening words apply here.\nB10 Another start.",
        "No matching start.",
    ] {
        assert_eq!(
            recovered(&pages, &[bad.to_owned()], "B10")["candidate_count"],
            1
        );
    }
    let pages = [page(
        1,
        "20 [Not included] **Aus20.1 The fabricated requirement applies.**\n21 Next.",
    )];
    assert_eq!(index(&pages, None)[0].text, "20 [Not included]");
}

#[test]
fn a_reader_prefix_stops_at_the_requested_word_across_line_breaks() {
    let lines = [
        "label First two",
        "then three words",
        "and these extra words",
    ];
    assert_eq!(
        first_words(&lines, 0, 6, 6),
        ["First", "two", "then", "three", "words", "and"]
    );
    let shifted = ["omit", "take", "six words only from these lines"];
    assert_eq!(
        first_words(&shifted, 1, 0, 6),
        ["take", "six", "words", "only", "from", "these"]
    );
    let shared = "These first eight words repeat in both versions";
    let a = format!("{shared} and then diverge immediately.");
    let b = format!("{shared} followed by different words.");
    let texts = [a.as_str(), b.as_str()];
    assert_eq!(
        unique_opening(&texts, &paragraph_starts(&texts), &[&b], 0, 0),
        Some((1, 0))
    );
}

#[test]
fn a_repeated_deletion_and_an_indented_reader_start_keep_their_positions() {
    let repeated = HashMap::from([("3", (2, 0, 0))]);
    for marker in ["[Deleted]", "[Deleted by the AASB]", "[Not included]"] {
        let text = format!("2 Done. 3 {marker}");
        assert_eq!(following(&text, "2", &repeated, None, &[]), Some(8));
    }
    let opening = "B10 The first six words are identical.";
    let reading = format!("    {opening}");
    assert!(
        confirms_start(&reading, "B10", opening),
        "reader indentation"
    );
    assert_eq!(deleted_range("B10 Ordinary text."), None);
    assert_eq!(after_deleted_marker("B10 Ordinary text."), None);
    assert_eq!(following(opening, "B10", &repeated, None, &[]), None);
    assert!(footer("## AASB 42 STANDARD"), "running imprint");
}

#[test]
fn framework_additions_need_a_matching_start_on_the_same_page() {
    let text = "1 Finished. AusCF1 Some entities have additional reporting requirements.\n2 Later.";
    let pages = [page(1, text)];
    let reading = [text.replace(". AusCF1", ".\nAusCF1")];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[0].text, "1 Finished.");
    assert_eq!(entries[1].label, "AusCF1");
    assert_eq!(index(&pages, None).len(), 2);
    assert_eq!(index(&pages, Some(&[text.to_owned()])).len(), 2);
    assert_eq!(
        index(&pages, Some(&[reading[0].replace("entities", "others")])).len(),
        2
    );
}

#[test]
fn a_complete_framework_list_lead_requires_an_exact_unique_line() {
    let lead = "AusCF1 The groups are:";
    let pages = [page(1, &format!("1 Finished. {lead}\n(a) First\n2 Next."))];
    let reading = [format!("1 Finished.\n{lead}\n(a) First\n2 Next.")];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[0].text, "1 Finished.");
    assert_eq!(entries[1].text, "AusCF1 The groups are:\n(a) First");
    assert!(!confirms_start(&format!("{lead} more"), "AusCF1", lead));
    assert!(!confirms_start(&format!("{lead}\n{lead}"), "AusCF1", lead));
}

#[test]
fn omitted_ranges_split_without_inventing_their_endpoints() {
    let pages = [page(
        1,
        "B2 Finished. B3– B7 [Not included] B8 Later. B9 [Not included] B10 Other.",
    )];
    let entries = index(&pages, None);
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>(),
        [
            "B2 Finished.",
            "B8 Later.",
            "B9 [Not included]",
            "B10 Other."
        ]
    );
}

#[test]
fn headings_distinguish_blank_lines_from_wrapped_references() {
    for (text, expected) in [
        ("3 Applies.\n\nParagraph 4 is amended.", true),
        ("3 See paragraph\n\n## 4 of the Standard", false),
        ("3 Applies.\n\n## 4 Other provisions", true),
    ] {
        let pages = [page(1, text)];
        let mut lines = page_lines(&pages, None);
        let (last, prior) = lines.split_last_mut().unwrap();
        last.anchor = None;
        assert_eq!(section_heading(prior, last), expected, "{text}");
    }
    let pages = [page(1, "3 First."), page(2, "\n## Further rules.")];
    let mut lines = page_lines(&pages, None);
    let (last, prior) = lines.split_last_mut().unwrap();
    assert!(section_heading(prior, last));
}

#[test]
fn an_editorial_footnote_needs_an_amendment_context() {
    let intro = "A footnote is added to explain the calculation.";
    let pages = [page(1, &format!("1 Body.\n{intro}\n2 Later."))];
    let mut lines = page_lines(&pages, None);
    assert!(!section_heading(&lines[..1], &lines[1]));
    lines[0].amendment = true;
    assert!(section_heading(&lines[..1], &lines[1]));
    assert!(!section_heading(&lines[..1], &lines[2]));
}

#[test]
fn a_deleted_range_can_finish_in_the_first_table_row() {
    for (label, range, end) in [("3", "4–", "7A"), ("8C", "8D–", "8E")] {
        let first = format!("{label} End here.");
        let text = format!("{first}\n{range}\n\n|{end}|[Deleted by the AASB]|\n|---|---|");
        let result = index(&[page(1, &text)], None);
        assert_eq!(result[0].text, first);
        assert_eq!(result[0].candidate["needs_review"], true);
    }
    for extra in [
        "4–",
        "4–\n|7|New text|",
        "4–\n|7|[Deleted]|Note|",
        "4–\n|7|[Deleted]||",
        "4–\n|B7|[Deleted]|",
        "4–\n|3|[Deleted]|",
        "4–\n|7|[Deleted]",
        "4–\n|7|",
        "4–\nother text",
        "4–\n|x|[Deleted]|",
        "8–\n|9|[Deleted]|",
        "x–\n|7|[Deleted]|",
    ] {
        let text = format!("3 End here.\n{extra}");
        assert_eq!(index(&[page(1, &text)], None)[0].text, text);
    }
    for next in ["|4|[Deleted]|", "7 [Deleted]"] {
        let text = format!("3 End here.\n4–\n{next}");
        let entries = index(&[page(1, &text)], None);
        assert_eq!(entries[0].text, "3 End here.\n4–");
        assert_eq!(entries[1].text, next);
    }
    let pages = [page(1, "3 End here.\n4–"), page(2, "|7|[Deleted]|")];
    assert!(index(&pages, None)[0].text.ends_with("|7|[Deleted]|"));
}

#[test]
fn table_cells_cannot_split_a_paragraph_at_a_deleted_range() {
    for table in [
        "| Cell. 2–3 [Deleted] 4 Next. |",
        "<table>Cell. 2–3 [Deleted] 4 Next.</table>",
    ] {
        assert_eq!(following(table, "1", &HashMap::new(), None, &[]), None);
    }
}

#[test]
fn a_wrapped_heading_needs_review_but_a_normal_footer_does_not() {
    let pages = [page(
        1,
        "1 Earlier sentence.\n## A further sentence.\n2 Next.\n## AASB 99-compiled STANDARD\n3 Last.",
    )];
    let entries = index(&pages, None);
    assert_eq!(
        entries[0].text,
        "1 Earlier sentence.\n## A further sentence."
    );
    assert_eq!(entries[0].candidate["needs_review"], true);
    assert_eq!(entries[1].candidate["needs_review"], false);
    let pages = [
        page(1, "1 Earlier sentence.\n## AASB 99-compiled STANDARD"),
        page(2, "## A different section.\n2 Next."),
    ];
    assert_eq!(index(&pages, None)[0].text, "1 Earlier sentence.");
}

#[test]
fn a_detached_label_needs_a_neighbour_in_the_same_series() {
    let restored = [(5, 0, "B7")];
    let column = ["B6", "", "B7", "", "B8", "Body of B7."];
    assert!(not_text(&column, 0, &restored), "unplaced before B7");
    assert!(not_text(&column, 4, &restored), "unplaced after B7");
    assert!(!not_text(&column, 0, &[]), "no reader support");
    assert!(!not_text(&["6", "B7"], 0, &restored), "other series");
    assert!(!not_text(&["B7", "B9"], 1, &restored), "non-adjacent");
    assert!(!not_text(&["B6", "Prose", "B7"], 0, &restored), "separated");
}

#[test]
fn only_a_running_section_name_can_join_unfinished_text() {
    for title in [
        "## APPENDIX XY",
        "## APPENDIX a",
        "## APPENDIX ",
        "## OTHER",
    ] {
        let page = ["An unfinished clause", title, "## AASB 12-compiled"];
        assert!(!running_section(&page, 1, None), "{title}");
    }
    let pages = [page(
        1,
        "1 Fabricated sentence. **A heading**\n\n2 Next.\n\n**A genuine heading**\n\nInterrupted text.\n3 Last.",
    )];
    let reading = [
        "1 Fabricated sentence.\nA heading\n2 Next.\nA genuine heading\nInterrupted text.\n3 Last."
            .to_owned(),
    ];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[0].text, "1 Fabricated sentence.");
    assert_eq!(entries[1].text, "2 Next.");
    assert_eq!(entries[1].candidate["needs_review"], true);
}

#[test]
fn adjacent_footer_fields_require_unfinished_prose_in_either_order() {
    for imprint in [
        "## AASB 99-compiled\n## APPENDIX B",
        "## AASB 99-compiled\n## APPENDIX B\nAuthorised Version 1",
    ] {
        let pages = [
            page(1, &format!("B31 An unfinished clause\n{imprint}")),
            page(2, "continues here.\nB32 Next."),
        ];
        assert_eq!(
            index(&pages, None)[0].text,
            "B31 An unfinished clause\ncontinues here."
        );
        let finished = [
            "A finished clause.",
            "## AASB 99-compiled",
            "## APPENDIX B",
            "Authorised Version 1",
        ];
        assert!(
            !running_section(&finished, 2, None),
            "do not infer a continuation from the standard number"
        );
    }
}

#[test]
fn a_prescribed_caption_is_not_a_heading_without_an_independent_line_break() {
    let body = "B1 The report must reproduce this exact caption. **Statement of cash flows**";
    let pages = [page(1, &format!("{body}\nB2 Another requirement."))];
    let reading = ["B1 The report must reproduce this exact caption. Statement of cash flows\nB2 Another requirement.".to_owned()];
    assert_eq!(index(&pages, None)[0].text, body);
    assert_eq!(index(&pages, Some(&reading))[0].text, body);
    assert!(
        !separate_title("Annual reports", "**Annual report**", None),
        "no partial match"
    );
    let repeated = [page(
        1,
        &format!(
            "{body}\nB2 Another requirement.\n## Statement of cash flows\nB3 Third requirement."
        ),
    )];
    let reading = ["B1 The report must reproduce this exact caption. Statement of cash\nflows\nB2 Another requirement.\nStatement of cash flows\nB3 Third requirement.".to_owned()];
    assert_eq!(index(&repeated, Some(&reading))[0].text, body);
    let heading = "**A longer heading** <u>continued on another line</u>";
    let pages = [page(1, &format!("1 First.\n{heading}\n2 Next."))];
    let reading = ["1 First.\nA longer heading\ncontinued on another line\n2 Next.".to_owned()];
    assert_eq!(index(&pages, Some(&reading))[0].text, "1 First.");
}

#[test]
fn prescribed_captions_after_a_colon_remain_in_the_paragraph() {
    for caption in [
        "**Prepared under *AASB 101***",
        "**Prepared under *Example rules* for** <u>each entity</u>",
        "*First category*",
    ] {
        let body = format!("B1 Each report must contain the following line verbatim:\n\n{caption}");
        let text = format!("{body}\nB2 Another requirement.");
        let reading = [text.replace('*', "").replace("<u>", "").replace("</u>", "")];
        let pages = [page(1, &text)];
        assert!(index(&pages, Some(&reading))[0].text.ends_with(caption));
        assert!(index(&pages, None)[0].text.ends_with(caption));
    }
}
