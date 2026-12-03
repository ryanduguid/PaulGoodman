// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden diff`: a section in the compilations in force on 2 dates. Every title and
//! row is fabricated.
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

const RID: &str = "C2099A00001";

/// One compilation's window and number.
struct Window {
    start: &'static str,
    end: Option<&'static str>,
    number: &'static str,
}

const OLDEST: Window = Window {
    start: "2023-07-01",
    end: Some("2025-03-28"),
    number: "60",
};
const EARLIER: Window = Window {
    start: "2025-03-28",
    end: Some("2026-07-01"),
    number: "65",
};
const CURRENT: Window = Window {
    start: "2026-07-01",
    end: None,
    number: "70",
};

fn row(window: &Window, ordinal: u32, section: &str, heading: &str, text: &str) -> Value {
    json!({
        "register_id": RID, "act": "Sample Levy Act 2099", "compilation_number": window.number,
        "compilation_date": window.start, "superseded_from": window.end,
        "version_is_current": window.end.is_none(), "retrieved": "2026-11-18",
        "row_id": format!("{RID}:{ordinal:04}:{section}"), "section": section,
        "heading": heading, "container": null, "text": text,
    })
}

fn write_rows(base: &Path, rows: &[Value]) {
    let directory = base.join("markdown").join(RID);
    std::fs::create_dir_all(&directory).unwrap();
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(directory.join("sections.jsonl"), text).unwrap();
}

const OLD_RATE: &str = "a\nb\nc\nThe rate is 9%.\ne\nf\ng";
const NEW_RATE: &str = "a\nb\nc\nThe rate is 10%.\ne\nf\ng";

/// A root holding the current compilation, and dated folders holding 2 earlier
/// ones, one of them twice, beside a folder that is not a date.
fn corpus() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    write_rows(
        &root,
        &[
            row(
                &CURRENT,
                1,
                "1",
                "Short title",
                "This Act is the Sample Levy Act 2099.",
            ),
            row(&CURRENT, 2, "3-1", "Rate of levy", NEW_RATE),
            row(&CURRENT, 3, "3-5", "Exemption", "A gadget is exempt."),
        ],
    );
    let earlier = [
        row(
            &EARLIER,
            1,
            "1",
            "Short title",
            "This Act is the Sample Levy Act 2099.",
        ),
        row(&EARLIER, 2, "3-1", "Rate", OLD_RATE),
    ];
    let dated = root.join("compilations");
    write_rows(&dated.join("2025-07-01"), &earlier);
    write_rows(&dated.join("2026-01-01"), &earlier);
    write_rows(
        &dated.join("2024-07-01"),
        &[row(
            &OLDEST,
            1,
            "1",
            "Short title",
            "This Act is the Sample Levy Act 2099.",
        )],
    );
    write_rows(
        &dated.join("notes"),
        &[json!({"text": "not a compilation"})],
    );
    (dir, root)
}

