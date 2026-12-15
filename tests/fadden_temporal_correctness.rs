// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! 10-question (20-outcome) offline temporal-correctness fixture for `fadden`.
//!
//! Each question exercises 2 dates against deterministic synthetic corpora and
//! asserts either the exact compilation, provision, effective window and
//! provenance or the explicit fail-closed refusal reason. Every title, date and
//! provision text is fabricated.
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use tax_radar_au::fadden::as_at::{
    self, AFTER_RETRIEVAL, BEFORE_COMPILATION, CAPTURED, CAPTURED_MEANS, SUPERSEDED,
};
use tax_radar_au::fadden::search;
use tax_radar_au::pyjson::{Json, Layout, dumps, loads_standard};

struct CompilationSpec<'a> {
    rid: &'a str,
    title_name: &'a str,
    number: &'a str,
    start: &'a str,
    superseded_from: Option<&'a str>,
    retrieved: &'a str,
}

fn section_row(
    spec: &CompilationSpec<'_>,
    ordinal: u32,
    section: &str,
    heading: &str,
    text: &str,
) -> Value {
    json!({
        "register_id": spec.rid,
        "act": spec.title_name,
        "compilation_number": spec.number,
        "compilation_date": spec.start,
        "superseded_from": spec.superseded_from,
        "version_is_current": spec.superseded_from.is_none(),
        "retrieved": spec.retrieved,
        "row_id": format!("{}:{ordinal:04}:{section}", spec.rid),
        "section": section,
        "heading": heading,
        "container": null,
        "text": text,
        "authorised": false,
    })
}

fn write_title(base: &Path, rid: &str, rows: &[Value]) {
    let dir = base.join("markdown").join(rid);
    std::fs::create_dir_all(&dir).unwrap();
    let lines: String = rows.iter().map(|r| format!("{r}\n")).collect();
    std::fs::write(dir.join("sections.jsonl"), lines).unwrap();
    std::fs::write(dir.join(format!("{rid}.md")), "# Fabricated\n").unwrap();
}

fn build_index(
    dir: &Path,
    subdir: &str,
    spec: &CompilationSpec<'_>,
    rows: &[Value],
    version_is_current_override: Option<bool>,
) -> String {
    let root = dir.join(subdir);
    write_title(&root, spec.rid, rows);
    let current = version_is_current_override.unwrap_or(spec.superseded_from.is_none());
    let sources = json!({
        "retrieved": spec.retrieved,
        "titles": [{
            "register_id": spec.rid,
            "name": spec.title_name,
            "collection": "Act",
            "compilation_number": spec.number,
            "compilation_date": spec.start,
            "version_is_current": current,
            "current_version_start": spec.superseded_from,
            "retrieved": spec.retrieved,
            "jsonl_rows": rows.len(),
            "register_page": format!("https://example.invalid/{}", spec.rid),
            "source_url": format!("https://example.invalid/{}.epub", spec.rid),
        }],
    });
    std::fs::write(root.join("sources.json"), sources.to_string()).unwrap();
    let out = dir.join(format!("{subdir}.sqlite"));
    search::build(root.to_str().unwrap(), out.to_str().unwrap()).unwrap();
    out.to_str().unwrap().to_string()
}

fn as_value(json: &Json) -> Value {
    serde_json::from_str(&dumps(json, Layout::Canonical)).unwrap()
}

fn manifest_entry(spec: &CompilationSpec<'_>, version_is_current_override: Option<bool>) -> Json {
    let current = version_is_current_override.unwrap_or(spec.superseded_from.is_none());
    let entry = json!({
        "id": spec.rid,
        "name": spec.title_name,
        "versionStart": spec.start,
        "retrieved": spec.retrieved,
        "version_is_current": current,
        "current_version_start": spec.superseded_from,
    });
    loads_standard(&entry.to_string()).unwrap()
}

fn run_fadden(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .args(args)
        .output()
        .unwrap();
    let norm = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (
        out.status.code().unwrap(),
        norm(&out.stdout),
        norm(&out.stderr),
    )
}

fn diff_json(root: &Path, rid: &str, section: &str, from: &str, to: &str) -> (i32, String, String) {
    run_fadden(&[
        "diff",
        root.to_str().unwrap(),
        rid,
        section,
        from,
        to,
        "--json",
    ])
}

