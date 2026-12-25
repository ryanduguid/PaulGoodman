// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden check_current`: ported from CheckCurrentTests in
//! tests/corpus/test_pipeline_paths.py, StalenessBucketTests and
//! CheckCurrentStatusTests in tests/corpus/test_regressions.py and the
//! check_current cases of tests/corpus/test_output_security.py, with scripted
//! responses and no network traffic. The Python module stays (finalize ships
//! it), so those Python tests stay too.
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tax_radar_au::fadden::http::Failure;
use tax_radar_au::fadden::{Run, check_current};

#[path = "support/script.rs"]
mod script;
use script::Script;

/// A source checkout: its module directory and the corpus root under it.
struct Checkout {
    _dir: tempfile::TempDir,
    module: PathBuf,
    corpus: PathBuf,
}

fn checkout() -> Checkout {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("proj");
    let module = project.join("fadden");
    let corpus = project.join("corpus");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::create_dir_all(&corpus).unwrap();
    std::fs::write(project.join("pyproject.toml"), "x\n").unwrap();
    std::fs::write(project.join("VERSION"), "x\n").unwrap();
    Checkout {
        _dir: dir,
        module,
        corpus,
    }
}

fn sources(at: &Path, titles: &Value) {
    let doc = json!({"retrieved": "2099-06-01", "titles": titles});
    std::fs::write(at.join("sources.json"), doc.to_string()).unwrap();
}

fn title(number: u32, collection: &str) -> Value {
    json!({"register_id": format!("C2099A{number:05}"), "name": format!("Synthetic Act {number}"),
           "collection": collection, "compilation_number": "1",
           "compilation_date": "2099-01-01"})
}

fn unchanged(number: u32) -> Value {
    json!({"titleId": format!("C2099A{number:05}"), "start": "2099-01-01T00:00:00",
           "compilationNumber": "1", "registerId": "C2099C00001", "status": "InForce"})
}

fn with(row: Value, field: &str, value: Value) -> Value {
    let mut row = row;
    row[field] = value;
    row
}

fn answer(rows: &[Value]) -> Result<String, Failure> {
    Ok(json!({"value": rows}).to_string())
}

/// A failed `fetch_json`: every one of its 3 attempts fails.
fn failed() -> Vec<Result<String, Failure>> {
    vec![Err(Failure::Transport("URLError".into())); 3]
}

fn check(
    module: &Path,
    bodies: Vec<Result<String, Failure>>,
    argv: &[&str],
) -> (Result<(), String>, String, Vec<String>) {
    let mut http = Script {
        bodies,
        ..Script::default()
    };
    let mut run = Run::default();
    let argv: Vec<String> = argv.iter().map(|a| (*a).to_string()).collect();
    let result = check_current::run(&mut http, &module.to_string_lossy(), &argv, &mut run)
        .map_err(|e| format!("{}: {e}", e.class()));
    (result, String::from_utf8(run.stdout).unwrap(), http.events)
}

fn one(responses: Vec<Result<String, Failure>>) -> (String, Vec<String>) {
    let c = checkout();
    sources(&c.corpus, &json!([title(1, "LegislativeInstrument")]));
    let (result, stdout, events) = check(&c.module, responses, &[]);
    result.unwrap();
    (stdout, events)
}

#[test]
fn every_outcome_is_reported_in_its_own_bucket() {
    let c = checkout();
    let titles: Vec<Value> = (1..=25).map(|n| title(n, "Act")).collect();
    sources(&c.corpus, &json!(titles));
    let mut bodies = failed();
    bodies.extend([
        answer(&[]),
        answer(&[json!({"titleId": "C2099A00002", "start": "2098-01-01"})]),
        answer(&[]),
    ]);
    bodies.extend(failed());
    bodies.extend([answer(&[]), answer(&[])]);
    bodies.push(answer(&[with(unchanged(5), "start", json!("2099-02-30"))]));
    bodies.push(answer(&[with(
        with(unchanged(6), "compilationNumber", json!("2")),
        "registerId",
        json!("C2099C00002"),
    )]));
    bodies.extend((7..=25).map(|n| answer(&[unchanged(n)])));
    let (result, stdout, _) = check(&c.module, bodies, &[]);
    result.unwrap();
    assert!(stdout.contains("Roughly 1 minutes."), "{stdout}");
    assert!(stdout.contains("  checked 25/25\n"), "{stdout}");
    assert!(stdout.contains(
        "unchanged: 19   superseded: 1   no compilation published: 0   no longer in force: 1   lookup failed: 4"
    ));
    assert!(stdout.contains(
        "SUPERSEDED, re-download these:\n  C2099A00006  comp 1 (2099-01-01) -> comp 2 (2099-01-01)  Synthetic Act 6\n"
    ));
    let failed: Vec<&str> = stdout
        .split("LOOKUP FAILED:\n")
        .nth(1)
        .unwrap()
        .lines()
        .collect();
    let ids: Vec<&str> = failed.iter().map(|l| &l[2..13]).collect();
    assert_eq!(
        ids,
        ["C2099A00001", "C2099A00003", "C2099A00004", "C2099A00005"]
    );
    assert!(stdout.contains("NO LONGER IN FORCE"));
    assert!(stdout.contains("  C2099A00002  Act                    Synthetic Act 2\n"));
}