fn run(root: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .arg("diff")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    let text = |x: &[u8]| String::from_utf8_lossy(x).replace("\r\n", "\n");
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

const HELD: &str = "from 2023-07-01 until 2025-03-28; from 2025-03-28 until 2026-07-01; \
from 2026-07-01, retrieved 2026-11-18";
const CAVEAT: &str = "This compares the derived reading view; read both compilations on the \
Register before relying on a change.\n";

#[test]
fn a_changed_section_prints_both_compilations_and_its_changed_lines_in_context() {
    let (_dir, root) = corpus();
    let (code, out, err) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let expected = format!(
        "{RID} s 3-1\n\
         \x20 2025-07-01: compilation 65 in force from 2025-03-28 until 2026-07-01, row {RID}:0002:3-1\n\
         \x20 2026-07-01: compilation 70 in force from 2026-07-01, retrieved 2026-11-18, row {RID}:0002:3-1\n\
         \x20 heading - Rate\n\
         \x20 heading + Rate of levy\n\
         \x20 ...\n\
         \x20   b\n\
         \x20   c\n\
         \x20 - The rate is 9%.\n\
         \x20 + The rate is 10%.\n\
         \x20   e\n\
         \x20   f\n\
         \x20 ...\n\
         1 lines removed, 1 added.\n{CAVEAT}"
    );
    assert_eq!(out, expected);
}

#[test]
fn a_section_one_compilation_lacks_is_shown_whole_and_the_heading_kept() {
    let (_dir, root) = corpus();
    let (code, out, _) = run(&root, &[RID, "3-5", "2025-07-01", "2026-11-18"]);
    assert_eq!(code, 0);
    assert!(out.contains("2025-07-01: compilation 65 in force from 2025-03-28 until 2026-07-01, which does not hold s 3-5\n"));
    assert!(out.contains("  heading - None\n  heading + Exemption\n  + A gadget is exempt.\n0 lines removed, 1 added.\n"));
    let (code, out, _) = run(&root, &[RID, "1", "2024-01-01", "2026-07-01"]);
    assert_eq!(code, 0);
    assert!(!out.contains("heading"));
    assert!(out.contains("  ...\n0 lines removed, 0 added.\n"));
}

#[test]
fn dates_in_one_compilation_say_so_and_list_what_the_corpus_holds() {
    let (_dir, root) = corpus();
    let (code, out, _) = run(&root, &[RID, "3-1", "2025-04-01", "2026-06-30"]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!(
        "Both dates fall in one compilation; this corpus holds no other between them, so it shows no change. It holds compilations {HELD}.\n{CAVEAT}"
    )));
    assert!(!out.contains("lines removed"));
}

#[test]
fn a_date_no_held_compilation_covers_is_refused_with_the_windows_held() {
    let (_dir, root) = corpus();
    for (from, to, missing) in [
        ("2020-01-01", "2026-07-01", "2020-01-01"),
        ("2025-07-01", "2026-11-19", "2026-11-19"),
    ] {
        let (code, out, err) = run(&root, &[RID, "3-1", from, to]);
        assert_eq!((code, out.as_str()), (1, ""));
        assert_eq!(
            err,
            format!(
                "error: this corpus holds no compilation of {RID} in force on {missing}; it holds compilations {HELD}\n"
            )
        );
    }
}

#[test]
fn json_names_each_side_the_held_windows_and_every_line() {
    let (_dir, root) = corpus();
    let (code, out, _) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01", "--json"]);
    assert_eq!(code, 0);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["register_id"], RID);
    assert_eq!(report["section"], "3-1");
    assert_eq!(
        report["from"],
        json!({"date": "2025-07-01", "compilation_number": "65", "compilation_date": "2025-03-28",
               "superseded_from": "2026-07-01", "row_id": format!("{RID}:0002:3-1"), "heading": "Rate"})
    );
    assert_eq!(report["to"]["superseded_from"], Value::Null);
    assert_eq!(report["same_compilation"], false);
    assert_eq!(report["heading_changed"], true);
    assert_eq!(report["held"].as_array().unwrap().len(), 3);
    assert_eq!(
        report["held"][2],
        json!({"compilation_number": "70", "compilation_date": "2026-07-01",
               "superseded_from": null, "retrieved": "2026-11-18"})
    );
    let ops: Vec<String> = report["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            format!(
                "{}{}",
                line["op"].as_str().unwrap(),
                line["text"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        ops,
        [
            " a",
            " b",
            " c",
            "-The rate is 9%.",
            "+The rate is 10%.",
            " e",
            " f",
            " g"
        ]
    );
    let (_, out, _) = run(&root, &[RID, "3-5", "2025-07-01", "2026-07-01", "--json"]);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (&report["from"]["row_id"], &report["from"]["heading"]),
        (&Value::Null, &Value::Null)
    );
    let (_, out, _) = run(&root, &[RID, "3-1", "2025-04-01", "2025-05-01", "--json"]);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["same_compilation"], true);
    assert_eq!(report["lines"], json!([]));
}