/// Question 1 (outcomes 1 and 2): before and after commencement.
#[test]
fn q01_before_and_after_commencement() {
    let dir = tempfile::tempdir().unwrap();
    let spec = CompilationSpec {
        rid: "C2099A00010",
        title_name: "Sample Digital Services Levy Act 2099",
        number: "1",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let rows = [section_row(
        &spec,
        1,
        "10-1",
        "Commencement and charge",
        "Digital levy applies to taxable digital supplies made on or after 1 July 2099.",
    )];
    let index = build_index(dir.path(), "q01", &spec, &rows, None);
    let conn = search::open_index(&index).unwrap();
    let title = manifest_entry(&spec, None);

    // Outcome 1a: day before commencement is refused, never answered from post-commencement text.
    assert_eq!(
        as_at::classify(&title, "2099-06-30").unwrap(),
        BEFORE_COMPILATION
    );
    let before =
        search::query_as_at(&conn, &["digital".into()], Some(spec.rid), 10, "2099-06-30").unwrap();
    assert!(before.hits.is_empty());
    assert_eq!(before.refusals.len(), 1);
    let refusal = as_value(&before.refusals[0]);
    assert_eq!(refusal["register_id"], spec.rid);
    assert_eq!(refusal["refused"], true);
    assert_eq!(refusal["matching_rows"], 1);
    assert_eq!(refusal["as_at"]["status"], BEFORE_COMPILATION);
    assert_eq!(
        refusal["as_at"]["next_step"],
        "read the Register's earlier compilations"
    );

    // Outcome 1b: commencement date selects the captured compilation with full provenance.
    assert_eq!(as_at::classify(&title, "2099-07-01").unwrap(), CAPTURED);
    let on =
        search::query_as_at(&conn, &["digital".into()], Some(spec.rid), 10, "2099-07-01").unwrap();
    assert!(on.refusals.is_empty());
    assert_eq!(on.hits.len(), 1);
    let hit = as_value(&on.hits[0]);
    assert_eq!(hit["row_id"], "C2099A00010:0001:10-1");
    assert_eq!(hit["compilation_number"], "1");
    assert_eq!(hit["compilation_date"], "2099-07-01");
    assert_eq!(hit["as_at"]["status"], CAPTURED);
    assert_eq!(hit["as_at"]["superseded_from"], Value::Null);
    assert_eq!(hit["as_at"]["retrieved"], "2099-09-01");
    assert_eq!(hit["as_at"]["covers"], CAPTURED_MEANS);
}

/// Question 2 (outcomes 3 and 4): compilation boundary selects the exact compilation identifier.
#[test]
fn q02_compilation_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let c10 = CompilationSpec {
        rid: "C2099A00020",
        title_name: "Sample Rate Act 2099",
        number: "10",
        start: "2099-01-01",
        superseded_from: Some("2099-07-01"),
        retrieved: "2099-09-01",
    };
    let c11 = CompilationSpec {
        rid: "C2099A00020",
        title_name: "Sample Rate Act 2099",
        number: "11",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    write_title(
        &root.join("compilations").join("2099-06-30"),
        c10.rid,
        &[section_row(
            &c10,
            1,
            "20-1",
            "Rate",
            "The levy rate is 10%.",
        )],
    );
    write_title(
        &root,
        c11.rid,
        &[section_row(
            &c11,
            1,
            "20-1",
            "Rate",
            "The levy rate is 12%.",
        )],
    );

    let (code, out, err) = diff_json(&root, c10.rid, "20-1", "2099-06-30", "2099-07-01");
    assert_eq!((code, err.as_str()), (0, ""));
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["same_compilation"], false);

    // Outcome 2a: last day before boundary (2099-06-30) resolves to compilation 10.
    assert_eq!(report["from"]["compilation_number"], "10");
    assert_eq!(report["from"]["compilation_date"], "2099-01-01");
    assert_eq!(report["from"]["superseded_from"], "2099-07-01");
    assert_eq!(report["from"]["row_id"], "C2099A00020:0001:20-1");
    assert_eq!(
        as_at::classify(&manifest_entry(&c10, None), "2099-06-30").unwrap(),
        CAPTURED
    );
    assert_eq!(
        as_at::classify(&manifest_entry(&c11, None), "2099-06-30").unwrap(),
        BEFORE_COMPILATION
    );

    // Outcome 2b: exact boundary date (2099-07-01) resolves to compilation 11.
    assert_eq!(report["to"]["compilation_number"], "11");
    assert_eq!(report["to"]["compilation_date"], "2099-07-01");
    assert_eq!(report["to"]["superseded_from"], Value::Null);
    assert_eq!(report["to"]["row_id"], "C2099A00020:0001:20-1");
    assert_eq!(
        report["lines"],
        json!([
            {"op": "-", "text": "The levy rate is 10%."},
            {"op": "+", "text": "The levy rate is 12%."},
        ])
    );
    assert_eq!(
        as_at::classify(&manifest_entry(&c10, None), "2099-07-01").unwrap(),
        SUPERSEDED
    );
    assert_eq!(
        as_at::classify(&manifest_entry(&c11, None), "2099-07-01").unwrap(),
        CAPTURED
    );
}