#[test]
fn a_collection_argument_narrows_the_check() {
    let c = checkout();
    sources(
        &c.corpus,
        &json!([title(1, "Act"), title(2, "LegislativeInstrument")]),
    );
    let (result, stdout, events) = check(&c.module, vec![answer(&[unchanged(1)])], &["Act"]);
    result.unwrap();
    assert!(stdout.contains("Checking 1 titles against the Register."));
    assert!(stdout.contains("unchanged: 1"));
    assert_eq!(events.len(), 2, "{events:?}");
}

#[test]
fn a_collection_with_no_titles_stops_before_any_lookup() {
    let c = checkout();
    sources(&c.corpus, &json!([title(1, "Act")]));
    let (result, stdout, events) = check(&c.module, vec![], &["Gazette", "ignored"]);
    result.unwrap();
    assert_eq!(stdout, "No titles in collection 'Gazette'.\n");
    assert!(events.is_empty());
    // An empty argument is no filter at all, as in Python.
    let (_, stdout, _) = check(&c.module, vec![answer(&[unchanged(1)])], &[""]);
    assert!(stdout.contains("unchanged: 1"));
}

#[test]
fn a_current_version_with_no_document_is_its_own_bucket() {
    // Filed under "re-download these" it sends the reader at a URL that
    // answers 404: the compilation does not exist yet.
    let row = json!({"titleId": "C2099A00001", "start": "2026-07-01T00:00:00Z",
                     "compilationNumber": "5", "registerId": null});
    let (out, _) = one(vec![answer(&[row])]);
    assert!(out.contains("no compilation published: 1"));
    assert!(out.contains("NO COMPILATION PUBLISHED"));
    assert!(
        out.contains(
            "  C2099A00001  holds 2099-01-01, in force since 2026-07-01  Synthetic Act 1\n"
        )
    );
    assert!(!out.contains("SUPERSEDED, re-download these"));
    assert!(out.contains("superseded: 0"));
}

#[test]
fn a_published_later_compilation_is_reported_as_superseded() {
    let row = json!({"titleId": "C2099A00001", "start": "2026-07-01T00:00:00Z",
                     "compilationNumber": "5", "registerId": "F2026C00099"});
    let (out, _) = one(vec![answer(&[row])]);
    assert!(out.contains("superseded: 1"));
    assert!(out.contains("SUPERSEDED, re-download these"));
    assert!(out.contains("no compilation published: 0"));
}

#[test]
fn a_failed_current_lookup_is_not_inferred_from_history() {
    let mut bodies = failed();
    bodies.push(answer(&[json!({"titleId": "C2099A00001"})]));
    let (out, events) = one(bodies);
    let requests: Vec<&String> = events.iter().filter(|e| e.starts_with("GET")).collect();
    assert_eq!(requests.len(), 3, "{events:?}");
    assert!(requests.iter().all(|r| r.contains("isCurrent")));
    assert!(out.contains("no longer in force: 0"));
    assert!(out.contains("lookup failed: 1"));
}

#[test]
fn a_wrong_title_response_is_a_lookup_failure() {
    let row = json!({"titleId": "F9999L99999", "start": "2026-07-01T00:00:00Z",
                     "compilationNumber": "5", "registerId": "F2026C00099"});
    let (out, events) = one(vec![answer(&[row])]);
    assert!(out.contains("no longer in force: 0"));
    assert!(out.contains("lookup failed: 1"));
    assert_eq!(events.iter().filter(|e| e.starts_with("GET")).count(), 1);
}

