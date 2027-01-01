// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn a_table_must_not_swallow_numbered_clauses_without_note_references() {
    let start = "BC8 The opening starts in the table";
    let rest = "with this longer continuation on the following line.";
    let clauses = "1 An entity shall recognise each qualifying asset.\n2 An entity shall disclose each recognised asset.";
    let reading = [format!(
        "BC7 Prior.\nAnother\n{start}\n{rest}\n \n{clauses}"
    )];
    for marks in ["", "<sup>1</sup>", "<sup>2</sup>"] {
        let text = format!(
            "BC7 Prior.{marks}\n|{start}|Another|\n{rest}\n{clauses}\n## BASIS FOR CONCLUSIONS"
        );
        let found = index(&[page(1, &text)], Some(&reading));
        assert!(found.iter().any(|p| p.label == "1"));
        assert!(found.iter().any(|p| p.label == "2"));
    }
}

#[test]
fn a_table_cell_needs_six_words_and_no_existing_anchor() {
    let rest = "with enough words to confirm the continuation.";
    let notes = "Notes on tables and examples.";
    for (start, skip, anchor, restored) in [
        ("BC8 Five words open this", false, None, false),
        ("BC8 Six words open this sentence", true, None, false),
        (
            "BC8 Six words open this sentence",
            false,
            Some("BC7"),
            false,
        ),
        ("BC8 Six words open this sentence", false, None, true),
    ] {
        let text = format!(
            "BC7 Earlier.<sup>1</sup><sup>2</sup>\n|{start}|Heading|\n{rest}\n1 {notes} 2 More details.\n## BASIS FOR CONCLUSIONS"
        );
        let printed =
            format!("BC7 Earlier.\nHeading\n{start}\n{rest}\n \n1 {notes}\n2 More details.");
        let pages = [page(1, &text)];
        let mut lines = page_lines(&pages, None);
        lines[1].skip = skip;
        lines[1].anchor = anchor;
        restore_table_tail(&mut lines, &printed);
        assert_eq!(lines[1].anchor, if restored { Some("BC8") } else { anchor });
        assert_eq!(lines[1].text == start, restored);
    }
}

#[test]
fn a_paragraph_can_start_in_the_last_table_cell_above_displaced_notes() {
    let start = "BC8 These illustrative terms belong to the final paragraph";
    let rest = "that continues below the table into the next page.";
    let note = "See the separate examples in the complete guide.";
    let other = "This row belongs to the preceding table.";
    for (early, late) in [
        (
            "2 3 Book 8",
            format!("1 {note} Notes on tables. Other examples."),
        ),
        (
            "",
            format!("1 {note} 2 Notes on tables. 3 Book 8 Other examples."),
        ),
    ] {
        let text = format!(
            "BC7 Earlier.<sup>1</sup><sup>2</sup><sup>3</sup>\n|{start}|Table heading|\n{early}\n{other}\n{rest}\n{late}\n## BASIS FOR CONCLUSIONS"
        );
        let printed = format!(
            "BC7 Earlier.\nTable heading\n{other}\n{start}\n{rest}\n \n1 {note}\n2 Notes on tables.\n3 Book 8 Other examples."
        );
        let pages = [page(1, &text), page(2, "BC9 Next.")];
        let found = index(&pages, Some(&[printed.clone(), "BC9 Next.".into()]));
        assert_eq!(found[1].label, "BC8");
        assert_eq!(found[1].text, format!("{start}\n{rest}"));
        assert_eq!(found[1].candidate["needs_review"], true);
        assert_eq!(found[1].candidate["fragments"][0]["start_column"], 2);
        assert_eq!(found[1].candidate["fragments"][1]["start_line"], 5);
        assert_eq!(found[2].label, "BC9");
        for missing in [
            other,
            rest,
            "Book 8",
            "Notes on tables.",
            "illustrative",
            "Table heading",
        ] {
            let reading = [printed.replace(missing, ""), "BC9 Next.".into()];
            let spans = index(&pages, Some(&reading));
            assert!(spans.iter().all(|p| p.label != "BC8"), "{missing}");
        }
    }
}