/// Question 3 (outcomes 5 and 6): enacted but uncommenced amendment is excluded before commencement.
#[test]
fn q03_enacted_but_uncommenced_amendment() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let prior = CompilationSpec {
        rid: "C2099A00030",
        title_name: "Sample Fuel Credit Act 2099",
        number: "1",
        start: "2099-01-01",
        superseded_from: Some("2099-10-01"),
        retrieved: "2099-10-15",
    };
    let commenced = CompilationSpec {
        rid: "C2099A00030",
        title_name: "Sample Fuel Credit Act 2099",
        number: "2",
        start: "2099-10-01",
        superseded_from: None,
        retrieved: "2099-10-15",
    };
    let prior_rows = [section_row(
        &prior,
        1,
        "30-1",
        "Fuel credit rate",
        "The fuel credit rate is 40 cents per litre.",
    )];
    let commenced_rows = [section_row(
        &commenced,
        1,
        "30-1",
        "Fuel credit rate",
        "The fuel credit rate is 45 cents per litre.",
    )];
    write_title(
        &root.join("compilations").join("2099-06-01"),
        prior.rid,
        &prior_rows,
    );
    write_title(&root, commenced.rid, &commenced_rows);
    let idx2 = build_index(dir.path(), "q03_c2", &commenced, &commenced_rows, None);
    let conn2 = search::open_index(&idx2).unwrap();

    // Outcome 3a: after royal assent (2099-05-15) but before 2099-10-01 commencement,
    // Compilation 2 is refused (excluding premature 45-cent rate) and diff resolves 2099-06-01 to Compilation 1.
    let pre = search::query_as_at(
        &conn2,
        &["fuel".into()],
        Some(commenced.rid),
        10,
        "2099-06-01",
    )
    .unwrap();
    assert!(pre.hits.is_empty());
    assert_eq!(
        as_value(&pre.refusals[0])["as_at"]["status"],
        BEFORE_COMPILATION
    );
    assert_eq!(as_value(&pre.refusals[0])["matching_rows"], 1);

    let (code, out, err) = diff_json(&root, commenced.rid, "30-1", "2099-06-01", "2099-10-01");
    assert_eq!((code, err.as_str()), (0, ""));
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["from"]["compilation_number"], "1");
    assert_eq!(report["from"]["superseded_from"], "2099-10-01");

    // Outcome 3b: on commencement (2099-10-01), Compilation 2 is captured and supplies the 45-cent text.
    let post = search::query_as_at(
        &conn2,
        &["fuel".into()],
        Some(commenced.rid),
        10,
        "2099-10-01",
    )
    .unwrap();
    assert!(post.refusals.is_empty());
    assert_eq!(post.hits.len(), 1);
    let hit = as_value(&post.hits[0]);
    assert_eq!(hit["compilation_number"], "2");
    assert_eq!(hit["compilation_date"], "2099-10-01");
    assert_eq!(hit["as_at"]["status"], CAPTURED);
    assert!(hit["snippet"].as_str().unwrap().contains("45 cents"));
    assert_eq!(report["to"]["compilation_number"], "2");
    assert_eq!(report["to"]["compilation_date"], "2099-10-01");
}