#[test]
fn a_title_with_history_but_no_current_version_is_no_longer_in_force() {
    let (out, events) = one(vec![
        answer(&[]),
        answer(&[json!({"titleId": "C2099A00001"})]),
    ]);
    assert!(out.contains("no longer in force: 1"));
    assert!(out.contains("NO LONGER IN FORCE"));
    assert!(out.contains("lookup failed: 0"));
    // The history query drops only the isCurrent filter; each lookup waits.
    assert_eq!(
        events,
        [
            "GET https://api.prod.legislation.gov.au/v1/versions?$top=1&$filter=titleId%20eq%20%27C2099A00001%27%20and%20isCurrent%20eq%20true&$select=titleId,start,compilationNumber,registerId,status",
            "GET https://api.prod.legislation.gov.au/v1/versions?$top=1&$filter=titleId%20eq%20%27C2099A00001%27&$select=titleId,start,compilationNumber,registerId,status",
            "sleep 1.5",
            "sleep 1.5",
        ]
    );
}

#[test]
fn an_unchanged_current_version_stays_out_of_action_buckets() {
    let row = json!({"titleId": "C2099A00001", "start": "2099-01-01T00:00:00Z",
                     "compilationNumber": "1", "registerId": "F2025C00042"});
    let (out, _) = one(vec![answer(&[row])]);
    assert!(out.ends_with(
        "\nunchanged: 1   superseded: 0   no compilation published: 0   no longer in force: 0   lookup failed: 0\n"
    ));
}

#[test]
fn a_repealed_current_row_is_reported_as_no_longer_in_force() {
    // The shape of a public API record for a repealed instrument: isCurrent
    // true, status Repealed and no document id. Read compilation-first it
    // looked like a compilation the Register had yet to publish.
    let row = json!({"titleId": "C2099A00001", "start": "2026-08-12T00:00:00Z",
                     "compilationNumber": null, "registerId": null,
                     "isCurrent": true, "status": "Repealed"});
    let (out, _) = one(vec![answer(&[row])]);
    assert!(out.contains("no longer in force: 1"));
    assert!(out.contains("no compilation published: 0"));
    assert!(out.contains("  C2099A00001  LegislativeInstrument  Synthetic Act 1\n"));
    assert!(!out.contains("NO COMPILATION PUBLISHED"));
}

#[test]
fn an_in_force_row_without_a_document_is_still_an_unpublished_compilation() {
    let row = json!({"titleId": "C2099A00001", "start": "2026-08-12T00:00:00Z",
                     "compilationNumber": null, "registerId": null,
                     "isCurrent": true, "status": "InForce"});
    let (out, events) = one(vec![answer(&[row])]);
    assert!(out.contains("no compilation published: 1"));
    assert!(out.contains("no longer in force: 0"));
    assert!(out.contains("NO COMPILATION PUBLISHED"));
    assert!(events[0].contains("compilationNumber,registerId,status"));
}

#[test]
fn an_unreadable_version_is_a_lookup_failure_and_waits_once() {
    let row = json!({"titleId": "C2099A00001", "start": "2099-01-01T00:00:00+00:99",
                     "compilationNumber": "1", "registerId": "C2099C00001"});
    let (out, events) = one(vec![answer(&[row])]);
    assert!(out.contains("lookup failed: 1"));
    assert_eq!(events.iter().filter(|e| *e == "sleep 1.5").count(), 1);
}

#[test]
fn filter_injection_is_refused_before_requesting() {
    let c = checkout();
    sources(
        &c.corpus,
        &json!([{"register_id": "C2099A00001' or isCurrent eq true"}]),
    );
    let (result, _, events) = check(&c.module, vec![], &[]);
    assert_eq!(
        result.unwrap_err(),
        "ValueError: invalid Federal Register identifier"
    );
    assert!(events.is_empty());
}

#[test]
fn installed_locations_are_refused_before_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    let module = dir.path().join("fadden");
    let (result, stdout, events) = check(&module, vec![], &[]);
    assert!(
        result
            .unwrap_err()
            .starts_with("RuntimeError: corpus stages require a source checkout")
    );
    assert!(stdout.is_empty() && events.is_empty());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_sources_file_linked_outside_the_corpus_is_refused() {
    let c = checkout();
    let project = c.corpus.parent().unwrap();
    sources(project, &json!([title(1, "Act")]));
    std::os::unix::fs::symlink(project.join("sources.json"), c.corpus.join("sources.json"))
        .unwrap();
    let (result, stdout, events) = check(&c.module, vec![], &[]);
    assert_eq!(
        result.unwrap_err(),
        "ValueError: path escapes the corpus root"
    );
    assert!(stdout.is_empty() && events.is_empty());
}

