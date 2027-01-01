// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn detached_omissions_distinguish_ranges_from_single_numbers() {
    let pages = [page(
        1,
        "24 Earlier paragraph.\n## Heading\n25– 30 31\n45– 48 49\n[Not included] The first stated disclosure has six words.\n[Not included] The next disclosure applies to all claimants. Another disclosure describes any remaining financial uncertainty. [Not included] A final disclosure addresses the reporting period.\n51 52\n53 Next paragraph.",
    )];
    let readings = ["24 Earlier paragraph.\n25–\n30 [Not included]\n31 The first stated disclosure has six words.\n45–\n48 [Not included]\n49 The next disclosure applies to all claimants.\n50 Another disclosure describes any remaining financial uncertainty.\n51 [Not included]\n52 A final disclosure addresses the reporting period.\n53 Next paragraph.".into()];
    let spans = index(&pages, Some(&readings));
    let labels: Vec<_> = spans.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["24", "31", "49", "50", "51", "52", "53"]);
    assert_eq!(spans[1].text, "The first stated disclosure has six words.");
    assert_eq!(spans[4].text, "[Not included]");
    assert!(!omitted_before("54– 59 63", "60"));
    assert!(!omitted_before("54– 50", "51"));
}

#[test]
fn a_joined_label_can_precede_the_previous_pages_conclusion() {
    let pages = [
        page(
            1,
            "B1 Costs are measured at the\n## STANDARD\n## AASB 11-compiled",
        ),
        page(
            2,
            "B2\nB3 end of the first reporting period (see paragraph 7.) An entity uses the remaining amount first. An entity expenses each subsequent change separately.",
        ),
    ];
    let readings = ["B1 Costs are measured at the".into(), "end of the first reporting period (see paragraph 7.)\nB2 An entity uses the remaining amount first.\nB3 An entity expenses each subsequent change separately.".into()];
    let found = recovered(&pages, &readings, "B1");
    let continuation = &found["candidates"][0]["fragments"][1];
    assert_eq!(continuation["start_column"], 4);
    assert_eq!(
        continuation["text"],
        "end of the first reporting period (see paragraph 7.)"
    );
    let lines: Vec<_> = pages[1].text.lines().collect();
    assert!(displaced_column(&lines, &readings[1].lines().skip(1).collect::<Vec<_>>()).is_none());
}

#[test]
fn a_running_section_between_successive_clauses_keeps_both() {
    let pages = [
        page(
            1,
            "8 The entity shall:\n(a) measure the asset.\n## STANDARD\n## AASB 12-compiled",
        ),
        page(2, "(b) disclose the basis.\n9 Subsequent changes."),
    ];
    let spans = index(&pages, None);
    let body = &spans[0].candidate["fragments"];
    assert_eq!(body[1]["text"], "(b) disclose the basis.");
    assert!(!continues_list("(a) One.", Some(&page(2, "(c) Three."))));
}

#[test]
fn two_consecutive_numbers_can_share_a_detached_line() {
    let pages = [page(
        1,
        "D17\nD18 D19\nD20\nThe entity lists its current financial commitments. The next disclosure explains any material changes. The remaining information includes the reporting date. This requirement applies to every reporting period.",
    )];
    let readings = ["D17 The entity lists its current financial commitments.\nD18 The next disclosure explains any material changes.\nD19 The remaining information includes the reporting date.\nD20 This requirement applies to every reporting period.".into()];
    let spans = index(&pages, Some(&readings));
    let labels: Vec<_> = spans.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, ["D17", "D18", "D19", "D20"]);
}

#[test]
fn partial_lines_keep_a_contiguous_source_range_for_each_fragment() {
    let pages = [page(1, "α first\ná second\nthird tail\nfourth")];
    let mut lines = lines_with(&pages, &HashMap::new(), &[Vec::new()], None);
    lines[1].start = "á ".len();
    lines[1].text = "second";
    lines[2].text = "third";
    let parts = fragments(&lines);
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0]["text"], "α first");
    assert_eq!(parts[1]["text"], "second\nthird");
    assert_eq!(parts[1]["start_column"], 3);
    assert_eq!(parts[1]["end_column"], 5);
    assert_eq!(parts[2]["text"], "fourth");
}