/// Question 4 (outcomes 7 and 8): retrospective amendment distinguishes legal effect from compilation date.
#[test]
fn q04_retrospective_amendment() {
    let dir = tempfile::tempdir().unwrap();
    let c3 = CompilationSpec {
        rid: "C2099A00040",
        title_name: "Sample Offset Act 2099",
        number: "3",
        start: "2099-01-01",
        superseded_from: Some("2099-08-15"),
        retrieved: "2099-09-01",
    };
    let c4 = CompilationSpec {
        rid: "C2099A00040",
        title_name: "Sample Offset Act 2099",
        number: "4",
        start: "2099-08-15",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let c3_rows = [section_row(
        &c3,
        1,
        "40-1",
        "Low income offset",
        "The offset limit is $700.",
    )];
    let c4_rows = [section_row(
        &c4,
        1,
        "40-1",
        "Low income offset",
        "The offset limit is $850 (applies retrospectively from 1 July 2099).",
    )];
    let idx3 = build_index(dir.path(), "q04_c3", &c3, &c3_rows, None);
    let idx4 = build_index(dir.path(), "q04_c4", &c4, &c4_rows, None);
    let conn3 = search::open_index(&idx3).unwrap();
    let conn4 = search::open_index(&idx4).unwrap();

    // Outcome 4a: on 2099-07-15 (within retrospective period, before compilation 4's 2099-08-15 date),
    // compilation 4 refuses (before_compilation), whilst compilation 3 answers with CAPTURED_MEANS caveat
    // stating compilation capture is not a finding that the text was the law then.
    let c4_before =
        search::query_as_at(&conn4, &["offset".into()], Some(c4.rid), 10, "2099-07-15").unwrap();
    assert!(c4_before.hits.is_empty());
    assert_eq!(
        as_value(&c4_before.refusals[0])["as_at"]["status"],
        BEFORE_COMPILATION
    );

    let c3_on =
        search::query_as_at(&conn3, &["offset".into()], Some(c3.rid), 10, "2099-07-15").unwrap();
    assert!(c3_on.refusals.is_empty());
    assert_eq!(c3_on.hits.len(), 1);
    let hit3 = as_value(&c3_on.hits[0]);
    assert_eq!(hit3["compilation_number"], "3");
    assert_eq!(hit3["as_at"]["status"], CAPTURED);
    assert_eq!(hit3["as_at"]["superseded_from"], "2099-08-15");
    assert_eq!(hit3["as_at"]["covers"], CAPTURED_MEANS);

    // Outcome 4b: on 2099-08-15 (compilation 4's date), compilation 4 is captured with CAPTURED_MEANS,
    // and compilation 3 is superseded with explicit guidance to check application provisions.
    let c4_on =
        search::query_as_at(&conn4, &["offset".into()], Some(c4.rid), 10, "2099-08-15").unwrap();
    assert!(c4_on.refusals.is_empty());
    let hit4 = as_value(&c4_on.hits[0]);
    assert_eq!(hit4["compilation_number"], "4");
    assert_eq!(hit4["compilation_date"], "2099-08-15");
    assert_eq!(hit4["as_at"]["status"], CAPTURED);
    assert_eq!(hit4["as_at"]["covers"], CAPTURED_MEANS);

    let c3_after =
        search::query_as_at(&conn3, &["offset".into()], Some(c3.rid), 10, "2099-08-15").unwrap();
    assert!(c3_after.hits.is_empty());
    let ref3 = as_value(&c3_after.refusals[0]);
    assert_eq!(ref3["as_at"]["status"], SUPERSEDED);
    assert_eq!(
        ref3["as_at"]["next_step"],
        "a later version started; check the Register and application provisions"
    );
}

/// Question 5 (outcomes 9 and 10): transitional or saving provision in a superseded compilation is refused after cutover.
#[test]
fn q05_transitional_or_saving_provision() {
    let dir = tempfile::tempdir().unwrap();
    let spec = CompilationSpec {
        rid: "C2099A00050",
        title_name: "Sample Depreciation Transitional Act 2099",
        number: "1",
        start: "2099-01-01",
        superseded_from: Some("2099-07-01"),
        retrieved: "2099-09-01",
    };
    let rows = [section_row(
        &spec,
        1,
        "50-1",
        "Transitional saving for existing pool assets",
        "Pool assets contracted before 1 July 2099 remain subject to transitional saving rules.",
    )];
    let index = build_index(dir.path(), "q05", &spec, &rows, None);
    let conn = search::open_index(&index).unwrap();

    // Outcome 5a: before the 2099-07-01 transition cutover, compilation 1 is captured with its window.
    let pre = search::query_as_at(
        &conn,
        &["transitional".into()],
        Some(spec.rid),
        10,
        "2099-06-30",
    )
    .unwrap();
    assert!(pre.refusals.is_empty());
    assert_eq!(pre.hits.len(), 1);
    let hit = as_value(&pre.hits[0]);
    assert_eq!(hit["as_at"]["status"], CAPTURED);
    assert_eq!(hit["as_at"]["superseded_from"], "2099-07-01");
    assert_eq!(hit["as_at"]["covers"], CAPTURED_MEANS);

    // Outcome 5b: after cutover (2099-07-15), the superseded compilation is refused with SUPERSEDED
    // and directs the reader to application provisions.
    let post = search::query_as_at(
        &conn,
        &["transitional".into()],
        Some(spec.rid),
        10,
        "2099-07-15",
    )
    .unwrap();
    assert!(post.hits.is_empty());
    let refusal = as_value(&post.refusals[0]);
    assert_eq!(refusal["as_at"]["status"], SUPERSEDED);
    assert_eq!(refusal["matching_rows"], 1);
    assert_eq!(
        refusal["as_at"]["next_step"],
        "a later version started; check the Register and application provisions"
    );
    let (code, out, _) = run_fadden(&[
        "search",
        "query",
        &index,
        "transitional",
        "--title",
        spec.rid,
        "--as-at",
        "2099-07-15",
    ]);
    assert_eq!(code, 1);
    assert!(out.contains("superseded on 2099-07-15"));
}

/// Question 6 (outcomes 11 and 12): missing historical compilation refuses instead of substituting current law.
#[test]
fn q06_missing_historical_compilation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let c5 = CompilationSpec {
        rid: "C2099A00060",
        title_name: "Sample Withholding Act 2099",
        number: "5",
        start: "2099-01-01",
        superseded_from: Some("2099-04-01"),
        retrieved: "2099-09-01",
    };
    let c7 = CompilationSpec {
        rid: "C2099A00060",
        title_name: "Sample Withholding Act 2099",
        number: "7",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let c5_rows = [section_row(&c5, 1, "60-1", "Withholding", "Withhold 15%.")];
    let c7_rows = [section_row(&c7, 1, "60-1", "Withholding", "Withhold 20%.")];
    write_title(
        &root.join("compilations").join("2099-02-01"),
        c5.rid,
        &c5_rows,
    );
    write_title(&root, c7.rid, &c7_rows);
    let current_index = build_index(dir.path(), "q06_c7", &c7, &c7_rows, None);
    let conn = search::open_index(&current_index).unwrap();

    // Outcome 6a: 2099-05-15 falls inside missing compilation 6 (2099-04-01..2099-07-01);
    // both diff and dated search refuse rather than substituting current compilation 7.
    let (code, out, err) = diff_json(&root, c7.rid, "60-1", "2099-05-15", "2099-07-15");
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(
        err,
        "error: this corpus holds no compilation of C2099A00060 in force on 2099-05-15; \
         it holds compilations from 2099-01-01 until 2099-04-01; from 2099-07-01, retrieved 2099-09-01\n"
    );
    let search_gap =
        search::query_as_at(&conn, &["withhold".into()], Some(c7.rid), 10, "2099-05-15").unwrap();
    assert!(search_gap.hits.is_empty());
    assert_eq!(
        as_value(&search_gap.refusals[0])["as_at"]["status"],
        BEFORE_COMPILATION
    );

    // Outcome 6b: 2099-02-15 (inside held compilation 5) against 2099-07-15 (compilation 7) succeeds.
    let (code, out, err) = diff_json(&root, c7.rid, "60-1", "2099-02-15", "2099-07-15");
    assert_eq!((code, err.as_str()), (0, ""));
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["from"]["compilation_number"], "5");
    assert_eq!(report["from"]["superseded_from"], "2099-04-01");
    assert_eq!(report["to"]["compilation_number"], "7");
    assert_eq!(report["to"]["superseded_from"], Value::Null);
}

