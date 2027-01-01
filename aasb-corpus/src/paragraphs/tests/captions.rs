// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn an_introduced_currency_table_stops_at_its_total_and_requires_review() {
    let first = "IE9 The figures are:\n\n*Carrying amounts*";
    let table = "## CU CU\n\n## A 300\n\n## B 900 1,000\n\n## Total <u>1,200 1,000</u>";
    let pages = [page(
        1,
        &format!("{first}\n\n{table}\n\n## Next example\nIE10 Later."),
    )];
    let result = index(&pages, None);
    assert_eq!(result[0].text, format!("{first}\n\n{table}"));
    assert_eq!(result[0].candidate["needs_review"], true);
    assert_eq!(result[1].text, "IE10 Later.");
    let plain = "IE9 The figures are:";
    let pages = [page(1, &format!("{plain}\n{table}\nIE10 Later."))];
    assert_eq!(index(&pages, None)[0].text, format!("{plain}\n{table}"));
    for extra in [
        "## CU CU\n## Assets 30",
        "## CU CU\n## Policy\n## Total 30 10",
        "## Example 20\n## Total 30 10",
        "## CU CU\n## Total return",
        "## CU Notes\n## A 20\n## Total 20",
        "## CU CU\n## Total 20",
        "## CU CU\n## A Note2\n## Total 20",
        "## CU CU\n## A 25,\n## Total 25",
    ] {
        let pages = [page(1, &format!("{first}\n{extra}\nIE10 Later."))];
        assert_eq!(index(&pages, None)[0].text, first);
    }
    let lead = "IE9 Unrelated sentence.";
    let pages = [page(1, &format!("{lead}\n{table}\nIE10 Later."))];
    assert_eq!(index(&pages, None)[0].text, lead);
    let pages = [
        page(1, &format!("{first}\n## CU CU\n## A 20")),
        page(2, "## Total 20\nIE10 Later."),
    ];
    let interrupted = index(&pages, None);
    assert_eq!(interrupted[0].text, first);
    assert_eq!(interrupted[0].candidate["needs_review"], true);
}

#[test]
fn a_dangling_introduction_requires_review() {
    let pages = [page(
        1,
        "BC4 The following diagram shows the outcomes:\nBC5 Later.",
    )];
    let result = lookup(&pages, "BC4").unwrap();
    assert_eq!(result["status"], "needs_review");
    assert!(
        result["candidates"][0]["review_reasons"][0]
            .as_str()
            .unwrap()
            .contains("diagram")
    );
    let complete = [page(1, "BC4 The figures are:\n(a) five.\nBC5 Later.")];
    assert_eq!(lookup(&complete, "BC4").unwrap()["status"], "found");
}

#[test]
fn diagram_branches_are_searchable_but_require_the_printed_layout() {
    for lead in [
        "The following flowchart",
        "The following\nflowchart",
        "The following flow\tchart",
        "The diagram  below",
        "The following flow chart",
        "The following diagram",
        "The diagram below",
    ] {
        let text = format!("BC4 {lead} shows the choices.\nApprove?\nYes No");
        let pages = [page(1, &format!("{text}\nBC5 Later."))];
        let result = index(&pages, None);
        assert_eq!(result[0].text, text);
        assert_eq!(result[0].candidate["needs_review"], true);
        assert!(
            result[0].candidate["review_reasons"][0]
                .as_str()
                .unwrap()
                .contains("printed layout")
        );
    }
    let pages = [page(
        1,
        "BC4 The previous diagram shows both choices.\nBC5 Later.",
    )];
    assert_eq!(lookup(&pages, "BC4").unwrap()["status"], "found");
}

#[test]
fn a_list_lead_does_not_turn_running_text_into_a_caption() {
    let pages = [page(
        1,
        "B1 The amounts are:\n**BASIS FOR CONCLUSIONS** <u>EXAMPLE</u>\nB2 Later.",
    )];
    let reading = ["B1 The amounts are:\nBASIS FOR CONCLUSIONS\nEXAMPLE\nB2 Later.".to_owned()];
    assert_eq!(index(&pages, Some(&reading))[0].text, "B1 The amounts are:");
    for imprint in [
        "**BASIS FOR CONCLUSIONS**",
        "**AASB 99 BASIS FOR CONCLUSIONS**",
        "**13**",
    ] {
        let pages = [page(
            1,
            &format!("B1 The amounts are:\n{imprint}\nB2 Later."),
        )];
        assert_eq!(index(&pages, None)[0].text, "B1 The amounts are:");
    }
}