#[test]
fn a_numbered_heading_can_share_the_margin_with_a_bold_displaced_label() {
    let a = "First text begins on a separate line.";
    let b = "Another provision starts below the title.";
    let lead = "remaining words that complete the preceding page.";
    let raw = format!("7.1.1 **8**\n**8.1** {lead}\n\n{a}\n# New section\n{b}");
    let prior = "7.1 The following provision includes the";
    let reading = [
        prior.into(),
        format!("{lead}\n7.1.1 {a}\n8 New section\n8.1 {b}"),
    ];
    let spans = index(&[page(1, prior), page(2, &raw)], Some(&reading));
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].text, format!("{prior}\n{lead}"));
    let continuation = &spans[0].candidate["fragments"][1];
    assert_eq!(continuation["start_line"], 2);
    assert_eq!(continuation["start_column"], 9);
    assert_eq!(continuation["text"], lead);
    let duplicate = format!("{}\n8 New section", reading[1]);
    assert!(
        displaced_column(
            &raw.lines().collect::<Vec<_>>(),
            &duplicate.lines().collect::<Vec<_>>()
        )
        .is_none()
    );
    let spans = &spans[1..];
    assert_eq!(
        (spans[0].label.as_str(), spans[0].text.as_str()),
        ("7.1.1", a)
    );
    assert_eq!(
        (spans[1].label.as_str(), spans[1].text.as_str()),
        ("8.1", b)
    );
    assert!(
        spans
            .iter()
            .all(|entry| entry.candidate["needs_review"] == true)
    );
}

#[test]
fn a_framework_insertion_can_share_its_parent_number_in_a_column() {
    let a = "The original test applies to commercial entities.";
    let b = "The local insertion applies to other entities.";
    let raw = format!("17.6.4 AusCF17.6.4\n17.6.5\n\n{a}\n{b}\nThe next rule applies to everyone.");
    let reading = [format!(
        "17.6.4 {a}\nAusCF17.6.4 {b}\n17.6.5 The next rule applies to everyone."
    )];
    let spans = index(&[page(1, &raw)], Some(&reading));
    let labels: Vec<_> = spans.iter().map(|span| span.label.as_str()).collect();
    assert_eq!(labels, ["17.6.4", "AusCF17.6.4", "17.6.5"]);
    assert_eq!(spans[1].text, b);
}

#[test]
fn a_column_ending_on_the_first_body_moves_as_a_unit() {
    let pages = [page(
        1,
        "4.1\n## 4.2\n4.3 An entity with a disputed claim discloses its estimate. An entity holds a different amount under appeal.\nAny remaining difference goes to the reserve.",
    )];
    let reading = "4.1 An entity with a disputed claim discloses its estimate.\n4.2 An entity holds a different amount under appeal.\n4.3 Any remaining differ ence goes to the reserve.";
    let first = recovered(&pages, &[reading.into()], "4.1");
    let start = &first["candidates"][0];
    assert_eq!(start["review_reasons"][0], LOST);
    assert_eq!(start["fragments"][0]["start_column"], 5);
    assert_eq!(
        start["fragments"][0]["text"],
        "An entity with a disputed claim discloses its estimate."
    );
    let last = recovered(&pages, &[reading.into()], "4.3");
    assert_eq!(
        last["candidates"][0]["fragments"][0]["text"],
        "Any remaining difference goes to the reserve."
    );
    let lines: Vec<_> = pages[0].text.lines().collect();
    for changed in [
        reading.replace("4.2 ", "4.3 "),
        reading.replace("4.2 ", "5.2 "),
        reading.replace("disputed", "settled"),
        reading.replace(
            "Any remaining differ ence goes to the reserve.",
            "Any remaining.",
        ),
        format!("{reading}\n4.3 Another heading."),
    ] {
        assert_eq!(
            displaced_column(&lines, &changed.lines().collect::<Vec<_>>()),
            None
        );
    }
}

#[test]
fn a_column_can_include_a_local_insertion_and_adjacent_deleted_bodies() {
    let pages = [page(
        1,
        "7.1 Aus7.1.1\n7.2\n7.3 The first case applies in every jurisdiction.\nThe added case applies to domestic contracts only. [Deleted by the AASB – see paragraph Aus1.5] [Deleted by the AASB – see paragraph Aus1.4]",
    )];
    let reading = ["7.1 The first case applies in every jurisdiction.\nAus7.1.1 The added case applies to domestic contracts only.\n7.2 [Deleted by the AASB – see paragraph Aus1.5]\n7.3 [Deleted by the AASB – see paragraph Aus1.4]".into()];
    let found: Vec<_> = index(&pages, Some(&reading))
        .into_iter()
        .map(|p| p.label)
        .collect();
    assert_eq!(found, ["7.1", "Aus7.1.1", "7.2", "7.3"]);
    let last = recovered(&pages, &reading, "7.3");
    assert_eq!(
        last["candidates"][0]["fragments"][0]["text"],
        "[Deleted by the AASB – see paragraph Aus1.4]"
    );
}