#[test]
fn a_checkout_reads_its_corpus_and_a_shipped_copy_its_own_directory() {
    let c = checkout();
    sources(&c.corpus, &json!([title(1, "Act")]));
    let (_, stdout, _) = check(&c.module, vec![answer(&[unchanged(1)])], &[]);
    assert!(stdout.contains("Checking 1 titles"));
    // finalize's layout: sources.json beside the module wins over the checkout's.
    sources(&c.module, &json!([title(1, "Act"), title(2, "Act")]));
    let (_, stdout, _) = check(&c.module, vec![], &["Gazette"]);
    assert_eq!(stdout, "No titles in collection 'Gazette'.\n");
    let (_, stdout, _) = check(&c.module, vec![], &[]);
    assert!(stdout.contains("Checking 2 titles"));
}

#[test]
fn malformed_sources_raise_what_python_raises() {
    let c = checkout();
    let cases: [(Value, &str); 6] = [
        (
            json!([]),
            "AttributeError: 'list' object has no attribute 'get'",
        ),
        (
            json!({"titles": [title(1, "Act")]}),
            "KeyError: 'retrieved'",
        ),
        (json!({"retrieved": "x"}), "KeyError: 'acts'"),
        (
            json!({"retrieved": "x", "titles": 5}),
            "TypeError: object of type 'int' has no len()",
        ),
        (
            json!({"retrieved": "x", "titles": {"a": 1}}),
            "TypeError: string indices must be integers, not 'str'",
        ),
        (
            json!({"retrieved": "x", "titles": "ab"}),
            "TypeError: string indices must be integers, not 'str'",
        ),
    ];
    for (doc, error) in cases {
        std::fs::write(c.corpus.join("sources.json"), doc.to_string()).unwrap();
        let (result, _, events) = check(&c.module, vec![], &[]);
        assert_eq!(result.unwrap_err(), error);
        assert!(events.is_empty());
    }
    std::fs::write(
        c.corpus.join("sources.json"),
        r#"{"retrieved": "x", "titles": ["a"]}"#,
    )
    .unwrap();
    let (result, _, _) = check(&c.module, vec![], &["Act"]);
    assert_eq!(
        result.unwrap_err(),
        "AttributeError: 'str' object has no attribute 'get'"
    );
    std::fs::write(c.corpus.join("sources.json"), "{").unwrap();
    let (result, _, _) = check(&c.module, vec![], &[]);
    assert!(
        result
            .unwrap_err()
            .starts_with("json.decoder.JSONDecodeError: ")
    );
    std::fs::remove_file(c.corpus.join("sources.json")).unwrap();
    let (result, _, _) = check(&c.module, vec![], &[]);
    assert!(result.unwrap_err().starts_with("FileNotFoundError: "));
}

#[test]
fn the_legacy_acts_key_and_odd_fields_print_as_python_does() {
    let c = checkout();
    let doc = json!({"retrieved": ["2099"], "titles": [], "acts": [
        {"register_id": "C2099A00001", "name": ["a", "b"], "collection": "Act",
         "compilation_number": 4, "compilation_date": "2099-01-01"},
        {"register_id": "C2099A00002", "name": "N".repeat(70), "collection": "",
         "compilation_number": "1", "compilation_date": "2099-01-01"},
        {"register_id": "C2099A00003", "name": "Gone", "collection": null},
    ]});
    std::fs::write(c.corpus.join("sources.json"), doc.to_string()).unwrap();
    let mut bodies = vec![answer(&[with(unchanged(1), "compilationNumber", json!(5))])];
    bodies.extend(failed());
    bodies.extend([answer(&[]), answer(&[json!({"titleId": "C2099A00003"})])]);
    let (result, out, _) = check(&c.module, bodies, &[]);
    result.unwrap();
    assert!(out.starts_with(
        "Built ['2099']. Checking 3 titles against the Register.  Roughly 1 minutes.\n\n"
    ));
    assert!(
        out.contains("  C2099A00001  comp 4 (2099-01-01) -> comp 5 (2099-01-01)  ['a', 'b']\n")
    );
    assert!(out.contains(&format!("  C2099A00002  {}\n", "N".repeat(60))));
    assert!(out.contains("  C2099A00003  -                      Gone\n"));
    // A number recorded as an int still matches the Register's string.
    let row = with(unchanged(1), "compilationNumber", json!("4"));
    let (_, out, _) = check(
        &c.module,
        vec![answer(&[row]), answer(&[]), answer(&[])],
        &["Act"],
    );
    assert!(out.contains("unchanged: 1"));
}

