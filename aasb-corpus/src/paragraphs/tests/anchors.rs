// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn second_reader_words_must_appear_contiguously_on_the_page() {
    let fragment = "**35** A fabricated requirement applies.";
    assert!(contiguous(
        fragment,
        "Header\n35 A fabri cated require-\nment\napplies. 36"
    ));
    assert!(!contiguous(fragment, "35 A fabricated requirement."));
    assert!(!contiguous(
        fragment,
        "35 A requirement applies fabricated."
    ));
    assert!(!contiguous(
        fragment,
        "35 a fabricated requirement applies."
    ));
    // No match inside longer words, across skipped words or across joined words.
    assert!(!contiguous("one cat", "stone category"));
    assert!(!contiguous("alpha beta", "alpha unrelated beta"));
    assert!(!contiguous(
        "fabricated re-\nquirement",
        "fabricated requirement"
    ));
    assert!(!contiguous("--", "-- text"));
}

#[test]
fn found_paragraphs_need_an_independent_reading_of_their_pages() {
    let pages = [page(
        1,
        "35 A fabricated requirement.\n36 Next requirement.",
    )];
    let checked = |reading: Option<&(String, Vec<String>)>| {
        let mut result = lookup(&pages, "35").unwrap();
        assert_eq!(result["status"], "found");
        confirm(&mut result, reading).unwrap();
        result
    };
    let reader = |text: &str| ("fabricated 1".to_owned(), vec![text.to_owned()]);
    let confirmed = checked(Some(&reader("35 A fabricated requirement. 36 Next")));
    assert_eq!(confirmed["status"], "found");
    assert_eq!(confirmed["second_reader"]["status"], "confirmed");
    assert_eq!(confirmed["second_reader"]["reader"], "fabricated 1");
    let mismatch = checked(Some(&reader("35 A requirement. 36 Next")));
    assert_eq!(mismatch["status"], "needs_review");
    assert_eq!(mismatch["second_reader"]["status"], "mismatch");
    assert_eq!(mismatch["second_reader"]["unconfirmed_pages"], json!([1]));
    assert_eq!(mismatch["candidates"][0]["needs_review"], true);
    let missing_page = checked(Some(&("fabricated 1".to_owned(), vec![])));
    assert_eq!(missing_page["status"], "needs_review");
    let unavailable = checked(None);
    assert_eq!(unavailable["status"], "found_unconfirmed");
    assert_eq!(unavailable["second_reader"]["status"], "unavailable");
    let repeated = [pages[0].text.as_str(), "35 Again.\n36 Next."];
    let repeated: Vec<_> = (1..).zip(repeated).map(|(n, t)| page(n, t)).collect();
    let mut ambiguous = lookup(&repeated, "35").unwrap();
    confirm(&mut ambiguous, None).unwrap();
    assert_eq!(ambiguous["status"], "ambiguous");
    assert_eq!(ambiguous["second_reader"]["status"], "not_checked");
}

#[test]
fn malformed_found_results_cannot_be_confirmed() {
    let mut found = lookup(&[page(1, "35 A fabricated requirement.\n36 Next.")], "35").unwrap();
    // A second valid fragment ensures a malformed one cannot simply be skipped.
    let valid = found["candidates"][0]["fragments"][0].clone();
    found["candidates"][0]["fragments"]
        .as_array_mut()
        .unwrap()
        .push(valid);
    let reading = (
        "fabricated 1".to_owned(),
        vec!["35 A fabricated requirement.".to_owned()],
    );
    let fragment = "/candidates/0/fragments/0";
    let mutations: [(&str, Value); 4] = [
        ("/candidates/0/fragments", json!([])),
        ("/candidates/0/fragments", Value::Null),
        (&format!("{fragment}/text"), Value::Null),
        (&format!("{fragment}/pdf_page"), Value::Null),
    ];
    for (pointer, value) in mutations {
        let mut result = found.clone();
        *result.pointer_mut(pointer).unwrap() = value;
        assert!(confirm(&mut result, Some(&reading)).is_err(), "{pointer}");
        assert!(confirm(&mut result, None).is_err(), "{pointer}");
    }
    let mut blank = found.clone();
    blank["candidates"][0]["fragments"][0]["text"] = json!("--");
    confirm(&mut blank, Some(&reading)).unwrap();
    assert_eq!(blank["status"], "needs_review");
}

#[test]
fn wordless_fragments_need_review_without_a_reading() {
    let mut blank = lookup(&[page(1, "35 A fabricated requirement.\n36 Next.")], "35").unwrap();
    blank["candidates"][0]["fragments"][0]["text"] = json!("--");
    confirm(&mut blank, None).unwrap();
    assert_eq!(blank["status"], "needs_review");
    assert_eq!(blank["candidates"][0]["needs_review"], true);
}