#[test]
fn second_reader_places_labels_extraction_gave_as_a_column() {
    let (pages, readings) = column();
    let text = |label| {
        let found = recovered(&pages, &readings, label);
        assert_eq!(found["candidates"][0]["review_reasons"][0], LOST);
        found["candidates"][0]["fragments"][0].clone()
    };
    assert_eq!(
        text("B25")["text"],
        "In some fabricated circumstances an entity discloses more."
    );
    assert_eq!(
        text("B26")["text"],
        "Paragraph 29(a) requires an entity to disclose the fabricated approach."
    );
    let b27 = text("B27");
    assert_eq!(b27["start_column"], 37);
    assert_eq!(
        b27["text"],
        "The Fabricated Protocol includes several approaches an entity might use.
This is a fabricated footnote the reader numbers."
    );
}

#[test]
fn a_label_column_is_skipped_and_a_lost_footnote_number_does_not_anchor() {
    let (pages, readings) = column();
    let labels = |readings| -> Vec<String> {
        index(&pages, readings)
            .into_iter()
            .map(|anchored| anchored.label)
            .collect()
    };
    assert_eq!(labels(Some(&readings)), ["B24", "B25", "B26", "B27", "B28"]);
    // The column lines are skipped, so B24 keeps one fragment on its own page.
    let earlier = recovered(&pages, &readings, "B24");
    assert_eq!(earlier["status"], "found");
    let fragments = earlier["candidates"][0]["fragments"].as_array().unwrap();
    assert_eq!(fragments.len(), 1);
    // Without the reading nothing is placed and the column stays text.
    assert_eq!(labels(None), ["B24", "B28"]);
}

#[test]
fn wrapped_text_and_nonunique_labels_cannot_supply_a_missing_start() {
    let words = "These six fabricated words begin the sentence.";
    let wrapped = page(1, &format!("A sentence wraps after a comma,\n{words}"));
    let reading = [format!("B4 {words}")];
    assert!(recovered_labels(&wrapped, Some(&reading)).is_empty());
    let only = page(1, words);
    let repeated = [format!("B4 {words}\nB4 Another label starts elsewhere.")];
    assert!(recovered_labels(&only, Some(&repeated)).is_empty());
    let lowercase = ["B4 these six fabricated words begin the sentence.".to_owned()];
    let lower = page(1, &words.to_lowercase());
    assert!(recovered_labels(&lower, Some(&lowercase)).is_empty());
    let present = page(1, &format!("B4 A separate body.\n{words}"));
    assert!(recovered_labels(&present, Some(&reading)).is_empty());
}

#[test]
fn only_the_repeated_inline_start_is_flagged() {
    let pages = [page(
        1,
        "**1 Finished.** 2 [Deleted]\n2 Another use.\n3 Later.",
    )];
    let flags: Vec<_> = page_lines(&pages, None)
        .iter()
        .filter(|line| line.anchor == Some("2"))
        .map(|line| line.repeated)
        .collect();
    assert_eq!(flags, [true, false]);
    let table = [page(
        1,
        "1 Finished. 2 [Deleted]\n|2|A second use.|\n3 Later.",
    )];
    let lines = page_lines(&table, None);
    let inline = lines
        .iter()
        .find(|line| line.text == "2 [Deleted]")
        .unwrap();
    assert!(inline.repeated);
}

#[test]
fn a_split_must_advance_past_the_complete_marker() {
    let cited = "3 A clause. [See paragraph 8] 4 The next paragraph begins with this sentence.";
    let printed = "3 A clause. [See paragraph 8]\n4 The next paragraph begins with this sentence.";
    assert_eq!(
        following(cited, "3", &HashMap::new(), Some(printed), &[]),
        cited.find("4 The")
    );
    let text = "AusCF1   [Deleted]    AusCF2 Next.";
    let tail = PageTail {
        reading: None,
        deleted: false,
        texts: &[text],
        recovered: &[],
        pages_after: &[],
        recovered_after: &[],
        occurrences: &HashMap::new(),
    };
    let offset = text.find("AusCF2");
    assert_eq!(tail.split_at(text, 0, 0, Some("AusCF1")), offset);
    assert_eq!(
        tail.split_at("AusCF1 Plain text.", 0, 0, Some("AusCF1")),
        None
    );
    assert_eq!(after_deleted_marker("AusCF1   [Deleted]"), None);
    assert_eq!(after_deleted_marker("AusCF1   [Deleted"), None);
    assert_eq!(deleted_range(text), None);
    assert_eq!(
        following("Plain text.", "1", &HashMap::new(), None, &[]),
        None
    );
}