/// Question 7 (outcomes 13 and 14): repealed provision is not answered from stale legislation.
#[test]
fn q07_repealed_provision() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let c1 = CompilationSpec {
        rid: "C2099A00070",
        title_name: "Sample Rebate Act 2099",
        number: "1",
        start: "2099-01-01",
        superseded_from: Some("2099-07-01"),
        retrieved: "2099-09-01",
    };
    let c2 = CompilationSpec {
        rid: "C2099A00070",
        title_name: "Sample Rebate Act 2099",
        number: "2",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let c1_rows = [
        section_row(
            &c1,
            1,
            "70-1",
            "Short title",
            "This Act is the Sample Rebate Act 2099.",
        ),
        section_row(
            &c1,
            2,
            "70-5",
            "Temporary rebate",
            "A taxpayer may claim the temporary rebate of $500.",
        ),
    ];
    let c2_rows = [section_row(
        &c2,
        1,
        "70-1",
        "Short title",
        "This Act is the Sample Rebate Act 2099.",
    )];
    write_title(
        &root.join("compilations").join("2099-06-30"),
        c1.rid,
        &c1_rows,
    );
    write_title(&root, c2.rid, &c2_rows);
    let idx1 = build_index(dir.path(), "q07_c1", &c1, &c1_rows, None);
    let idx2 = build_index(dir.path(), "q07_c2", &c2, &c2_rows, None);
    let conn1 = search::open_index(&idx1).unwrap();
    let conn2 = search::open_index(&idx2).unwrap();

    // Outcome 7a: on 2099-06-30 (before repeal), compilation 1 returns s 70-5 as captured.
    let before = search::query_as_at(
        &conn1,
        &["temporary".into()],
        Some(c1.rid),
        10,
        "2099-06-30",
    )
    .unwrap();
    assert!(before.refusals.is_empty());
    assert_eq!(before.hits.len(), 1);
    assert_eq!(as_value(&before.hits[0])["row_id"], "C2099A00070:0002:70-5");
    assert_eq!(as_value(&before.hits[0])["as_at"]["status"], CAPTURED);

    // Outcome 7b: on 2099-07-01 (repealed), stale compilation 1 refuses instead of answering,
    // current compilation 2 returns 0 hits with 0 refusals, and diff records s 70-5's removal.
    let stale = search::query_as_at(
        &conn1,
        &["temporary".into()],
        Some(c1.rid),
        10,
        "2099-07-01",
    )
    .unwrap();
    assert!(stale.hits.is_empty());
    assert_eq!(as_value(&stale.refusals[0])["as_at"]["status"], SUPERSEDED);
    assert_eq!(as_value(&stale.refusals[0])["matching_rows"], 1);

    let current = search::query_as_at(
        &conn2,
        &["temporary".into()],
        Some(c2.rid),
        10,
        "2099-07-01",
    )
    .unwrap();
    assert!(current.hits.is_empty());
    assert!(current.refusals.is_empty());

    let (code, out, err) = diff_json(&root, c2.rid, "70-5", "2099-06-30", "2099-07-01");
    assert_eq!((code, err.as_str()), (0, ""));
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["from"]["row_id"], "C2099A00070:0002:70-5");
    assert_eq!(report["to"]["row_id"], Value::Null);
    assert_eq!(report["to"]["heading"], Value::Null);
    assert_eq!(
        report["lines"],
        json!([{"op": "-", "text": "A taxpayer may claim the temporary rebate of $500."}])
    );
}