#[test]
fn a_reversed_note_needs_a_unique_tail_outside_the_printed_body() {
    let title = "2015 The improved standard for annual statements";
    let tail = ", paragraph BC210-BC212";
    let gap = " ".repeat(59);
    let text = format!("BC8 Earlier.\n{tail}\n# BASIS FOR CONCLUSIONS\n*{title}*");
    let pages = [page(1, &text)];
    let printed = format!("BC8 Earlier.\n{gap}\n11 {title}{tail}");
    assert_eq!(
        index(&pages, Some(std::slice::from_ref(&printed)))[0].text,
        "BC8 Earlier."
    );
    let repeated = [format!("{tail}\n{printed}")];
    assert!(index(&pages, Some(&repeated))[0].text.contains(tail));
    let prefix_repeated = [format!("{title}\n{printed}")];
    assert!(index(&pages, Some(&prefix_repeated))[0].text.contains(tail));
    let duplicate = [page(1, &format!("BC8 Earlier.\n{tail}\n{tail}\n*{title}*"))];
    assert!(index(&duplicate, Some(&[printed]))[0].text.contains(tail));
}

#[test]
fn a_sequence_of_footnotes_can_include_its_own_number_in_the_body() {
    let note = "The words in note 1 include a number.";
    let next = "Other words in the last note.";
    let gap = " ".repeat(59);
    let reading = [format!(
        "8 Earlier.\n{gap}\n1  {note}\n2  {next}\nAuthorised Version 8"
    )];
    for text in [
        format!("{note} {next}"),
        format!("1 {note} 2 {next}"),
        format!("{note}\n2 {next}"),
        format!("1 {note}\n2 {next}\n## Closing section"),
    ] {
        let pages = [page(1, &format!("8 Earlier.\n{text}"))];
        let found = index(&pages, Some(&reading));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, "8 Earlier.");
    }
    let pages = [page(1, &format!("1 {note}\n2 {next}"))];
    assert!(index(&pages, Some(&reading)).is_empty());
    assert!(!ruled_note_matches(
        "4294967295",
        note,
        &["0 Other."],
        "partial"
    ));
    assert!(index(&[page(1, "# Section")], Some(&reading)).is_empty());
    let text = format!("8 Earlier. 1 {note}");
    let no_rule = [format!("8 Earlier.\n{gap}x\n1 {note}")];
    assert_eq!(index(&[page(1, &text)], Some(&no_rule))[0].text, text);
}

#[test]
fn an_amended_sentence_may_end_before_an_italic_title() {
    let pages = [page(1, "B62A <u>Final words.</u> *Insurance*\nB63 Next.")];
    let reading = ["B62A Final words.\nInsurance\nB63 Next.".to_owned()];
    let found = index(&pages, Some(&reading));
    assert_eq!(found[0].text, "B62A <u>Final words.</u>");
    assert_eq!(found[1].text, "B63 Next.");
    assert!(!nested_title("<u>Start</u> **new sentence.**"));
    assert!(!nested_title("<u>Start</u> **new line"));
    assert!(!nested_title("<u>start</u> **new line**"));
    assert!(!nested_title("<u>Start</u> **New line**"));
}

#[test]
fn consecutive_underlined_insertions_can_share_a_line() {
    let text = "<u>7A Earlier.</u> <u>7B Later.</u>\n8 Next.";
    let reading = ["7A Earlier.\n7B Later.\n8 Next.".to_owned()];
    let pages = [page(1, &format!("7 Original.\n{text}"))];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[1].text, "<u>7A Earlier.</u>");
    assert_eq!(entries[2].text, "<u>7B Later.</u>");
}