#[test]
fn a_label_after_a_reference_needs_a_matching_printed_start() {
    let start = "4 Café example. [Based on paragraph 8]";
    let next = "4A Another example with six words appears here.";
    let text = format!("{start} {next}");
    let pages = [page(1, &text)];
    let reading = [format!("{start}\n{next}")];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].text, start);
    assert_eq!(entries[1].text, next);
    assert_eq!(index(&pages, None)[0].text, text);
    let off = [format!(
        "{start}\n4A A different example with six words here."
    )];
    assert_eq!(index(&pages, Some(&off))[0].text, text);
    let unrelated = [page(1, &format!("2 Example. [Reference] {next}"))];
    assert_eq!(index(&unrelated, Some(&reading)).len(), 1);
}

#[test]
fn a_split_word_cannot_absorb_the_next_label_or_join_numbers() {
    let text = "28 Because reporting requirements apply from 2029 onward.";
    for printed in [
        "28 Because reporting requirements apply from 20\n29 A separate requirement.",
        "28 Because reporting requirements apply from 20 29 onward.",
    ] {
        let line = format!("27 Earlier. [Reference] {text}");
        assert_eq!(
            following(&line, "27", &HashMap::new(), Some(printed), &[]),
            None
        );
    }
}

#[test]
fn a_split_word_must_match_at_the_printed_opening_after_a_reference() {
    let first = "27 Earlier statement. [Reference 1]";
    let second =
        "28 Because paragraph 12 requires comparative amounts, provide both. [Reference 2]";
    let third = "29 Present each item with equal prominence.";
    let text = format!("{first} {second} {third}");
    let pages = [page(1, &text)];
    let printed = second.replace("paragraph", "par agraph");
    let reading = [format!("{first}\n{printed}\n{third}")];
    assert!(!confirms_start(&reading[0], "28", second));
    let found = index(&pages, Some(&reading));
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].text, first);
    assert_eq!(found[1].text, second);
    assert_eq!(found[2].text, third);
    for other in [
        printed.replace("requires", "re quires"),
        printed.replace("par agraph", "par\nagraph"),
        printed.replace("Because", "Also Because"),
        printed.replace("par agraph", "par unrelated agraph"),
        printed.replace("12 requires", "12requires"),
        printed.replace("amounts", "amountsX"),
        format!("{printed}\n{printed}"),
    ] {
        let reading = [format!("{first}\n{other}\n{third}")];
        assert_eq!(index(&pages, Some(&reading))[0].text, text, "{other}");
    }
}

#[test]
fn underlined_amendments_and_reference_headings_keep_their_boundaries() {
    let text = "1 Finished.\n<u>Timing (paragraph 1(a)) or</u> <u>scope (paragraph 1(b))</u>\n<u>1A New text.</u>\n2 Done. <u>Scope (paragraph 2(a))</u>\n<u>2A More.</u>";
    let pages = [page(1, text)];
    let reading = ["1 Finished.\nTiming (paragraph 1(a)) or\nscope (paragraph 1(b))\n1A New text.\n2 Done.\nScope (paragraph 2(a))\n2A More.".to_owned()];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[0].text, "1 Finished.");
    assert_eq!(entries[1].text, "<u>1A New text.</u>");
    assert_eq!(entries[2].text, "2 Done.");
    assert_eq!(entries[3].text, "<u>2A More.</u>");
    assert!(!marked_title("<u>in the table (paragraph 2)</u>"));
    assert!(!marked_title("<u>Amounts in the table</u>"));
    assert!(!marked_title("<u>See also (paragraph 2).</u>"));
}

#[test]
fn wrapped_titles_need_balanced_emphasis_on_the_same_page() {
    for title in [
        "**Opening words**",
        "**Opening words",
        "Opening words**",
        "**A *closed* sentence.**",
        "**Title; and**\n**lower case**",
        "**Issue of A**\n**guide for readers",
        "**Issue of A**\nguide for readers**",
        "**Issue of A**\n**guide for readers.**",
    ] {
        let text = format!("BC1 Earlier.\n{title}\n# Part two");
        let plain = title.replace('*', "");
        let pages = [page(1, &text)];
        let mut lines = page_lines(&pages, None);
        let (last, prior) = lines.split_last_mut().unwrap();
        wrapped_heading(prior, last, &format!("{plain}\nPart two"));
        assert_eq!(prior[1].text, title.lines().next().unwrap());
        assert!(!prior.last().unwrap().skip);
    }
    let start = "BC1 Earlier.\n**Issue of *A Guide***";
    let pages = [page(1, start), page(2, "# Part two")];
    let mut lines = page_lines(&pages, None);
    let (last, prior) = lines.split_last_mut().unwrap();
    wrapped_heading(prior, last, "Issue of A Guide\nPart two");
    assert_eq!(prior[1].text, "**Issue of *A Guide***");
}