/// Question 8 (outcomes 15 and 16): ambiguous or contradictory version metadata fails closed.
#[test]
fn q08_ambiguous_version_metadata() {
    let dir = tempfile::tempdir().unwrap();

    // Outcome 8a (2099-07-10): overlapping compilation windows and superseded title without
    // current_version_start both fail closed.
    let overlap_root = dir.path().join("overlap");
    let first = CompilationSpec {
        rid: "C2099A00080",
        title_name: "Sample Overlap Act 2099",
        number: "1",
        start: "2099-01-01",
        superseded_from: Some("2099-08-01"),
        retrieved: "2099-09-01",
    };
    let second = CompilationSpec {
        rid: "C2099A00080",
        title_name: "Sample Overlap Act 2099",
        number: "2",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    write_title(
        &overlap_root.join("compilations").join("2099-05-01"),
        first.rid,
        &[section_row(&first, 1, "80-1", "Rule", "Old wording.")],
    );
    write_title(
        &overlap_root,
        second.rid,
        &[section_row(&second, 1, "80-1", "Rule", "New wording.")],
    );
    let (code, out, err) = diff_json(&overlap_root, first.rid, "80-1", "2099-07-10", "2099-08-15");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains("2 compilations of C2099A00080 overlap"),
        "{err}"
    );

    let missing_end = CompilationSpec {
        rid: "C2099A00081",
        title_name: "Sample Ambiguous End Act 2099",
        number: "1",
        start: "2099-01-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let bad_index = build_index(
        dir.path(),
        "q08_missing_end",
        &missing_end,
        &[section_row(
            &missing_end,
            1,
            "81-1",
            "Rule",
            "Ambiguous text.",
        )],
        Some(false),
    );
    let (code, out, err) = run_fadden(&[
        "search",
        "query",
        &bad_index,
        "ambiguous",
        "--as-at",
        "2099-07-10",
    ]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.contains("current_version_start is not a YYYY-MM-DD date"),
        "{err}"
    );

    // Outcome 8b (2099-07-15): disagreeing row metadata in one compilation and impossible
    // versionStart > retrieved both fail closed.
    let disagree_root = dir.path().join("disagree");
    let c_a = CompilationSpec {
        rid: "C2099A00082",
        title_name: "Sample Conflict Act 2099",
        number: "1",
        start: "2099-01-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let c_b = CompilationSpec {
        retrieved: "2099-09-02",
        ..c_a
    };
    write_title(
        &disagree_root,
        c_a.rid,
        &[
            section_row(&c_a, 1, "82-1", "First", "First row."),
            section_row(&c_b, 2, "82-2", "Second", "Second row."),
        ],
    );
    let (code, out, err) = diff_json(&disagree_root, c_a.rid, "82-1", "2099-07-15", "2099-08-01");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("rows disagree on retrieved"), "{err}");

    let impossible = CompilationSpec {
        rid: "C2099A00083",
        title_name: "Sample Impossible Dates Act 2099",
        number: "1",
        start: "2099-10-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let err = as_at::classify(&manifest_entry(&impossible, Some(true)), "2099-07-15").unwrap_err();
    assert!(err.is_value(), "{err}");
    assert!(
        err.to_string().contains("versionStart is after retrieved"),
        "{err}"
    );
}