#[test]
fn a_moved_margin_label_needs_the_same_next_sentence() {
    let next = "BC7 The next six words start this sentence.";
    let title = "**Opening *A new guide***";
    let pages = [page(1, &format!("BC6 Earlier.\n{title}\n{next}"))];
    let reading = [
        "BC6 Earlier.\nOpening A new guide\nThe next six words start this sentence. BC7".to_owned(),
    ];
    assert_eq!(index(&pages, Some(&reading))[0].text, "BC6 Earlier.");
    assert!(!printed_successor(
        "A reference at the very end of BC7",
        next
    ));
    assert!(!printed_successor("An unrelated endingBC7", next));
    assert!(!printed_successor("A short example BC7", "BC7 Short."));
    assert_eq!(label_at("# <u>5.5 Scope</u>"), None);
}

#[test]
fn a_new_amended_standard_can_restart_a_detached_series() {
    let pages = [page(
        1,
        "Aus5.1 Previous.\n# Amendments to AASB 9999\n# Scope\nThe next six words start this sentence.\n4 Another example.",
    )];
    let reading = ["Aus5.1 Previous.\nAmendments to AASB 9999\nScope\n3 The next six words start this sentence.\n4 Another example.".to_owned()];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[1].label, "3");
    assert_eq!(entries[1].text, "The next six words start this sentence.");
    assert!(entries[1].candidate["needs_review"].as_bool().unwrap());
}

#[test]
fn mixed_titles_need_the_printed_successor() {
    for (marked, text) in [
        (
            "<u>Amended title</u> **with another line**",
            "Amended title\nwith another line",
        ),
        (
            "**Issue of *An example publication***",
            "Issue of An example publication",
        ),
        (
            "**Options using *A guide* as** <u>the basis?</u>",
            "Options using A guide as\nthe basis?",
        ),
    ] {
        let pages = [page(1, &format!("BC1 Finished.\n{marked}\nBC2 Next."))];
        let reading = [format!("BC1 Finished.\n{text}\nBC2 Next.")];
        assert_eq!(index(&pages, Some(&reading))[0].text, "BC1 Finished.");
        assert!(!separate_title(&reading[0], marked, Some("BC3")));
    }
    assert!(!nested_title("**Plain ordinary wording.**"));
    assert!(!nested_title("**Keep *the title* in this sentence.**"));
    assert!(!nested_title("**Issue of *A guide*** <u>unclosed"));
    assert!(!nested_title("**Issue of *A guide*** missing start</u>"));
}

#[test]
fn a_repeated_title_needs_its_own_line_and_the_same_unique_successor() {
    let pages = [page(
        1,
        "1 Finished. **Annual totals**\n2 Annual totals include grants.\n\n*Other income*\n3 Other income is separate.",
    )];
    let reading = ["1 Finished.\nAnnual totals\n\n2 Annual totals include grants.\nOther income\n3 Other income is separate.".to_owned()];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[0].text, "1 Finished.");
    assert_eq!(entries[1].text, "2 Annual totals include grants.");
    let pages = [page(
        1,
        "## Annual totals\nB1 Earlier.\nB2 Finished. **Annual totals**\nB3 Later.",
    )];
    let reading = ["Annual totals\nB1 Earlier.\nB2 Finished.\nAnnual totals\nB3 Later.".to_owned()];
    assert_eq!(index(&pages, Some(&reading))[1].text, "B2 Finished.");
    assert!(!separate_title(
        "Annual totals\n2 Annual totals here.\n2 Duplicate.",
        "**Annual totals**",
        Some("2")
    ));
    assert!(separate_title(
        "Non-\nfinancial   assets\n3 New.",
        "**Non-financial assets**",
        None
    ));
    assert!(!separate_title(
        "Non\nfinancial assets",
        "**Nonfinancial assets**",
        None
    ));
}