#[test]
fn unusable_requests_are_refused_with_the_reason() {
    let (_dir, root) = corpus();
    for (args, message) in [
        (
            vec![RID, "3-1", "2025-7-1", "2026-07-01"],
            "dates must be YYYY-MM-DD, not 2025-7-1",
        ),
        (
            vec!["C2099", "3-1", "2025-7-1", "2026-07-01"],
            "dates must be YYYY-MM-DD, not 2025-7-1",
        ),
        (
            vec!["C2099", "3-1", "2026-07-01", "2026-07-01"],
            "FROM_DATE must be before TO_DATE",
        ),
        (
            vec![RID, "3-1", "2026-07-01", "2026-07-01"],
            "FROM_DATE must be before TO_DATE",
        ),
        (
            vec![RID, "3-1", "2026-07-02", "2026-07-01"],
            "FROM_DATE must be before TO_DATE",
        ),
        (
            vec!["C2099", "3-1", "2025-07-01", "2026-07-01"],
            "invalid Federal Register identifier",
        ),
        (
            vec!["C2099A00002", "3-1", "2025-07-01", "2026-07-01"],
            "C2099A00002 is not in this corpus",
        ),
        (
            vec![RID, "9-9", "2025-07-01", "2026-07-01"],
            "s 9-9 is in neither compilation of C2099A00001",
        ),
    ] {
        let (code, out, err) = run(&root, &args);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert_eq!(err, format!("error: {message}\n"));
    }
}

#[test]
fn a_repeated_label_overlapping_windows_and_undated_rows_are_refused() {
    let (_dir, root) = corpus();
    let rows = [
        row(&CURRENT, 1, "3-1", "Rate", "x"),
        row(&CURRENT, 2, "3-1", "Rate", "y"),
    ];
    write_rows(&root, &rows);
    let (code, _, err) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        "error: s 3-1 appears 2 times in the compilation from 2026-07-01, retrieved 2026-11-18; diff needs a label it holds once\n"
    );

    let overlapping = Window {
        start: "2025-01-01",
        end: Some("2025-06-01"),
        number: "64",
    };
    write_rows(
        &root.join("compilations").join("2025-02-01"),
        &[row(&overlapping, 1, "1", "Short title", "x")],
    );
    let (code, _, err) = run(&root, &[RID, "1", "2025-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        format!(
            "error: 2 compilations of {RID} overlap: the one from 2025-01-01 starts inside the window of the one from 2023-07-01\n"
        )
    );

    for (field, value) in [
        ("compilation_date", json!("1 July 2026")),
        ("superseded_from", json!(7)),
        ("retrieved", Value::Null),
    ] {
        let mut bad = row(&CURRENT, 1, "1", "Short title", "x");
        bad[field] = value;
        let (_dir, root) = corpus();
        write_rows(&root, &[bad]);
        let (code, _, err) = run(&root, &[RID, "1", "2025-07-01", "2026-07-01"]);
        assert_eq!(code, 1);
        assert!(
            err.starts_with("error: ")
                && err.ends_with(&format!(
                    "sections.jsonl: {field} is not a YYYY-MM-DD date\n"
                )),
            "{err}"
        );
    }
}