/// Question 9 (outcomes 17 and 18): dates outside verified coverage (before start and after retrieval) refuse.
#[test]
fn q09_date_outside_verified_coverage() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let spec = CompilationSpec {
        rid: "C2099A00090",
        title_name: "Sample Excise Act 2099",
        number: "1",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-08-01",
    };
    let rows = [section_row(
        &spec,
        1,
        "90-1",
        "Excise duty",
        "Excise duty is payable on covered goods.",
    )];
    write_title(&root, spec.rid, &rows);
    let index = build_index(dir.path(), "q09", &spec, &rows, None);
    let conn = search::open_index(&index).unwrap();

    // Outcome 9a: 2099-06-30 is before verified compilation coverage.
    let early =
        search::query_as_at(&conn, &["excise".into()], Some(spec.rid), 10, "2099-06-30").unwrap();
    assert!(early.hits.is_empty());
    let ref_early = as_value(&early.refusals[0]);
    assert_eq!(ref_early["as_at"]["status"], BEFORE_COMPILATION);
    assert_eq!(
        ref_early["as_at"]["next_step"],
        "read the Register's earlier compilations"
    );
    let (code, out, err) = diff_json(&root, spec.rid, "90-1", "2099-06-30", "2099-07-15");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("in force on 2099-06-30"), "{err}");

    // Outcome 9b: 2099-08-02 is after the build's retrieval date (outside verified coverage).
    let late =
        search::query_as_at(&conn, &["excise".into()], Some(spec.rid), 10, "2099-08-02").unwrap();
    assert!(late.hits.is_empty());
    let ref_late = as_value(&late.refusals[0]);
    assert_eq!(ref_late["as_at"]["status"], AFTER_RETRIEVAL);
    assert_eq!(
        ref_late["as_at"]["next_step"],
        "run check_current and read the Register"
    );
    let (code, out, err) = diff_json(&root, spec.rid, "90-1", "2099-07-15", "2099-08-02");
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("in force on 2099-08-02"), "{err}");
}