#[test]
fn italic_titles_and_unplaced_column_numbers_stay_out_of_the_text() {
    let pages = [
        page(1, "B41 Earlier paragraph."),
        page(
            2,
            "B42\nB43\nB44\nB45\nA fabricated earlier paragraph starts right here. *New section* ‘Quoted text’ starts the next fabricated paragraph.\n*Another heading*\nA third fabricated paragraph is here.",
        ),
    ];
    let reading = [String::new(), "B42 A fabricated earlier paragraph starts right here.\nNew section\nB43 ‘Quoted text’ starts the next fabricated paragraph.\nAnother heading\nB44 A third fabricated paragraph is here.".to_owned()];
    let entries = index(&pages, Some(&reading));
    assert_eq!(entries[0].text, "B41 Earlier paragraph.");
    assert_eq!(
        entries[1].text,
        "A fabricated earlier paragraph starts right here."
    );
    assert_eq!(
        entries[2].text,
        "‘Quoted text’ starts the next fabricated paragraph."
    );
    assert_eq!(entries[3].label, "B44");
}

#[test]
fn successive_lettered_examples_restart_only_on_two_reader_labels() {
    let first = page(
        1,
        "1 Earlier. 2 The first example contains these words here.",
    );
    let second = page(
        2,
        "# C Example\nA following example starts right here. The second example contains these words here.",
    );
    let readings = [
        "1 Earlier.\n2 The first example contains these words here.".to_owned(),
        "1 A following example starts right here.\n2 The second example contains these words here."
            .to_owned(),
    ];
    let mut pages = [first, second];
    let entries = index(&pages, Some(&readings));
    assert_eq!(
        entries
            .iter()
            .map(|e| (e.pdf_page, e.label.as_str()))
            .collect::<Vec<_>>(),
        [(1, "1"), (1, "2"), (2, "1"), (2, "2")]
    );
    assert_eq!(entries[2].candidate["needs_review"], true);
    for heading in ["# Chapter Example", "# c Example"] {
        pages[1] = page(
            2,
            &format!(
                "{heading}\nA following example starts right here. The second example contains these words here."
            ),
        );
        assert_eq!(index(&pages, Some(&readings)).len(), 2);
    }
}

#[test]
fn quoted_sentence_endings_and_deleted_international_text_remain_boundaries() {
    let lines = ["The source says “First.” A second passage begins here."];
    let starts = paragraph_starts(&lines);
    assert_eq!(starts.len(), 2);
    assert_eq!(&lines[0][starts[1].1..], "A second passage begins here.");
    assert!(deleted_heading("aasb 1 deleted ifrs 1 text"));
    assert!(!deleted_heading("aasb 1 original text"));
}

#[test]
fn shared_openings_separate_at_a_change_in_the_underlined_text() {
    let common =
        "An entity that first applies the new requirements in the current reporting period";
    let first = format!(
        "{common} before adopting the standard shall apply the old provisions to all eligible assets."
    );
    let next = format!(
        "{common} after adopting the standard shall apply the new provisions to all eligible assets."
    );
    let marked = |s: &str| {
        format!(
            "<u>{}</u>",
            s.replace("the standard", "the</u> <u>standard")
        )
    };
    let raw = format!(
        "<u>7.2.37</u>\n<u>7.2.38</u>\n{}\n{}",
        marked(&first),
        marked(&next)
    );
    let reading = [format!("7.2.37 {first}\n7.2.38 {next}")];
    let spans = index(&[page(1, &raw)], Some(&reading));
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].text, marked(&first));
    assert_eq!(spans[1].text, marked(&next));
}

#[test]
fn a_detached_underlined_number_starts_at_its_original_tag() {
    let body = "An entity shall disclose its material accounting policies.";
    let raw = format!("<u>27G</u>\n27F Prior requirement. <u>{body}</u>\n27H Next.");
    let spans = index(
        &[page(1, &raw)],
        Some(&[format!("27F Prior requirement.\n27G {body}\n27H Next.")]),
    );
    assert_eq!(spans[0].text, "27F Prior requirement.");
    assert_eq!(spans[1].label, "27G");
    assert_eq!(spans[1].text, format!("<u>{body}</u>"));
}