#[test]
fn exact_labels_do_not_match_references_contents_or_longer_labels() {
    let pages = [
        page(1, "# CONTENTS\n35 Reference heading 9\n36 Other heading 10"),
        page(
            2,
            "34 A fabricated reference to paragraph 35.\n\n350 A separate fabricated paragraph.\n\n**35** A fabricated requirement.\n(a) A condition.\n\n36 The next requirement.",
        ),
    ];
    let found = lookup(&pages, "35").unwrap();
    assert_eq!(found["status"], "found");
    assert_eq!(found["candidate_count"], 1);
    let fragment = &found["candidates"][0]["fragments"][0];
    assert_eq!(fragment["pdf_page"], 2);
    assert_eq!(fragment["start_line"], 5);
    assert_eq!(fragment["end_line"], 6);
    assert!(fragment["text"].as_str().unwrap().ends_with("A condition."));
    assert!(
        lookup(&pages, "35(a)")
            .unwrap_err()
            .to_string()
            .contains("parent")
    );
}

#[test]
fn paragraphs_continue_across_pages_with_exact_source_spans() {
    let pages = [
        page(
            8,
            "B18 Previous requirement.\n\nB19 A fabricated requirement begins.\n(a) First condition.\n\n## AASB 15-compiled APPENDIX B\nAuthorised Version F123 registered 01/01/2026",
        ),
        page(
            9,
            "## AASB 15-compiled APPENDIX B\nContinuation of the first condition.\n(b) Second condition.\n\nB20 Next requirement.",
        ),
    ];
    let found = lookup(&pages, "B19").unwrap();
    assert_eq!(found["status"], "found");
    let fragments = found["candidates"][0]["fragments"].as_array().unwrap();
    assert_eq!(fragments.len(), 2);
    assert_eq!(fragments[0]["start_line"], 3);
    assert_eq!(fragments[1]["start_line"], 2);
    assert_eq!(fragments[1]["end_line"], 3);
    for fragment in fragments {
        let p = &pages[fragment["pdf_page"].as_u64().unwrap() as usize - 8];
        let start = fragment["start_line"].as_u64().unwrap() as usize - 1;
        let end = fragment["end_line"].as_u64().unwrap() as usize;
        assert_eq!(
            fragment["text"],
            p.text
                .lines()
                .skip(start)
                .take(end - start)
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert_eq!(fragment["page_text_sha256"], hash(p.text.as_bytes()));
    }
}

#[test]
fn aus_and_appendix_labels_are_distinct() {
    let pages = [page(
        1,
        "25 Base requirement.\nAus25.1 Australian requirement.\nAus25.2 Following requirement.\n26 Another requirement.\nB19 Appendix requirement.\nB20 Another appendix requirement.",
    )];
    assert_eq!(lookup(&pages, "Aus25.1").unwrap()["status"], "found");
    assert_eq!(lookup(&pages, "B19").unwrap()["status"], "found");
    assert_eq!(lookup(&pages, "19").unwrap()["status"], "not_found");
    for label in ["", "35 OR 36", "../35", "é35", "B", "1..2"] {
        assert!(lookup(&pages, label).is_err());
    }
}

#[test]
fn boundary_confirmation_checks_dotted_and_lettered_sequences() {
    for (a, b) in [
        ("B19", "B20"),
        ("25", "Aus25.1"),
        ("Aus25.1", "Aus25.2"),
        ("Aus25.2", "26"),
        ("35", "35A"),
        ("35A", "35B"),
        ("39Z", "39AA"),
        ("39AA", "39AB"),
        ("AusCFAus136.1", "AusCFAus136.2"),
    ] {
        assert!(follows(a, b), "{a} -> {b}");
    }
    for (a, b) in [
        ("Aus25.1", "Aus25.9"),
        ("B19", "B21"),
        ("35", "35C"),
        ("35A", "35A"),
        ("44AA", "44BB"),
        ("39Z", "39AB"),
        ("B19", "BC20"),
    ] {
        assert!(!follows(a, b), "{a} -> {b}");
    }
}

#[test]
fn compound_suffixes_are_searchable_and_bound_distinct_requirements() {
    let pages = [page(
        1,
        "C1A [Deleted by the AASB]\nC1AA First insertion.\nC1AB Second insertion.\nAusCFAus136.1 Local text.\nAusCFAus136.2 Next.",
    )];
    let spans = index(&pages, None);
    assert_eq!(spans.len(), 5);
    for (i, label) in ["C1A", "C1AA", "C1AB", "AusCFAus136.1", "AusCFAus136.2"]
        .iter()
        .enumerate()
    {
        assert_eq!(spans[i].label, *label);
        assert_eq!(lookup(&pages, label).unwrap()["candidate_count"], 1);
    }
    for bad in ["1AAA", "1Ab", "1A2", "AusCFAus", "AusCFAusX1", "CFAus136.1"] {
        assert!(!valid_label(bad));
    }
}

#[test]
fn an_inserted_suffix_can_return_to_the_parent_series() {
    assert!(recovery_series(Some("C20BC"), "C20C"));
    assert!(recovery_series(Some("39Z"), "39AA"));
    assert!(!recovery_series(Some("C20BC"), "C20B"));
    assert!(!recovery_series(Some("C20BC"), "C20D"));
    assert!(!recovery_series(Some("C20B"), "C20A"));
    let pages = [page(
        1,
        "AusCFAus136.1 First. Aus136.2 [Deleted by the AASB] AusCFAus136.2 Local alternative.",
    )];
    let spans = index(&pages, None);
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[1].text, "Aus136.2 [Deleted by the AASB]");
}