/// Question 10 (outcomes 19 and 20): unchanged provision across versions carries version-specific provenance.
#[test]
fn q10_unchanged_provision_across_versions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    let c40 = CompilationSpec {
        rid: "C2099A00100",
        title_name: "Sample Core Deduction Act 2099",
        number: "40",
        start: "2099-01-01",
        superseded_from: Some("2099-07-01"),
        retrieved: "2099-09-01",
    };
    let c41 = CompilationSpec {
        rid: "C2099A00100",
        title_name: "Sample Core Deduction Act 2099",
        number: "41",
        start: "2099-07-01",
        superseded_from: None,
        retrieved: "2099-09-01",
    };
    let unchanged = "You can deduct from your assessable income any loss or outgoing.";
    let c40_rows = [
        section_row(&c40, 1, "8-1", "General deductions", unchanged),
        section_row(&c40, 2, "8-5", "Specific deductions", "Old specific list."),
    ];
    let c41_rows = [
        section_row(&c41, 1, "8-1", "General deductions", unchanged),
        section_row(
            &c41,
            2,
            "8-5",
            "Specific deductions",
            "Updated specific list.",
        ),
    ];
    write_title(
        &root.join("compilations").join("2099-03-01"),
        c40.rid,
        &c40_rows,
    );
    write_title(&root, c41.rid, &c41_rows);
    let idx40 = build_index(dir.path(), "q10_c40", &c40, &c40_rows, None);
    let idx41 = build_index(dir.path(), "q10_c41", &c41, &c41_rows, None);
    let conn40 = search::open_index(&idx40).unwrap();
    let conn41 = search::open_index(&idx41).unwrap();

    let (code, out, err) = diff_json(&root, c40.rid, "8-1", "2099-03-01", "2099-08-01");
    assert_eq!((code, err.as_str()), (0, ""));
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["same_compilation"], false);
    assert_eq!(report["heading_changed"], false);
    assert_eq!(report["lines"], json!([{"op": " ", "text": unchanged}]));

    // Outcome 10a: on 2099-03-01, unchanged s 8-1 returns compilation 40's provenance and window.
    assert_eq!(report["from"]["compilation_number"], "40");
    assert_eq!(report["from"]["compilation_date"], "2099-01-01");
    assert_eq!(report["from"]["superseded_from"], "2099-07-01");
    assert_eq!(report["from"]["row_id"], "C2099A00100:0001:8-1");
    let hit40 = as_value(
        &search::query_as_at(
            &conn40,
            &["assessable".into()],
            Some(c40.rid),
            10,
            "2099-03-01",
        )
        .unwrap()
        .hits[0],
    );
    assert_eq!(hit40["compilation_number"], "40");
    assert_eq!(hit40["compilation_date"], "2099-01-01");
    assert_eq!(hit40["as_at"]["superseded_from"], "2099-07-01");
    assert_eq!(hit40["as_at"]["status"], CAPTURED);

    // Outcome 10b: on 2099-08-01, unchanged s 8-1 returns compilation 41's provenance and window.
    assert_eq!(report["to"]["compilation_number"], "41");
    assert_eq!(report["to"]["compilation_date"], "2099-07-01");
    assert_eq!(report["to"]["superseded_from"], Value::Null);
    assert_eq!(report["to"]["row_id"], "C2099A00100:0001:8-1");
    let hit41 = as_value(
        &search::query_as_at(
            &conn41,
            &["assessable".into()],
            Some(c41.rid),
            10,
            "2099-08-01",
        )
        .unwrap()
        .hits[0],
    );
    assert_eq!(hit41["compilation_number"], "41");
    assert_eq!(hit41["compilation_date"], "2099-07-01");
    assert_eq!(hit41["as_at"]["superseded_from"], Value::Null);
    assert_eq!(hit41["as_at"]["status"], CAPTURED);
}