#[test]
fn an_empty_title_file_holds_no_compilation_and_a_bad_row_stops_the_run() {
    let (_dir, root) = corpus();
    write_rows(&root.join("compilations").join("2024-07-01"), &[]);
    let (code, _, err) = run(&root, &[RID, "1", "2023-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert!(
        err.contains("in force on 2023-07-01; it holds compilations from 2025-03-28"),
        "{err}"
    );
    let file = root.join("markdown").join(RID).join("sections.jsonl");
    std::fs::write(&file, "{\"text\": 1}\n").unwrap();
    let (code, _, err) = run(&root, &[RID, "1", "2025-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert!(
        err.ends_with("sections.jsonl:1 is not a sections.jsonl row\n"),
        "{err}"
    );
}

#[test]
fn text_stdout_cannot_encode_stops_the_run_as_an_uncaught_error() {
    let (_dir, root) = corpus();
    let directory = root.join("markdown").join(RID);
    let mut lone = row(&CURRENT, 2, "3-1", "Rate", "PLACEHOLDER").to_string();
    lone = lone.replace("PLACEHOLDER", "\\ud800");
    std::fs::write(directory.join("sections.jsonl"), format!("{lone}\n")).unwrap();
    let (code, _, err) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert!(err.starts_with("UnicodeEncodeError: "), "{err}");
}

#[test]
fn help_names_the_arguments() {
    let (_dir, root) = corpus();
    let (code, out, _) = run(&root, &["-h"]);
    assert_eq!(code, 0);
    for word in [
        "corpus_root",
        "register_id",
        "section",
        "from_date",
        "to_date",
        "--json",
    ] {
        assert!(out.contains(word), "{word}");
    }
}

#[test]
fn the_day_one_compilation_ends_the_next_applies() {
    let (_dir, root) = corpus();
    let (code, out, _) = run(&root, &[RID, "1", "2025-03-27", "2025-03-28"]);
    assert_eq!(code, 0);
    assert!(out.contains("  2025-03-27: compilation 60 in force from 2023-07-01 until 2025-03-28"));
    assert!(out.contains("  2025-03-28: compilation 65 in force from 2025-03-28 until 2026-07-01"));
}

#[test]
fn rows_disagreeing_on_their_window_are_refused() {
    for (field, value) in [
        ("superseded_from", json!("2026-08-01")),
        ("retrieved", json!("2026-11-19")),
    ] {
        let (_dir, root) = corpus();
        let mut second = row(&EARLIER, 2, "3-1", "Rate", OLD_RATE);
        second[field] = value;
        let earlier = row(&EARLIER, 1, "1", "Short title", "x");
        write_rows(
            &root.join("compilations").join("2025-07-01"),
            &[earlier, second],
        );
        let (code, _, err) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01"]);
        assert_eq!(code, 1);
        assert!(
            err.ends_with(&format!("sections.jsonl: rows disagree on {field}\n")),
            "{err}"
        );
    }
}

#[test]
fn copies_of_one_compilation_that_differ_are_refused() {
    let differ = format!(
        "error: 2 copies of the compilation of {RID} from 2025-03-28 until 2026-07-01 differ\n"
    );
    let (_dir, root) = corpus();
    write_rows(
        &root.join("compilations").join("2026-01-01"),
        &[row(
            &EARLIER,
            1,
            "1",
            "Short title",
            "This Act is the Sample Levy Act 2099.",
        )],
    );
    let (code, _, err) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01"]);
    assert_eq!((code, err.as_str()), (1, differ.as_str()));
    let renumbered = Window {
        number: "66",
        ..EARLIER
    };
    let (_dir, root) = corpus();
    write_rows(
        &root.join("compilations").join("2026-01-01"),
        &[
            row(
                &renumbered,
                1,
                "1",
                "Short title",
                "This Act is the Sample Levy Act 2099.",
            ),
            row(&renumbered, 2, "3-1", "Rate", OLD_RATE),
        ],
    );
    let (code, _, err) = run(&root, &[RID, "3-1", "2025-07-01", "2026-07-01"]);
    assert_eq!((code, err.as_str()), (1, differ.as_str()));
}

#[test]
fn a_dated_compilation_without_an_end_is_refused() {
    let (_dir, root) = corpus();
    let open = Window {
        end: None,
        ..OLDEST
    };
    write_rows(
        &root.join("compilations").join("2024-07-01"),
        &[row(&open, 1, "1", "Short title", "x")],
    );
    let (code, _, err) = run(&root, &[RID, "1", "2024-01-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert!(
        err.ends_with("sections.jsonl: superseded_from is missing; a dated folder holds only earlier compilations\n"),
        "{err}"
    );
}

#[test]
fn copies_differing_in_one_field_are_refused() {
    for (field, value) in [
        ("section", json!("3-2")),
        ("heading", json!("Levy rate")),
        ("text", json!("The rate is 11%.")),
        ("row_id", json!("C2099A00001:0009:3-1")),
        ("retrieved", json!("2026-11-19")),
    ] {
        let (_dir, root) = corpus();
        let mut rows = [
            row(
                &EARLIER,
                1,
                "1",
                "Short title",
                "This Act is the Sample Levy Act 2099.",
            ),
            row(&EARLIER, 2, "3-1", "Rate", OLD_RATE),
        ];
        if field == "retrieved" {
            rows.iter_mut().for_each(|r| r[field] = value.clone());
        } else {
            rows[1][field] = value;
        }
        write_rows(&root.join("compilations").join("2026-01-01"), &rows);
        let (code, _, err) = run(&root, &[RID, "1", "2025-07-01", "2026-07-01"]);
        assert_eq!(code, 1, "{field}");
        assert!(
            err.ends_with("from 2025-03-28 until 2026-07-01 differ\n"),
            "{field}: {err}"
        );
    }
}

#[test]
fn a_corpus_without_dated_compilations_holds_only_the_current_one() {
    let (_dir, root) = corpus();
    std::fs::remove_dir_all(root.join("compilations")).unwrap();
    let (code, _, err) = run(&root, &[RID, "1", "2025-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert!(err.contains("in force on 2025-07-01"), "{err}");
}

fn run_title(root: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .arg("diff_title")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    let text = |x: &[u8]| String::from_utf8_lossy(x).replace("\r\n", "\n");
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

/// A root whose current compilation adds a section, with a container and one without a
/// label, drops one, changes a heading only and a text only, and leaves one alone.
fn title_corpus() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let mut unlabelled = row(&CURRENT, 5, "x", "Preamble", "words");
    unlabelled["section"] = Value::Null;
    let mut contained = row(&CURRENT, 6, "7", "Penalty", "A fine.");
    contained["container"] = json!("Part 2");
    write_rows(
        &root,
        &[
            row(&CURRENT, 1, "1", "Short title", "Same."),
            row(&CURRENT, 2, "2", "Renamed", "Words."),
            row(&CURRENT, 3, "3", "Kept", "New words."),
            unlabelled,
            contained,
        ],
    );
    write_rows(
        &root.join("compilations").join("2025-07-01"),
        &[
            row(&EARLIER, 1, "1", "Short title", "Same."),
            row(&EARLIER, 2, "2", "Old name", "Words."),
            row(&EARLIER, 3, "3", "Kept", "Old words."),
            row(&EARLIER, 4, "9-9", "Repealed", "Gone."),
        ],
    );
    (dir, root)
}

#[test]
fn a_title_diff_lists_sections_added_removed_and_changed_without_their_text() {
    let (_dir, root) = title_corpus();
    let (code, out, err) = run_title(&root, &[RID, "2025-07-01", "2026-11-18"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let expected = format!(
        "{RID} sections\n\
         \x20 2025-07-01: compilation 65 in force from 2025-03-28 until 2026-07-01\n\
         \x20 2026-11-18: compilation 70 in force from 2026-07-01, retrieved 2026-11-18\n\
         \x20 + (no section label)  Preamble\n\
         \x20 + s 7  Penalty [in Part 2]\n\
         \x20 - s 9-9  Repealed\n\
         \x20 ~ s 2  Renamed (heading)\n\
         \x20 ~ s 3  Kept (text)\n\
         2 added, 1 removed, 2 changed.\n{CAVEAT}"
    );
    assert_eq!(out, expected);
}

#[test]
fn a_title_in_one_compilation_says_so_and_lists_nothing() {
    let (_dir, root) = corpus();
    let (code, out, _) = run_title(&root, &[RID, "2025-04-01", "2025-05-01"]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("Both dates fall in one compilation; this corpus holds no other between them, so it shows no change. It holds compilations {HELD}.\n")));
    assert!(!out.contains("added,"));
    let (code, out, _) = run_title(&root, &[RID, "2025-04-01", "2025-05-01", "--json"]);
    assert_eq!(code, 0);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["same_compilation"], true);
    for list in ["added", "removed", "changed"] {
        assert_eq!(report[list], json!([]));
    }
}

#[test]
fn a_section_only_the_later_compilation_holds_is_added() {
    let (_dir, root) = corpus();
    let (code, out, _) = run_title(&root, &[RID, "2024-01-01", "2025-07-01"]);
    assert_eq!(code, 0);
    assert!(out.contains("  + s 3-1  Rate\n1 added, 0 removed, 0 changed.\n"));
}

#[test]
fn title_json_names_each_side_the_held_windows_and_the_three_lists() {
    let (_dir, root) = title_corpus();
    let (code, out, _) = run_title(&root, &[RID, "2025-07-01", "2026-11-18", "--json"]);
    assert_eq!(code, 0);
    let report: Value = serde_json::from_str(&out).unwrap();
    let keys: Vec<&String> = report.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "register_id",
            "from",
            "to",
            "same_compilation",
            "held",
            "added",
            "removed",
            "changed",
            "moved_candidates"
        ]
    );
    assert_eq!(
        report["from"],
        json!({"date": "2025-07-01", "compilation_number": "65", "compilation_date": "2025-03-28",
               "superseded_from": "2026-07-01"})
    );
    assert_eq!(report["to"]["superseded_from"], Value::Null);
    assert_eq!(report["same_compilation"], false);
    assert_eq!(report["held"].as_array().unwrap().len(), 2);
    assert_eq!(
        report["removed"],
        json!([{"container": null, "section": "9-9", "heading": "Repealed"}])
    );
    assert_eq!(
        report["changed"][1],
        json!({"container": null, "section": "3", "heading": "Kept", "change": "text"})
    );
    assert_eq!(report["added"][1]["container"], "Part 2");
}

#[test]
fn title_requests_are_refused_as_diff_refuses_them() {
    let (_dir, root) = corpus();
    for (args, message) in [
        (
            vec![RID, "2025-7-1", "2026-07-01"],
            "dates must be YYYY-MM-DD, not 2025-7-1".to_string(),
        ),
        (
            vec!["C2099", "2025-7-1", "2026-07-01"],
            "dates must be YYYY-MM-DD, not 2025-7-1".to_string(),
        ),
        (
            vec!["C2099", "2026-07-01", "2026-07-01"],
            "FROM_DATE must be before TO_DATE".to_string(),
        ),
        (
            vec![RID, "2026-07-01", "2026-07-01"],
            "FROM_DATE must be before TO_DATE".to_string(),
        ),
        (
            vec!["C2099", "2025-07-01", "2026-07-01"],
            "invalid Federal Register identifier".to_string(),
        ),
        (
            vec!["C2099A00002", "2025-07-01", "2026-07-01"],
            "C2099A00002 is not in this corpus".to_string(),
        ),
        (
            vec![RID, "2022-01-01", "2026-07-01"],
            format!(
                "this corpus holds no compilation of {RID} in force on 2022-01-01; it holds compilations {HELD}"
            ),
        ),
        (
            vec![RID, "2025-07-01", "2027-01-01"],
            format!(
                "this corpus holds no compilation of {RID} in force on 2027-01-01; it holds compilations {HELD}"
            ),
        ),
    ] {
        let (code, out, err) = run_title(&root, &args);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert_eq!(err, format!("error: {message}\n"));
    }
}

#[test]
fn a_title_with_overlapping_windows_is_refused_and_help_names_the_arguments() {
    let (_dir, root) = corpus();
    let overlapping = Window {
        start: "2025-01-01",
        end: Some("2025-06-01"),
        number: "64",
    };
    write_rows(
        &root.join("compilations").join("2025-02-01"),
        &[row(&overlapping, 1, "1", "Short title", "x")],
    );
    let (code, _, err) = run_title(&root, &[RID, "2025-07-01", "2026-07-01"]);
    assert_eq!(code, 1);
    assert!(err.contains("overlap"), "{err}");
    let (code, out, _) = run_title(&root, &["-h"]);
    assert_eq!(code, 0);
    for word in [
        "corpus_root",
        "register_id",
        "from_date",
        "to_date",
        "--json",
    ] {
        assert!(out.contains(word), "{word}");
    }
    assert!(!out.contains("section "));
}

const MOVED_NOTE: &str = "Sections listed as both removed and added (s 5) may have moved or had their container retitled; fadden diff on a section shows its text.";

fn two_compilations(earlier: &[Value], current: &[Value]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    write_rows(&root, current);
    write_rows(&root.join("compilations").join("2025-07-01"), earlier);
    (dir, root)
}

fn in_part(mut row: Value, part: &str) -> Value {
    row["container"] = json!(part);
    row
}

#[test]
fn an_unchanged_title_across_2_compilations_lists_nothing() {
    let rows = |w: &Window| {
        [
            row(w, 1, "1", "Short title", "Same."),
            row(w, 2, "2", "Rate", "x"),
        ]
    };
    let (_dir, root) = two_compilations(&rows(&EARLIER), &rows(&CURRENT));
    let (code, out, err) = run_title(&root, &[RID, "2025-07-01", "2026-11-18"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        format!(
            "{RID} sections\n\
             \x20 2025-07-01: compilation 65 in force from 2025-03-28 until 2026-07-01\n\
             \x20 2026-11-18: compilation 70 in force from 2026-07-01, retrieved 2026-11-18\n\
             0 added, 0 removed, 0 changed.\n{CAVEAT}"
        )
    );
    let (code, out, _) = run_title(&root, &[RID, "2025-07-01", "2026-11-18", "--json"]);
    assert_eq!(code, 0);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["same_compilation"], false);
    for list in ["added", "removed", "changed", "moved_candidates"] {
        assert_eq!(report[list], json!([]), "{list}");
    }
}

#[test]
fn a_retitled_container_lists_its_sections_as_removed_and_added_and_names_them() {
    let (_dir, root) = two_compilations(
        &[in_part(row(&EARLIER, 1, "5", "Duty", "x"), "Part 1")],
        &[in_part(row(&CURRENT, 1, "5", "Duty", "x"), "Part 1A")],
    );
    let (code, out, _) = run_title(&root, &[RID, "2025-07-01", "2026-11-18"]);
    assert_eq!(code, 0);
    assert!(
        out.contains(&format!(
            "  + s 5  Duty [in Part 1A]\n  - s 5  Duty [in Part 1]\n\
         1 added, 1 removed, 0 changed.\n{MOVED_NOTE}\n{CAVEAT}"
        )),
        "{out}"
    );
    let (_, out, _) = run_title(&root, &[RID, "2025-07-01", "2026-11-18", "--json"]);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["moved_candidates"], json!(["5"]));
    // `diff` matches on the label alone, so it shows the same section unchanged.
    let (code, out, _) = run(&root, &[RID, "5", "2025-07-01", "2026-11-18"]);
    assert_eq!(code, 0);
    assert!(out.contains("0 lines removed, 0 added."), "{out}");
}

#[test]
fn a_repeated_label_is_matched_by_position_and_the_last_one_repealed_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    write_rows(&root, &[row(&CURRENT, 1, "8", "First", "x")]);
    write_rows(
        &root.join("compilations").join("2025-07-01"),
        &[
            row(&EARLIER, 1, "8", "First", "x"),
            row(&EARLIER, 2, "8", "Second", "y"),
        ],
    );
    let (code, out, _) = run_title(&root, &[RID, "2025-07-01", "2026-11-18"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("  - s 8  Second\n0 added, 1 removed, 0 changed.\n"),
        "{out}"
    );
    assert!(!out.contains("may have moved"), "{out}");
}