#[test]
fn wrapped_titles_need_the_whole_heading_in_both_readings() {
    for title in [
        "**Issue of *A Guide***\n# <u>Part one</u>",
        "**Issue of A**\n\n**guide for readers**\n# Part one",
    ] {
        let text = format!("BC1 Finished.\n{title}\nBC2 Next.");
        let plain = title
            .replace(['*', '#'], "")
            .replace("<u>", "")
            .replace("</u>", "");
        let reading = [format!("BC1 Finished.\n{plain}\nBC2 Next.")];
        let entries = index(&[page(1, &text)], Some(&reading));
        assert_eq!(entries[0].text, "BC1 Finished.");
    }
    let text = "BC1 Finished. **A *Non-profit guide***\n# Part two\nBC2 Next.";
    let pages = [page(1, text)];
    let reading = ["BC1 Finished.\nA Non -profit guide\nPart two\nBC2 Next.".to_owned()];
    assert_eq!(index(&pages, Some(&reading))[0].text, "BC1 Finished.");
    let changed = ["BC1 Finished.\nA Non-profit guide\nDifferent words\nBC2 Next.".to_owned()];
    assert!(index(&pages, Some(&changed))[0].text.contains("guide"));
    let text = "1 Use this caption:\n**Example *Publication***\n# Part one\n2 Next.";
    let reading = ["1 Use this caption:\nExample Publication\nPart one\n2 Next.".to_owned()];
    assert!(
        index(&[page(1, text)], Some(&reading))[0]
            .text
            .contains("Publication")
    );
}

#[test]
fn a_bold_sentence_can_continue_after_a_page_break() {
    let first = "**28 Complete.** **However, a half-yearly report includes the**";
    let pages = [
        page(1, first),
        page(2, "## remaining information.\n29 Next."),
    ];
    let reading = [
        "28 Complete.\nHowever, a half -yearly report includes the".to_owned(),
        "remaining information.\n29 Next.".to_owned(),
    ];
    let entries = index(&pages, Some(&reading));
    assert_eq!(
        entries[0].text,
        format!("{first}\n## remaining information.")
    );
}

#[test]
fn a_lower_case_heading_tail_on_the_same_page_still_marks_a_break() {
    let title = "**A longer title about the effect of the first application of a rule on a reporting entity’s statements of financial**";
    let pages = [page(
        1,
        &format!("26 Finished.\n{title}\n**position**\n27 Next."),
    )];
    let reading = [pages[0].text.replace('*', "")];
    assert_eq!(index(&pages, Some(&reading))[0].text, "26 Finished.");
}

#[test]
fn a_shared_opening_does_not_make_a_continuation_a_note() {
    let clause = "The entity shall recognise an asset under these conditions.";
    let note = "The entity shall recognise an asset only in this example.";
    let text = format!("8 Earlier.\n{clause}");
    let gap = " ".repeat(59);
    let reading = [format!("{text}\n{gap}\n1 {note}")];
    let found = index(&[page(1, &text)], Some(&reading));
    assert_eq!(found[0].text, text);
    let wrapped = [format!(
        "8 Earlier.\n{gap}\n1 The entity shall recognise an asset\nunder these conditions."
    )];
    assert_eq!(
        index(&[page(1, &text)], Some(&wrapped))[0].text,
        "8 Earlier."
    );
    let repeated = [format!("{text}\n{gap}\n1 {clause}")];
    assert_eq!(index(&[page(1, &text)], Some(&repeated))[0].text, text);
}

#[test]
fn wrapped_headings_cannot_consume_their_own_anchor() {
    let start = "**BC1 Using *Example book* as a guide**";
    let continuation = "then apply the additional restrictions";
    let text = format!("{start}\n# {continuation}\nBC2 Later.");
    let reading = [format!(
        "BC1 Using Example book as a guide\n{continuation}\nBC2 Later."
    )];
    let found = index(&[page(1, &text)], Some(&reading));
    assert_eq!(found[0].label, "BC1");
    assert!(found[0].text.starts_with(start));
    assert!(
        found[0].candidate["fragments"]
            .as_array()
            .is_some_and(|parts| !parts.is_empty())
    );
}

#[test]
fn every_omission_marker_can_separate_two_inline_paragraphs() {
    for marker in OMISSIONS.into_iter().chain(["[Deleted in this edition]"]) {
        let text = format!("1 Finished. 2 {marker} 3 Later.");
        let found = index(&[page(1, &text)], None);
        assert_eq!(found.len(), 3, "{marker}");
        assert_eq!(found[0].text, "1 Finished.");
        assert_eq!(found[1].text, format!("2 {marker}"));
        assert_eq!(found[2].text, "3 Later.");
        assert_eq!(table_label(&format!("|2|{marker}|")), Some(("2", true)));
    }
}