#[test]
fn only_a_unique_longer_opening_breaks_a_tie() {
    let common = "This fabricated example includes enough repeated words for both paragraphs to begin with the same wording";
    let a = format!("{common} before they give the first set of distinct details.");
    let b = format!("{common} before they give the second set of distinct details.");
    let texts = [a.as_str(), b.as_str()];
    let starts = paragraph_starts(&texts);
    assert_eq!(unique_opening(&texts, &starts, &[&b], 0, 0), Some((1, 0)));
    let split = b.replace("paragraphs", "para graphs");
    assert_eq!(
        unique_opening(&texts, &starts, &[&split], 0, 0),
        Some((1, 0))
    );
    let duplicate = [a.as_str(), a.as_str()];
    assert_eq!(
        unique_opening(&duplicate, &paragraph_starts(&duplicate), &[&a], 0, 0),
        None
    );
    let short = [
        "This fabricated example includes enough repeated words",
        "2 Another label and the rest.",
    ];
    assert_eq!(unique_opening(&texts, &starts, &short, 0, 0), None);
}

#[test]
fn a_split_word_cannot_break_an_otherwise_identical_tie() {
    for repeats in [0, 1, 3, 6] {
        let shared = "Shared words appear before the account calculation ".repeat(repeats)
            + "reviewed under the";
        let a = format!("{shared} Ultra sound final condition applies.");
        let b = format!("{shared} Ultrasound final condition applies.");
        let lines = [a.as_str(), b.as_str()];
        let starts = paragraph_starts(&lines);
        for reading in lines {
            assert_eq!(unique_opening(&lines, &starts, &[reading], 0, 0), None);
        }
    }
}

#[test]
fn a_short_match_cannot_authorise_a_different_split_opening() {
    let a = "A fabricated finan cial statement contains unrelated instructions for the next reporting period.";
    let b = "A fabricated financial statement contains specific disclosures for the following reporting period.";
    let reader = "B1 A fabricated finan cial statement contains specific disclosures for the following reporting period.";
    let lines = [a, b];
    assert_eq!(
        unique_opening(&lines, &paragraph_starts(&lines), &[reader], 0, 2),
        None
    );
    let marked = ["B1", a, b];
    assert_eq!(
        unique_opening(&marked, &paragraph_starts(&marked), &[reader], 0, 2),
        Some((2, 0))
    );
}

#[test]
fn detached_labels_can_share_the_first_twenty_seven_words() {
    let common = "Shared text before the opening citation ".repeat(4) + "refers to section";
    let ending = " after the printed date".repeat(6);
    let a = format!("{common} 7{ending}.");
    let b = format!("{common} 19{ending}.");
    let lines = ["C4B", "C4C", &a, &b];
    let starts = paragraph_starts(&lines);
    let reading = [format!("C4B {a}"), format!("C4C {b}")];
    let text = [reading[0].as_str(), reading[1].as_str()];
    assert_eq!(unique_opening(&lines, &starts, &text, 0, 3), Some((2, 0)));
    assert_eq!(unique_opening(&lines, &starts, &text, 1, 3), Some((3, 0)));
    let split = format!("C4C {}", b.replacen("opening", "open ing", 1));
    assert_eq!(
        unique_opening(&lines, &starts, &[&split], 0, 3),
        Some((3, 0))
    );
    let no_label = ["C4B", "C4D", &a, &b];
    assert_eq!(unique_opening(&no_label, &starts, &[&split], 0, 3), None);
    let same = ["C4B", "C4C", &a, &a];
    assert_eq!(
        unique_opening(&same, &paragraph_starts(&same), &text, 0, 3),
        None
    );
}