#[test]
fn a_pair_of_notes_cannot_restart_the_amendment_sequence() {
    let note = "6 Paragraph SP1.5 is amended as follows:";
    for (mark, neighbour) in [
        ("⁶", "7 See the worked example for further detail."),
        ("", "7 See the worked example for further detail."),
        ("⁶", "7 Paragraph 14 is added for the new year."),
        ("<sup>6</sup>", "7 Paragraph 14 is added for the new year."),
        (
            "⁶.\nThis continues",
            "7 Paragraph 14 is added for the new year.",
        ),
        (
            "<sup>6</sup>.\nThis continues",
            "7 Paragraph 14 is added for the new year.",
        ),
    ] {
        let first = format!("IG3 The example stops here{mark}.");
        let pages = [page(1, &format!("{first} {note}"))];
        let reading = format!("{first}\n{note}\n{neighbour}");
        assert!(
            index(&pages, Some(&[reading]))
                .iter()
                .all(|s| s.label != "6")
        );
    }
}

#[test]
fn a_later_or_longer_note_marker_does_not_hide_an_instruction() {
    for (earlier, later) in [("¹⁶", "⁶"), ("⁶⁰", "<sup>6</sup>"), ("", "⁶")] {
        let first = format!("IG3 The example stops here{earlier}.");
        let change = "6 Paragraph SP1.5 is amended as follows:";
        let clause = format!("SP1.5 A new requirement applies to this example{later}.");
        let last = "7 Paragraph 14 is added for the new year.";
        let text = format!("{first} {change} {clause}\n{last}");
        let reading = format!("{first}\n{change}\n{clause}\n{last}");
        let found = index(&[page(1, &text)], Some(&[reading]));
        assert_eq!(found[1].text, format!("{change} {clause}"));
    }
}

#[test]
fn an_amendment_resumes_at_a_confirmed_number_and_keeps_its_quoted_clause() {
    let first = "IG3 The example stops here.";
    let change = "6 Paragraph SP1.5 is amended as follows:";
    let clause = "SP1.5 A new requirement applies to this example.";
    let later = "7 Paragraph 14 is added for the new year.";
    let text = format!("{first} {change} {clause}\n{later}");
    let pages = [page(1, &text)];
    let reading = format!("{first}\n{change}\n{clause}\n{later}");
    let found = index(&pages, Some(&[reading]));
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].text, first);
    assert_eq!(found[1].text, format!("{change} {clause}"));
    assert_eq!(found[1].candidate["needs_review"], true);
    assert_eq!(found[2].text, later);
    assert_eq!(index(&pages, None)[0].text, text.lines().next().unwrap());
    for lead in [
        "6 A heading is added above the following paragraph.",
        "6 The paragraph references in the chart are amended to read as follows:",
    ] {
        let pages = [page(1, &format!("{first} {lead}\n{later}"))];
        let reading = format!("{first}\n{lead}\n{later}");
        assert_eq!(index(&pages, Some(&[reading]))[0].text, first);
        let isolated = format!("{first}\n{lead}");
        assert!(index(&pages, Some(&[isolated]))[0].text.ends_with(lead));
    }
    for lead in [
        "6 Paragraph SP1.5 is relevant in these cases:",
        "6 In paragraph 7, footnote SP1.5 is amended as follows:",
        "IG6 Paragraph SP1.5 is added as follows:",
        "6 The paragraph references are unchanged. Other paragraphs are amended below.",
    ] {
        let text = format!("{first} {lead}\n{later}");
        let reading = format!("{first}\n{lead}\n{later}");
        assert!(
            index(&[page(1, &text)], Some(&[reading]))[0]
                .text
                .ends_with(lead)
        );
    }
    assert!(!numbered_instruction("Heading", "6"));
}