#[test]
fn a_footnote_rule_needs_a_number_and_the_same_opening_at_the_page_foot() {
    let note = "A separate note has its own words.";
    let reading = [format!("8 Earlier.\n{}\n1 {note}", " ".repeat(59))];
    for end in [
        format!(" 1 {note}"),
        format!("\n1 {note}"),
        format!("\n{note}"),
    ] {
        let pages = [page(1, &format!("8 Earlier.{end}"))];
        let found = index(&pages, Some(&reading));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "8 Earlier.");
    }
    let text = format!("8 Earlier. 1 {note}");
    let pages = [page(1, &text)];
    for row in [
        format!("{}\n1 {note}", " ".repeat(31)),
        format!("{}\n1", " ".repeat(59)),
        format!("{}\n1 Short.", " ".repeat(59)),
        format!("{}\n1A {note}", " ".repeat(59)),
        format!("{}\n1 A different note has its own words.", " ".repeat(59)),
    ] {
        assert_eq!(index(&pages, Some(&[row]))[0].text, text);
    }
    let pages = [page(1, &format!("{text}\n9 Next."))];
    assert_eq!(index(&pages, Some(&reading))[0].text, text);
}

#[test]
fn repeated_link_targets_are_ignored_only_when_the_url_is_already_printed() {
    let url = "https://example.org/entry";
    assert_eq!(
        note_words(&format!("A [{url}]({url}) and [{url}]({url}) link.")),
        note_words(&format!("A {url} and {url} link."))
    );
    assert_ne!(note_words(&format!("[Title]({url})")), note_words("Title"));
    assert_eq!(note_words("[word](word)"), "wordword");
}

#[test]
fn incomplete_table_rows_and_duplicate_continuations_stay_intact() {
    let start = "BC8 The opening starts in the table";
    let rest = "with this longer continuation on the following line.";
    let notes = "1 These words describe the first note.\n2 These words describe the next note.";
    let reading = [format!("BC7 Prior.\nAnother\n{start}\n{rest}\n \n{notes}")];
    for cell in [
        format!("|{start}"),
        "|BC8 Short.|Another|".into(),
        format!("|{start}|Another|"),
    ] {
        let pages = [page(
            1,
            &format!("BC7 Prior.<sup>1</sup><sup>2</sup>\n{cell}\n{rest}\n{rest}\n{notes}"),
        )];
        let found = index(&pages, Some(&reading));
        assert!(found[0].text.contains(&cell));
        assert_eq!(found[0].text.matches(rest).count(), 2);
    }
}

#[test]
fn diagram_labels_need_a_complete_sentence_and_adjacent_successor() {
    for (end, caption, next) in [
        ("", "X", "IE2"),
        (".", "X", "IE3"),
        (".", "X Y Z", "IE2"),
        (".", "Entity a", "IE2"),
    ] {
        let first = format!("IE1 First sentence{end}");
        let text = format!("{first}\n{caption}\n## Entities\n{next} Later.");
        let reader = [format!("{first}\n{next} Later.\nEntities\n{caption}")];
        assert!(
            index(&[page(1, &text)], Some(&reader))[0]
                .text
                .ends_with(caption)
        );
    }
    let pages = [page(1, "IE1 First.\nX\n## Entities")];
    let other = page(2, "Other.");
    for detached in 0..=3 {
        let mut lines = page_lines(&pages, None);
        if detached == 3 {
            lines[1].anchor = Some("X");
        } else {
            lines[detached].page = &other;
        }
        let (prior, rest) = lines.split_at_mut(2);
        trim_diagram_label(
            prior,
            &rest[0],
            "IE1 First.\nIE2 Later.\nEntities\nX",
            Some("IE2 Later."),
        );
        assert!(!prior[1].skip);
    }
}

#[test]
fn diagram_labels_move_after_the_successor_in_the_independent_reading() {
    let first = "IE1 X owns an interest in Entity A and Entity B.";
    let next = "IE2 Further details.";
    for caption in ["X", "X Y", "Entity A"] {
        let text = format!("{first}\n\n{caption}\n\n## Entity A Entity B\n\n{next}");
        let pages = [page(1, &text)];
        let diagram = "X\nEntity A Entity B\nY\nEntity A";
        let reading = [format!("{first}\n \n{next}\n \n{diagram}")];
        assert_eq!(index(&pages, Some(&reading))[0].text, first);
        let split = [format!("{first}\n{next}\nX\nEntity A\n \nEntity B\nY")];
        assert_eq!(index(&pages, Some(&split))[0].text, first);
        for other in [
            format!("{first}\n{next}\nX\nEntity A\nCompany C\nEntity B\nY"),
            format!("{first}\n{caption}\n{next}\n{diagram}"),
            format!("{first}\n{next}\nUnrelated heading"),
            format!("{first}\n{next}\nEntity C reports A\nEntity D reports B"),
            format!("{first}\n{next}\nX Y are separate\nEntity A Entity B"),
            format!("{first}\nIE3 Further details.\n{diagram}"),
        ] {
            assert!(index(&pages, Some(&[other]))[0].text.ends_with(caption));
        }
    }
}
