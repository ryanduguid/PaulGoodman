// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Citations to a Division number shared by several Parts or a Schedule.

use super::{
    ACT, Case, OTHER, build, case, cli, read_unmatched_audit, row, s, search, value, values,
    write_sources, write_title,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

const ITAA36: &str = "C1936A00027";
const QUOTATION: &str = "C1936A00027:0005:202C";
const FORM: &str = "C1936A00027:0006:202D";
const TRUST: &str = "C1936A00027:0003:97";
const WITHHOLDING: &str = "C2099A00001:0001:12-1";

fn sections(rid: &str, entries: &[(&str, &str, &str)]) -> Vec<Value> {
    (1..)
        .zip(entries)
        .map(|(ordinal, &(number, heading, text))| {
            row(rid, ordinal, Some(number), text, heading, None)
        })
        .collect()
}

fn income_tax_rows() -> Vec<Value> {
    sections(
        ITAA36,
        &[
            (
                "6",
                "6 Interpretation",
                "See Division 3 of Part VA, Division 3 of Part VA of this Act, \
                 Divisions 3 and 4 of Part VA, Division 3, Division 6, \
                 Division 3 of Part IX and Division 3 of Part VIIB.",
            ),
            (
                "51",
                "51 Losses and outgoings",
                "Deductions under Division 3 of Part III.",
            ),
            ("97", "97 Beneficiary", "Trust income."),
            ("166", "166 Assessment", "Assessments."),
            ("202C", "202C Quotation", "Quotation of tax file numbers."),
            ("202D", "202D Form", "Form of quotation."),
            ("202E", "202E Offences", "Offences."),
            ("251T", "251T [Repealed]", "[Repealed]"),
        ],
    )
}

fn income_tax_headings() -> BTreeMap<usize, Vec<String>> {
    BTreeMap::from([
        (1, vec!["## Part I\u{2014}Preliminary".into()]),
        (
            2,
            vec![
                "## Part III\u{2014}Liability to taxation".into(),
                "### Division 3\u{2014}Deductions".into(),
            ],
        ),
        (3, vec!["### Division 6\u{2014}Trust income".into()]),
        (
            4,
            vec![
                "## Part IV\u{2014}Returns and assessments".into(),
                "### Division 3\u{2014}Assessments".into(),
            ],
        ),
        (
            5,
            vec![
                "## Part VA\u{2014}Tax file numbers".into(),
                "### Division 3\u{2014}Quotation of tax file numbers".into(),
            ],
        ),
        (7, vec!["### Division 4\u{2014}Offences".into()]),
        (
            8,
            vec![
                "## Part VIIB\u{2014}Medicare levy".into(),
                "### Division 3\u{2014}Repealed".into(),
            ],
        ),
    ])
}

fn cross_references() -> Vec<Value> {
    sections(
        OTHER,
        &[
            (
                "5",
                "5 Cross reference",
                "See Division 3 of Part VA of the ITAA 1936, Division 3 of the ITAA 1936, \
                 Division 6 of the ITAA 1936, Division 6 of Part IX of the ITAA 1936, \
                 Division 6 of Part Ix of the ITAA 1936, Division 12 of Part 2-5 of the \
                 Sample Levy Act 2099 and Division 12 of the Sample Levy Act 2099.",
            ),
            (
                "4",
                "4 Definitions",
                "tfn rule means a rule under Division 3 of Part VA of the ITAA 1936 or \
                 Division 3 of the ITAA 1936.",
            ),
        ],
    )
}

fn division_corpus() -> Case {
    let c = case();
    let levy = sections(
        ACT,
        &[
            ("12-1", "12-1 Withholding", "Withholding."),
            ("12-2", "12-2 Schedule", "Schedule."),
        ],
    );
    let headings = BTreeMap::from([
        (
            1,
            vec![
                "## Part 2\u{2011}5\u{2014}Pay as you go".into(),
                "### Division 12\u{2014}Payments".into(),
            ],
        ),
        (
            2,
            vec![
                "## Schedule 1\u{2014}Other".into(),
                "### Division 12\u{2014}Other".into(),
            ],
        ),
    ]);
    let mut listed = Vec::new();
    for (rid, name, rows, structure) in [
        (
            ITAA36,
            "Income Tax Assessment Act 1936",
            income_tax_rows(),
            income_tax_headings(),
        ),
        (
            OTHER,
            "Other Sample Act 2099",
            cross_references(),
            BTreeMap::new(),
        ),
        (ACT, "Sample Levy Act 2099", levy, headings),
    ] {
        let count = rows.len() as i64;
        listed.push(write_title(
            &c.root, rid, name, &rows, &structure, true, count,
        ));
    }
    write_sources(&c.root, listed);
    c
}

fn indexed_corpus() -> (Case, Connection) {
    let c = division_corpus();
    build(&c);
    let conn = search::open_index(&s(&c.out)).expect("open repeated Division index");
    (c, conn)
}

fn row_ids(entry: &Value) -> Vec<&str> {
    entry["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| r["row_id"].as_str().expect("row id"))
        .collect()
}

fn citations(report: &Value) -> Vec<(&str, Vec<&str>, Option<bool>)> {
    report["cites"]
        .as_array()
        .expect("citations")
        .iter()
        .map(|entry| {
            (
                entry["citation"].as_str().expect("citation text"),
                row_ids(entry),
                entry.get("ambiguous").and_then(Value::as_bool),
            )
        })
        .collect()
}

fn inbound(conn: &Connection, row_id: &str, field: &str) -> Vec<String> {
    value(&search::refs(conn, row_id).expect("read references"))[field]
        .as_array()
        .expect("inbound citations")
        .iter()
        .map(|entry| {
            entry["citation"]
                .as_str()
                .expect("citation text")
                .to_owned()
        })
        .collect()
}

#[test]
fn same_title_citations_honour_the_part_and_keep_bare_divisions_ambiguous() {
    let (c, conn) = indexed_corpus();
    let id = format!("{ITAA36}:0001:6");
    let report = value(&search::refs(&conn, &id).expect("reference list"));
    let pair = vec![QUOTATION, FORM];
    assert_eq!(
        citations(&report),
        [
            ("Division 3 of Part VA", pair.clone(), None),
            ("Division 3 of Part VA of this Act", pair.clone(), None),
            ("Divisions 3 and 4 of Part VA", pair, None),
            (
                "Divisions 3 and 4 of Part VA",
                vec!["C1936A00027:0007:202E"],
                None
            ),
            ("Division 3", vec![], Some(true)),
            ("Division 6", vec![TRUST], None),
            ("Division 3 of Part IX", vec![], None),
            (
                "Division 3 of Part VIIB",
                vec!["C1936A00027:0008:251T"],
                None
            ),
        ]
    );
    let dir = c.out.parent().expect("index directory");
    let (code, text, err) = cli(&["refs", "index.sqlite", &id], dir);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        text.contains("cites division 3 (Division 3): ambiguous across Parts"),
        "{text}"
    );
}

#[test]
fn cross_title_citations_keep_the_part_even_if_a_division_exists_elsewhere() {
    let (_c, conn) = indexed_corpus();
    let report = value(&search::refs(&conn, &format!("{OTHER}:0001:5")).expect("reference list"));
    assert_eq!(
        citations(&report),
        [
            (
                "Division 3 of Part VA of the ITAA 1936",
                vec![QUOTATION, FORM],
                None
            ),
            ("Division 3 of the ITAA 1936", vec![], Some(true)),
            ("Division 6 of the ITAA 1936", vec![TRUST], None),
            ("Division 6 of Part IX of the ITAA 1936", vec![], None),
            ("Division 6 of Part Ix of the ITAA 1936", vec![], None),
            (
                "Division 12 of Part 2-5 of the Sample Levy Act 2099",
                vec![WITHHOLDING],
                None
            ),
            (
                "Division 12 of the Sample Levy Act 2099",
                vec![],
                Some(true)
            ),
        ]
    );
}

#[test]
fn only_resolved_citations_create_inbound_links() {
    let (_c, conn) = indexed_corpus();
    let cited_by = |id| inbound(&conn, id, "cited_by");
    let va = cited_by(QUOTATION);
    for citation in [
        "Division 3 of Part VA",
        "Division 3 of Part VA of the ITAA 1936",
    ] {
        assert!(va.iter().any(|text| text == citation), "{va:?}");
    }
    for bare in ["Division 3", "Division 3 of the ITAA 1936"] {
        assert!(!va.iter().any(|text| text == bare), "{va:?}");
    }
    for row in [
        "C1936A00027:0002:51",
        "C1936A00027:0004:166",
        "C2099A00001:0002:12-2",
    ] {
        assert_eq!(cited_by(row), Vec::<String>::new(), "{row}");
    }
    assert_eq!(
        cited_by(TRUST),
        ["Division 6", "Division 6 of the ITAA 1936"]
    );
}

#[test]
fn following_definitions_leaves_the_unqualified_division_unresolved() {
    let (_c, conn) = indexed_corpus();
    let defs = search::define(&conn, "tfn rule", Some(OTHER)).expect("definition");
    let followed = values(search::follow_definitions(&conn, defs).expect("follow definition"));
    let refers = followed[0]["refers_to"]
        .as_array()
        .expect("definition references");
    assert_eq!(refers.len(), 2);
    assert_eq!(row_ids(&refers[0]), [QUOTATION, FORM]);
    assert_eq!(refers[1]["rows"], json!([]));
    assert_eq!(refers[1]["ambiguous"], true);
}

#[test]
fn the_audit_distinguishes_missing_divisions_from_repealed_ones() {
    let (_c, conn) = indexed_corpus();
    let (_, _, audit_rows) = read_unmatched_audit(&conn);
    let audit_pairs: Vec<_> = audit_rows
        .iter()
        .map(|(_, _, _, _, _, citation, reason)| (citation.as_str(), reason.as_str()))
        .collect();
    assert_eq!(
        audit_pairs,
        [
            ("Division 3 of Part IX", "missing_provision"),
            ("Division 3 of Part VIIB", "repealed_or_omitted"),
            (
                "Division 6 of Part IX of the ITAA 1936",
                "missing_provision"
            ),
            (
                "Division 6 of Part Ix of the ITAA 1936",
                "missing_provision"
            ),
        ]
    );
}

#[test]
fn refs_distinguishes_containers_from_missing_and_ambiguous_targets() {
    let (_c, conn) = indexed_corpus();
    for (target, reason) in [
        ("Division 3 of Part VA of the ITAA 1936", "names a division"),
        ("Division 3 of Part IX of the ITAA 1936", "not in the index"),
        ("Division 3 of the ITAA 1936", "ambiguous"),
    ] {
        let err = search::refs(&conn, target)
            .expect_err("expected a refusal")
            .to_string();
        assert!(err.contains(reason), "{target}: {err}");
        if reason == "ambiguous" {
            assert!(err.contains("Parts"), "{err}");
        }
    }
}

#[test]
fn cite_check_distinguishes_qualified_and_ambiguous_divisions() {
    let (_c, conn) = indexed_corpus();
    let ambiguous = (
        "ambiguous",
        "several Parts share this Division",
        &[] as &[&str],
    );
    let missing = ("not_held", "", &[] as &[&str]);
    let qualified = ("container_level", "", &[QUOTATION, FORM][..]);
    let trust = ("container_level", "", &[TRUST][..]);
    let levy = ("container_level", "", &[WITHHOLDING][..]);
    let cases = [
        ("Division 3 of Part VA of the ITAA 1936", qualified),
        ("Division 3 under Part VA of the ITAA 1936", qualified),
        ("Division 3 of the ITAA 1936", ambiguous),
        ("Division 3 of Part IX of the ITAA 1936", missing),
        ("Division 6 of the ITAA 1936", trust),
        ("Division 6 under Part IX of the ITAA 1936", missing),
        ("Division 6 of Part Ix of the ITAA 1936", missing),
        ("Division 6 of Part IX of the ITAA 1936", missing),
        ("Division 12 of Part 2-5 of the Sample Levy Act 2099", levy),
        ("Division 12 of the Sample Levy Act 2099", ambiguous),
    ];
    let draft = cases.map(|(text, _)| format!("See {text}.")).join("\n");
    let report = values(search::cite_check(&conn, &draft, None).expect("check the draft"));
    assert_eq!(report.len(), cases.len());
    for (actual, (text, (outcome, reason, rows))) in report.iter().zip(cases) {
        assert_eq!(actual["outcome"], outcome, "{text}: {actual}");
        assert_eq!(
            actual["reason"].as_str().unwrap_or(""),
            reason,
            "{text}: {actual}"
        );
        assert_eq!(actual["rows"], json!(rows), "{text}: {actual}");
    }
}

#[test]
fn a_title_alone_does_not_disambiguate_a_repeated_division() {
    let (_c, conn) = indexed_corpus();
    let scoped = values(
        search::cite_check(
            &conn,
            "See Division 3 of Part VA.\n\
             See Division 3 (tax file numbers) of Part VA.\n\
             See **Division 3** of Part VA.\n\
             See Division 3 of the former Part VA.\n\
             See Division 3.",
            Some(ITAA36),
        )
        .expect("check a draft with a title"),
    );
    assert_eq!(scoped.len(), 5, "{scoped:#?}");
    for item in &scoped[..4] {
        assert_eq!(item["outcome"], "assumed", "{item:#?}");
        assert_eq!(item["rows"], json!([QUOTATION, FORM]), "{item:#?}");
    }
    assert_eq!(scoped[4]["outcome"], "ambiguous");
    assert_eq!(scoped[4]["reason"], "several Parts share this Division");
    assert_eq!(scoped[4]["rows"], json!([]));
}

#[test]
fn cite_check_reads_a_numeric_part_but_leaves_a_chapter_number_unread() {
    let (_c, conn) = indexed_corpus();
    let num_scoped = values(
        search::cite_check(
            &conn,
            "See Division 12 of Part 2-5.\n\
             See _Division 12_ (withholding) of Part 2-5.\n\
             See Division 12 of Part 2-5 of Chapter 2.",
            Some(ACT),
        )
        .expect("check a numeric Part"),
    );
    assert_eq!(num_scoped.len(), 3, "{num_scoped:#?}");
    for item in &num_scoped {
        assert_eq!(item["outcome"], "assumed", "{item:#?}");
        assert_eq!(item["rows"], json!([WITHHOLDING]), "{item:#?}");
    }
    let chapter_only = values(
        search::cite_check(&conn, "See Division 6 of Chapter 2.", Some(ITAA36))
            .expect("check a Chapter"),
    );
    assert_eq!(chapter_only.len(), 2, "{chapter_only:#?}");
    assert_eq!(chapter_only[0]["outcome"], "assumed");
    assert_eq!(chapter_only[0]["rows"], json!([TRUST]));
    assert_eq!(chapter_only[1]["outcome"], "unread");
    assert_eq!(chapter_only[1]["citation"], "2");
}

#[test]
fn cite_check_reports_ambiguous_divisions_to_the_shell() {
    let (c, _conn) = indexed_corpus();
    let dir = c.out.parent().expect("index directory");
    let ok_draft = dir.join("ok_div.txt");
    let amb_draft = dir.join("amb_div.txt");
    std::fs::write(&ok_draft, "See Division 3 of Part VA of the ITAA 1936.\n")
        .expect("write unambiguous draft");
    std::fs::write(&amb_draft, "See Division 3 of the ITAA 1936.\n")
        .expect("write ambiguous draft");
    let (ok_code, _, ok_err) = cli(&["cite-check", "index.sqlite", "ok_div.txt"], dir);
    assert_eq!((ok_code, ok_err.as_str()), (0, ""));
    let (amb_code, amb_out, amb_err) = cli(&["cite-check", "index.sqlite", "amb_div.txt"], dir);
    assert_eq!((amb_code, amb_err.as_str()), (1, ""));
    assert!(
        amb_out.contains("several Parts share this Division"),
        "{amb_out}"
    );
}

fn write_ruling(rulings_dir: &Path) {
    std::fs::create_dir(rulings_dir).expect("create ruling directory");
    std::fs::write(
        rulings_dir.join("LICENCE-NOTICE.md"),
        tax_radar_au::fadden::rulings::NOTICE,
    )
    .expect("write notice");
    let digest = "a".repeat(64);
    let line = json!({
        "docid": "TR 2099/1",
        "title": "TR 2099/1",
        "paragraph": "10",
        "text": "See Division 3 of Part VA of the ITAA 1936, Division 3 of the ITAA 1936 and Division 6 of the ITAA 1936.",
        "source_url": "https://example.invalid/tr1",
        "source_sha256": digest,
        "fetched_on": "2099-08-01",
        "licence_basis": "document-notice",
        "withdrawal_status": "UNKNOWN",
    });
    std::fs::write(rulings_dir.join("rulings.jsonl"), format!("{line}\n")).expect("write ruling");
    std::fs::write(
        rulings_dir.join("manifest.json"),
        json!({
            "stage": "rulings",
            "fetched_on": "2099-08-01",
            "rows": 1,
            "excluded": [],
            "documents": [{
                "docid": "TR 2099/1",
                "paragraphs": 1,
                "title": "TR 2099/1",
                "source_url": "https://example.invalid/tr1",
                "sha256": digest,
                "fetched_on": "2099-08-01",
                "withdrawal_status": "UNKNOWN",
            }]
        })
        .to_string(),
    )
    .expect("write ruling manifest");
}

#[test]
fn ruling_refs_honour_stated_part_and_skip_ambiguous_bare_divisions() {
    let c = division_corpus();
    let dir = c.out.parent().expect("index directory").join("rulings");
    write_ruling(&dir);
    search::build_with_rulings(&s(&c.root), &s(&c.out), &[s(&dir)]).expect("build with ruling");
    let conn = search::open_index(&s(&c.out)).expect("open index");
    let rulings = |id| inbound(&conn, id, "cited_by_rulings");
    assert_eq!(
        rulings(QUOTATION),
        ["Division 3 of Part VA of the ITAA 1936"]
    );
    assert!(rulings("C1936A00027:0002:51").is_empty());
    assert_eq!(rulings(TRUST), ["Division 6 of the ITAA 1936"]);
}