#[test]
fn a_label_already_on_the_page_or_an_ambiguous_start_is_not_recovered() {
    let pages = [page(
        1,
        "5 Fabricated text one applies here today.\n\nFabricated repeated words start this line now.\n\nFabricated repeated words start this line now.\n",
    )];
    let readings: Vec<String> = vec![
            "5 Fabricated text one applies here today.\n5 Fabricated text one applies here today.\n6 Fabricated repeated words start this line now.\n".into(),
        ];
    let labels: Vec<_> = index(&pages, Some(&readings))
        .into_iter()
        .map(|anchored| anchored.label)
        .collect();
    assert_eq!(labels, ["5"]);
}

#[test]
fn labels_that_do_not_parse_never_follow_or_continue_a_series() {
    assert!(!follows("B", "B1"));
    assert!(!follows("B1", "B"));
    assert!(!same_series("B", "B1"));
    assert!(!same_series("B1", "B"));
    assert!(recovery_series(None, "1"));
    assert!(!recovery_series(Some("B"), "B1"));
    assert!(!recovery_series(Some("B1"), "B"));
}

#[test]
fn a_marker_that_is_not_a_deletion_places_no_label_after_it() {
    let line = "C1 [Revised by the AASB] AusC1.1 A fabricated effective date";
    assert_eq!(after_deleted_marker(line), None);
}

#[test]
fn footers_are_not_paragraph_starts() {
    assert!(paragraph_starts(&["AASB 16 STANDARD"]).is_empty());
}

#[test]
fn a_label_is_recovered_only_from_a_reading_of_this_page_with_enough_words() {
    let short = page(1, "Fabricated short.\n");
    let readings: Vec<String> = vec!["5 Fabricated short.\n".into()];
    assert!(recovered_labels(&short, Some(&readings)).is_empty());
    assert!(recovered_labels(&short, None).is_empty());
    assert!(recovered_labels(&page(2, "Fabricated short.\n"), Some(&readings)).is_empty());
    assert!(recovered_labels(&page(0, "Fabricated short.\n"), Some(&readings)).is_empty());
    let front = page(1, "CONTENTS\n5 Fabricated short.\n");
    assert!(recovered_labels(&front, Some(&readings)).is_empty());
}

#[test]
fn lost_label_after_bold_sentence_end_recovers_without_duplicate_offsets() {
    let pages = [
        page(
            1,
            "24 **Fabricated earlier sentence.** The fabricated lost paragraph starts right here.\n",
        ),
        page(2, "26 Fabricated next paragraph.\n"),
    ];
    let readings: Vec<String> = vec![
        "24 Fabricated earlier sentence.\n25 The fabricated lost paragraph starts right here.\n"
            .into(),
        "26 Fabricated next paragraph.\n".into(),
    ];
    let found = recovered(&pages, &readings, "25");
    assert_eq!(found["status"], "needs_review");
    assert_eq!(found["candidates"][0]["next_paragraph"], "26");
    assert_eq!(
        found["candidates"][0]["fragments"][0]["text"],
        "The fabricated lost paragraph starts right here."
    );
}

#[test]
fn colliding_reading_labels_for_one_start_are_both_rejected() {
    let pages = [page(
        1,
        "24 First paragraph.\n\nFabricated identical opening words appear here.\n",
    )];
    let readings: Vec<String> = vec![
            "24 First paragraph.\n25 Fabricated identical opening words appear here.\n26 Fabricated identical opening words appear here.\n".into(),
        ];
    let labels: Vec<_> = index(&pages, Some(&readings))
        .into_iter()
        .map(|anchored| anchored.label)
        .collect();
    assert_eq!(labels, ["24"]);
}

#[test]
fn table_row_does_not_anchor_after_a_split_inside_the_row() {
    let pages = [page(
        1,
        "2 Fabricated earlier text.\n|4|Cell text **first** Lost paragraph three starts right here.** Lost paragraph three A starts right here.|\n",
    )];
    let readings: Vec<String> = vec![
            "2 Fabricated earlier text.\n3 Lost paragraph three starts right here.\n3A Lost paragraph three A starts right here.\n"
                .into(),
        ];
    let labels: Vec<_> = index(&pages, Some(&readings))
        .into_iter()
        .map(|anchored| anchored.label)
        .collect();
    assert_eq!(labels, ["2", "3", "3A"]);
}