#[test]
fn a_return_to_numbered_instructions_after_an_insertion_requires_confirmation() {
    let first = "AusCFAus18.1 An extract. <u>End of quotation.</u>";
    for (word, split) in [
        ("Paragraph", true),
        ("Paragraphs", true),
        ("Footnote", true),
        ("Footnotes", true),
        ("Another", false),
    ] {
        let next = format!("73 {word} apply here under the new rules.");
        let pages = [page(1, &format!("{first} {next}"))];
        assert_eq!(index(&pages, None).len(), 1);
        let spans = index(&pages, Some(&[next]));
        assert_eq!(spans.len(), if split { 2 } else { 1 });
    }
}

#[test]
fn a_detached_pair_confirms_a_new_series_after_a_gap_in_numbering() {
    let a = "An independent opening starts after a gap.";
    let b = "The next opening keeps the printed position.";
    let reading = [String::new(), format!("BC67 {a}\nBC68 {b}")];
    for (column, count) in [("BC67\nBC68", 3), ("BC67", 1), ("BC68\nBC67", 1), ("", 1)] {
        let pages = [
            page(1, "BC22 Finished."),
            page(2, &format!("{column}\n{a}\n{b}")),
        ];
        let found = index(&pages, Some(&reading));
        assert_eq!(found.len(), count, "{column}");
        if count == 3 {
            assert_eq!(found[1].text, a);
            assert_eq!(found[2].text, b);
            assert_eq!(found[1].candidate["needs_review"], true);
        }
    }
}

#[test]
fn a_last_note_without_a_rule_requires_the_whole_note_and_an_earlier_marker() {
    let body = "The report includes all known financial commitments.";
    let note = "Supplementary information covers all outstanding commitments.";
    let reading = [format!("Earlier.8\nBC98 {body}\n \n8 {note}")];
    for (marker, tail, keep) in [
        ("⁸", note, false),
        ("⁷", note, true),
        (
            "⁸",
            "Supplementary information covers all outstanding commitments elsewhere.",
            true,
        ),
    ] {
        let raw = format!("BC97 Earlier.{marker}\nBC98 {body}\n\n{tail}");
        let found = index(&[page(1, &raw)], Some(&reading));
        assert_eq!(found[1].text.contains(tail), keep);
    }
}

#[test]
fn a_table_heading_requires_a_separate_line_and_its_printed_successor() {
    let body = "|BC94|The board considered its options.";
    let line = format!("{body} Later proposals||");
    let print = "BC94 The board considered its options.\nLater proposals\nBC95 The board decided.";
    assert_eq!(before_table_title(&line, print, "BC95"), Some(body));
    assert_eq!(before_table_title(&line, print, "BC96"), None);
    for ending in ["Later", "later proposals", "Later proposals."] {
        let row = format!("{body} {ending}||");
        assert!(before_table_title(&row, &format!("{ending}\nBC95 Later."), "BC95").is_none());
    }
    assert_eq!(
        before_table_title(&line, &format!("{print}\nLater proposals"), "BC95"),
        None
    );
    assert_eq!(
        before_table_title(&format!("{line}Note|"), print, "BC95"),
        None
    );
    let raw = format!("BC93 First.\n{line}\nBC95 The board decided.");
    let found = index(&[page(1, &raw)], Some(&[print.into()]));
    assert_eq!(found[1].text, body);
}

#[test]
fn a_reordered_table_run_does_not_extend_the_preceding_paragraph() {
    let start = "The following terms are defined in paragraph 4 of";
    let moved = "AASB 127 *Separate Statements* and in";
    let reading = format!(
        "4 {start} AASB 127 Separate Statements and in\nAppendix A of another Standard.\n5 Later."
    );
    let raw =
        format!("{moved}\n\n|{start}||\n|---|---|\n|Appendix A of another Standard.||\n5 Later.");
    let pages = [page(1, "3 Earlier."), page(2, &raw)];
    let found = index(&pages, Some(&[String::new(), reading]));
    assert_eq!(found[0].text, "3 Earlier.");
    assert_eq!(found[1].label, "4");
    assert!(found[1].text.starts_with(moved));
    assert_eq!(found[1].candidate["needs_review"], true);
    assert_eq!(
        table_start(
            &[
                moved,
                "|The following terms are defined in paragraph 4 of||"
            ],
            1,
            0,
            "The following terms are defined in paragraph 4 of something else."
        ),
        1
    );
}

#[test]
fn an_inline_gap_in_lettered_amendments_needs_the_printed_opening() {
    let first = "39AI The first change takes effect now.";
    let second = "39AK A separate change applies to the next period.";
    let pages = [page(1, &format!("{first} {second}"))];
    for reading in [
        "",
        "39AK A different change applies here.",
        "39AK A separate change applies to the next period.\n39AK Duplicate.",
    ] {
        assert_eq!(index(&pages, Some(&[reading.into()])).len(), 1);
    }
    let found = index(&pages, Some(&[format!("{first}\n{second}")]));
    assert_eq!(found[0].text, first);
    assert_eq!(found[0].candidate["needs_review"], true);
    assert_eq!(found[1].text, second);
}