#[test]
fn a_missing_field_fails_where_python_reads_it() {
    let c = checkout();
    // Read in the loop: an unchanged number compares the date.
    sources(
        &c.corpus,
        &json!([{"register_id": "C2099A00001", "compilation_number": "1"}]),
    );
    let (result, _, _) = check(&c.module, vec![answer(&[unchanged(1)])], &[]);
    assert_eq!(result.unwrap_err(), "KeyError: 'compilation_date'");
    // Read only for the summary: a changed number skips the date until then.
    for (row, error) in [
        (
            with(unchanged(1), "compilationNumber", json!("2")),
            "KeyError: 'compilation_date'",
        ),
        (
            with(
                with(unchanged(1), "compilationNumber", json!("2")),
                "registerId",
                Value::Null,
            ),
            "KeyError: 'compilation_date'",
        ),
    ] {
        let (result, out, _) = check(&c.module, vec![answer(&[row])], &[]);
        assert_eq!(result.unwrap_err(), error);
        assert!(out.contains("lookup failed: 0"));
    }
    sources(
        &c.corpus,
        &json!([{"register_id": "C2099A00001", "compilation_number": "1",
                                "compilation_date": "2099-01-01"}]),
    );
    let row = with(unchanged(1), "compilationNumber", json!("2"));
    let (result, _, _) = check(&c.module, vec![answer(&[row])], &[]);
    assert_eq!(result.unwrap_err(), "KeyError: 'name'");
}

#[test]
fn a_name_stdout_cannot_encode_stops_the_summary() {
    let c = checkout();
    // A lone surrogate surrogateescape cannot map, as json.loads reads one.
    let doc = r#"{"retrieved": "x", "titles": [{"register_id": "C2099A00001", "name": "\ud800"}]}"#;
    std::fs::write(c.corpus.join("sources.json"), doc).unwrap();
    let (result, _, _) = check(&c.module, failed(), &[]);
    assert!(result.unwrap_err().starts_with("UnicodeEncodeError: "));
}

#[test]
fn flush_keeps_output_collected_outside_the_binary() {
    let mut run = Run::default();
    run.print("kept");
    run.flush();
    assert_eq!(run.stdout, b"kept\n");
}

/// The binary's own stage, run where no lookup happens.
#[test]
fn the_binary_runs_the_stage_with_python_exit_statuses() {
    let c = checkout();
    sources(&c.corpus, &json!([title(1, "Act")]));
    let run = |module: &Path, argv: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_fadden"))
            .arg("check_current")
            .args(argv)
            .env("FADDEN_MODULE_DIR", module)
            .output()
            .unwrap()
    };
    let out = run(&c.module, &["Gazette"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n"),
        "No titles in collection 'Gazette'.\n"
    );
    let installed = tempfile::tempdir().unwrap();
    let out = run(&installed.path().join("fadden"), &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("RuntimeError: corpus stages require")
    );
    let missing_dir = run(&c.module, &["--corpus-dir"]);
    assert_eq!(missing_dir.status.code(), Some(2));
    let empty_dir = run(&c.module, &["--corpus-dir="]);
    assert_eq!(empty_dir.status.code(), Some(2));
    let nonexistent = run(
        &c.module,
        &["--corpus-dir", &c.corpus.join("missing").to_string_lossy()],
    );
    assert_eq!(nonexistent.status.code(), Some(2));
    let no_sources = tempfile::tempdir().unwrap();
    let missing_sources = run(
        &c.module,
        &["--corpus-dir", &no_sources.path().to_string_lossy()],
    );
    assert_eq!(missing_sources.status.code(), Some(2));
    let unknown_flag = run(&c.module, &["--bogus"]);
    assert_eq!(unknown_flag.status.code(), Some(2));
    let dup_dir = run(
        &c.module,
        &[
            "--corpus-dir",
            &c.corpus.to_string_lossy(),
            "--corpus-dir",
            &c.corpus.to_string_lossy(),
        ],
    );
    assert_eq!(dup_dir.status.code(), Some(2));
    let extra_pos = run(&c.module, &[&c.corpus.to_string_lossy(), "Act", "extra"]);
    assert_eq!(extra_pos.status.code(), Some(2));
}

fn check_status(
    module: &Path,
    bodies: Vec<Result<String, Failure>>,
    argv: &[&str],
) -> (Result<i32, String>, String) {
    let mut http = Script {
        bodies,
        ..Script::default()
    };
    let mut run = Run::default();
    let argv: Vec<String> = argv.iter().map(|a| (*a).to_string()).collect();
    let result = check_current::run_status(&mut http, &module.to_string_lossy(), &argv, &mut run)
        .map_err(|e| format!("{}: {e}", e.class()));
    (result, String::from_utf8(run.stdout).unwrap())
}

#[test]
fn explicit_corpus_dir_reports_superseded_and_exits_nonzero_or_zero_when_current() {
    let dir = tempfile::tempdir().unwrap();
    let dist = dir.path().join("dist");
    std::fs::create_dir(&dist).unwrap();
    sources(
        &dist,
        &json!([title(1, "Act"), title(2, "LegislativeInstrument")]),
    );
    let dist_arg = dist.to_str().unwrap();
    let unused_module = dir.path().join("unused");

    // Positional directory with one superseded title exits 1 and names it.
    let stale_row = json!({
        "titleId": "C2099A00001",
        "start": "2099-09-01T00:00:00Z",
        "compilationNumber": "2",
        "registerId": "C2099C00002",
        "status": "InForce",
    });
    let (status, out) = check_status(
        &unused_module,
        vec![answer(&[stale_row]), answer(&[unchanged(2)])],
        &[dist_arg],
    );
    assert_eq!(status.unwrap(), 1, "{out}");
    assert!(out.contains("SUPERSEDED, re-download these:"), "{out}");
    assert!(
        out.contains("C2099A00001  comp 1 (2099-01-01) -> comp 2 (2099-09-01)  Synthetic Act 1"),
        "{out}"
    );

    // --corpus-dir with unpublished compilation exits 1 and names it.
    let unpublished_row = json!({
        "titleId": "C2099A00001",
        "start": "2099-09-01T00:00:00Z",
        "compilationNumber": "2",
        "registerId": null,
        "status": "InForce",
    });
    let (status, out) = check_status(
        &unused_module,
        vec![answer(&[unpublished_row]), answer(&[unchanged(2)])],
        &["--corpus-dir", dist_arg],
    );
    assert_eq!(status.unwrap(), 1, "{out}");
    assert!(out.contains("NO COMPILATION PUBLISHED"), "{out}");
    assert!(out.contains("C2099A00001"), "{out}");

    // --corpus-dir=<path> with all current titles exits 0.
    let equals_arg = format!("--corpus-dir={dist_arg}");
    let (status, out) = check_status(
        &unused_module,
        vec![answer(&[unchanged(1)]), answer(&[unchanged(2)])],
        &[equals_arg.as_str()],
    );
    assert_eq!(status.unwrap(), 0, "{out}");
    assert!(out.contains("unchanged: 2"), "{out}");

    // Collection filter works alongside positional corpus directory.
    let (status, out) = check_status(
        &unused_module,
        vec![answer(&[unchanged(1)])],
        &[dist_arg, "Act"],
    );
    assert_eq!(status.unwrap(), 0, "{out}");
    assert!(out.contains("unchanged: 1"), "{out}");

    // main_with exits 1 on superseded title with --corpus-dir and 0 when current.
    let stale_row_main = json!({
        "titleId": "C2099A00001",
        "start": "2099-09-01T00:00:00Z",
        "compilationNumber": "2",
        "registerId": "C2099C00002",
        "status": "InForce",
    });
    let mut http_stale = Script {
        bodies: vec![answer(&[stale_row_main]), answer(&[unchanged(2)])],
        ..Script::default()
    };
    let mut run_stale = Run::default();
    let argv_stale = ["--corpus-dir".to_string(), dist_arg.to_string()];
    let code = check_current::main_with(
        &mut http_stale,
        &unused_module.to_string_lossy(),
        &argv_stale,
        &mut run_stale,
    )
    .unwrap();
    assert_eq!(code, 1);
    assert!(
        String::from_utf8(run_stale.stdout)
            .unwrap()
            .contains("C2099A00001")
    );
}
