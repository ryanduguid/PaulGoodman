// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden versions`: ported from tests/corpus/test_version_batches.py and the versions cases of
//! tests/corpus/test_regressions.py, with scripted responses and no network traffic.
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tax_radar_au::fadden::http::{Failure, Http, Request, Response};
use tax_radar_au::fadden::{Exc, Run, versions};

/// Answers each request from `answer`; requests and waits are recorded in order.
struct Script<F: FnMut(&str) -> Result<String, Failure>> {
    answer: F,
    events: Vec<String>,
}

impl<F: FnMut(&str) -> Result<String, Failure>> Http for Script<F> {
    fn get(
        &mut self,
        url: &str,
        _limit: Option<usize>,
        _request: &mut Request,
    ) -> Result<Response, Failure> {
        self.events.push(format!("GET {url}"));
        (self.answer)(url).map(|body| Response {
            url: url.into(),
            content_type: "application/json".into(),
            body: body.into_bytes(),
        })
    }
    fn sleep(&mut self, seconds: f64) {
        self.events.push(format!("sleep {seconds}"));
    }
    fn today(&mut self) -> String {
        "2099-02-01".into()
    }
}

struct Checkout {
    _dir: tempfile::TempDir,
    module: PathBuf,
}

fn checkout(titles: &Value) -> Checkout {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("proj");
    let module = project.join("fadden");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(project.join("pyproject.toml"), "x\n").unwrap();
    std::fs::write(project.join("VERSION"), "x\n").unwrap();
    std::fs::write(module.join("titles_all.json"), titles.to_string()).unwrap();
    Checkout { _dir: dir, module }
}

fn rid(n: usize) -> String {
    format!("C2099A{n:05}")
}

/// `n` principal titles, named so that sorting keeps their numeric order.
fn titles(n: usize) -> Value {
    Value::Array(
        (1..=n)
            .map(|i| json!({"id": rid(i), "name": format!("Act {i:04}"), "isPrincipal": true, "collection": "Act"}))
            .collect(),
    )
}

fn row(id: &str) -> Value {
    json!({"titleId": id, "start": "2026-07-01", "compilationNumber": "3", "registerId": "C2099C00001"})
}

/// The title ids a versions URL asks for, in order.
fn asked(url: &str) -> Vec<String> {
    url.match_indices("titleId%20eq%20%27")
        .map(|(at, m)| url[at + m.len()..at + m.len() + 11].to_string())
        .collect()
}

/// A complete, valid answer for whatever titles the URL asks for; the probe gets one row.
fn complete(url: &str) -> Result<String, Failure> {
    let ids = asked(url);
    Ok(json!({"value": ids.iter().map(|id| row(id)).collect::<Vec<_>>()}).to_string())
}

fn run<F: FnMut(&str) -> Result<String, Failure>>(
    script: &mut Script<F>,
    module: &Path,
) -> (Result<(), Exc>, String) {
    let mut out = Run::default();
    let result = versions::run(script, module.to_str().unwrap(), &mut out);
    (result, String::from_utf8_lossy(&out.stdout).into_owned())
}

fn calls<F: FnMut(&str) -> Result<String, Failure>>(script: &Script<F>) -> (usize, usize) {
    let gets = script
        .events
        .iter()
        .filter(|e| e.starts_with("GET "))
        .count();
    let sleeps = script.events.iter().filter(|e| *e == "sleep 1.5").count();
    (gets, sleeps)
}

#[test]
fn a_946_title_workload_uses_120_calls_and_119_pauses() {
    let co = checkout(&titles(946));
    let mut s = Script {
        answer: complete,
        events: Vec::new(),
    };
    let (result, _) = run(&mut s, &co.module);
    assert!(result.is_ok());
    // One probe and 119 batches of up to 8; a pause follows each batch.
    assert_eq!(calls(&s), (120, 119));
    let resolved: Value = serde_json::from_str(
        &std::fs::read_to_string(co.module.join("acts_resolved.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(resolved.as_array().unwrap().len(), 946);
    assert_eq!(resolved[0]["versionStart"], "2026-07-01");
    assert_eq!(resolved[0]["compilationRegisterId"], "C2099C00001");
}

#[test]
fn group_boundaries_and_the_exact_singleton_url() {
    let co = checkout(&titles(9));
    let mut s = Script {
        answer: complete,
        events: Vec::new(),
    };
    assert!(run(&mut s, &co.module).0.is_ok());
    let gets: Vec<&String> = s.events.iter().filter(|e| e.starts_with("GET ")).collect();
    assert_eq!(asked(gets[1]).len(), 8);
    assert!(gets[1].contains("$top=9&"), "{}", gets[1]);
    assert_eq!(
        gets[2].as_str(),
        "GET https://api.prod.legislation.gov.au/v1/versions?$top=1&$filter=titleId%20eq%20%27C2099A00009%27%20and%20isCurrent%20eq%20true&$select=titleId,start,compilationNumber,registerId"
    );
}

#[test]
fn an_unavailable_batch_switches_to_singletons_for_the_rest_of_the_run() {
    let co = checkout(&titles(17));
    let mut first_batch = true;
    let mut s = Script {
        answer: |url: &str| {
            if asked(url).len() == 8 && first_batch {
                // fetch_json gives up after 3 attempts.
                if url.contains("C2099A00008") {
                    return Err(Failure::Status(503));
                }
            }
            if asked(url).len() == 1 && url.contains("C2099A00001") {
                first_batch = false;
            }
            complete(url)
        },
        events: Vec::new(),
    };
    let (result, stdout) = run(&mut s, &co.module);
    assert!(result.is_ok());
    assert!(stdout.contains("!! version batch unavailable; switching to single-title lookups\n"));
    // Probe, 3 failed attempts at the first batch, then 17 singletons.
    let gets: Vec<&String> = s.events.iter().filter(|e| e.starts_with("GET ")).collect();
    assert_eq!(gets.len(), 1 + 3 + 17);
    assert!(gets[4..].iter().all(|g| asked(g).len() == 1));
}

#[test]
fn an_ambiguous_group_is_retried_singly_and_batching_resumes() {
    let co = checkout(&titles(16));
    let mut s = Script {
        answer: |url: &str| {
            let ids = asked(url);
            if ids.len() == 8 && ids[0] == rid(1) {
                // One title missing from its batch: valid but ambiguous.
                return Ok(
                    json!({"value": ids[1..].iter().map(|id| row(id)).collect::<Vec<_>>()})
                        .to_string(),
                );
            }
            complete(url)
        },
        events: Vec::new(),
    };
    let (result, stdout) = run(&mut s, &co.module);
    assert!(result.is_ok());
    assert!(stdout.contains("!! ambiguous version batch; retrying 8 title(s) individually\n"));
    let sizes: Vec<usize> = s
        .events
        .iter()
        .filter(|e| e.starts_with("GET "))
        .map(|g| asked(g).len())
        .collect();
    assert_eq!(sizes, [1, 8, 1, 1, 1, 1, 1, 1, 1, 1, 8]);
}

#[test]
fn a_malformed_batch_stops_the_stage_without_a_manifest() {
    for bad in [
        json!({"value": [row(&rid(1))], "@odata.nextLink": null}),
        json!({"value": (1..=10).map(|_| row(&rid(1))).collect::<Vec<_>>()}),
        json!({"value": [row("C2099Z99999")]}),
        json!({"value": [{"titleId": rid(1), "start": "2026-02-30", "registerId": "C2099C00001"}]}),
        json!({"value": [1]}),
    ] {
        let co = checkout(&titles(8));
        std::fs::write(co.module.join("acts_resolved.json"), "sentinel").unwrap();
        let mut s = Script {
            answer: |url: &str| {
                if asked(url).len() == 8 {
                    Ok(bad.to_string())
                } else {
                    complete(url)
                }
            },
            events: Vec::new(),
        };
        let (result, _) = run(&mut s, &co.module);
        let Err(error) = result else {
            panic!("expected a RuntimeError for {bad}")
        };
        assert_eq!(
            error.to_string(),
            "invalid version batch; refusing to write acts_resolved.json"
        );
        // The earlier manifest survives the refusal untouched.
        assert_eq!(
            std::fs::read_to_string(co.module.join("acts_resolved.json")).unwrap(),
            "sentinel"
        );
        // A malformed batch is never recovered title by title.
        assert_eq!(calls(&s).0, 2, "{bad}");
    }
}

#[test]
fn every_input_id_is_validated_before_any_fetch() {
    // A valid title first: an incremental check would fetch it before the bad one.
    let co = checkout(&json!([
        {"id": rid(1), "name": "Act", "isPrincipal": true},
        {"id": "not an id", "name": "Act", "isPrincipal": true},
    ]));
    let mut s = Script {
        answer: complete,
        events: Vec::new(),
    };
    let (result, _) = run(&mut s, &co.module);
    assert!(matches!(result, Err(Exc::Value { .. })));
    assert!(s.events.is_empty());
}

#[test]
fn the_last_duplicate_wins_and_principal_titles_sort_by_name() {
    let co = checkout(&json!([
        {"id": rid(1), "name": "Zed Act", "isPrincipal": true, "collection": "Act"},
        {"id": rid(2), "name": "Bee Act", "isPrincipal": false, "collection": "Act"},
        {"id": rid(1), "name": "Aye Act", "isPrincipal": true, "collection": "Act"},
        {"id": rid(3), "name": "Cee Act", "isPrincipal": true, "collection": "LegislativeInstrument"}
    ]));
    let mut s = Script {
        answer: complete,
        events: Vec::new(),
    };
    let (result, stdout) = run(&mut s, &co.module);
    assert!(result.is_ok());
    assert!(stdout.starts_with(
        "distinct in-force titles: 3\ndistinct principal titles:   2\nby collection: Act 2, LegislativeInstrument 1\n"
    ));
    let gets: Vec<&String> = s.events.iter().filter(|e| e.starts_with("GET ")).collect();
    assert_eq!(asked(gets[1]), [rid(1), rid(3)]);
    let resolved: Value = serde_json::from_str(
        &std::fs::read_to_string(co.module.join("acts_resolved.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(resolved[0]["name"], "Aye Act");
}

#[test]
fn an_unresolved_title_fails_the_stage_and_keeps_the_old_manifest() {
    let co = checkout(&titles(2));
    std::fs::write(co.module.join("acts_resolved.json"), "old").unwrap();
    let mut s = Script {
        answer: |url: &str| {
            let ids = asked(url);
            if ids.len() == 2 {
                // Ambiguous, then title 2 has no current version.
                return Ok(json!({"value": [row(&ids[0])]}).to_string());
            }
            if ids == [rid(2)] {
                return Ok(json!({"value": []}).to_string());
            }
            complete(url)
        },
        events: Vec::new(),
    };
    let (result, stdout) = run(&mut s, &co.module);
    let Err(error) = result else {
        panic!("expected a RuntimeError")
    };
    assert_eq!(
        error.to_string(),
        "version resolution incomplete for 1 title(s); refusing to write acts_resolved.json"
    );
    assert!(stdout.contains("\nresolved: 1   failed: 1\n   FAILED C2099A00002 Act 0002\n"));
    assert_eq!(
        std::fs::read_to_string(co.module.join("acts_resolved.json")).unwrap(),
        "old"
    );
}

#[test]
fn an_empty_probe_does_not_control_resolution() {
    let co = checkout(&titles(1));
    let mut s = Script {
        answer: |url: &str| {
            if url.contains("C2004A05138") {
                Ok(json!({"value": []}).to_string())
            } else {
                complete(url)
            }
        },
        events: Vec::new(),
    };
    let (result, stdout) = run(&mut s, &co.module);
    assert!(result.is_ok());
    assert!(stdout.contains("\nprobe isCurrent filter: []\n!! isCurrent filter probe returned no rows; current-version resolution will still be attempted\n"));
}

/// One version of `id` for the history a dated lookup reads.
fn version(
    id: &str,
    start: &str,
    end: Option<&str>,
    current: bool,
    document: Option<&str>,
) -> Value {
    json!({"titleId": id, "start": format!("{start}T00:00:00"), "end": end.map(|e| format!("{e}T00:00:00")),
           "isCurrent": current, "compilationNumber": "7", "registerId": document})
}

/// The title a history URL asks for.
fn history_of(url: &str) -> String {
    let at = url.find("titleId%20eq%20%27").unwrap() + "titleId%20eq%20%27".len();
    url[at..at + 11].to_string()
}

fn in_force<F: FnMut(&str) -> Result<String, Failure>>(
    script: &mut Script<F>,
    module: &Path,
    on: &str,
) -> (Result<(), Exc>, String) {
    let mut out = Run::default();
    let result = versions::run_in_force_on(script, module.to_str().unwrap(), on, &mut out);
    (result, String::from_utf8_lossy(&out.stdout).into_owned())
}

fn resolved(module: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(module.join("acts_resolved.json")).unwrap())
        .unwrap()
}

fn later_history(id: &str) -> Vec<Value> {
    (0..60)
        .map(|n| {
            version(
                id,
                &format!("{}-01-01", 2100 - n),
                Some(&format!("{}-01-01", 2101 - n)),
                n == 0,
                Some("C2099C00009"),
            )
        })
        .collect()
}

#[test]
fn a_date_resolves_the_version_whose_window_holds_it() {
    let co = checkout(&titles(2));
    let mut s = Script {
        answer: |url: &str| {
            let id = history_of(url);
            Ok(json!({"value": [
                version(&id, "2026-10-01", None, true, Some("C2026C00471")),
                version(&id, "2025-07-01", Some("2026-10-01"), false, Some("C2025C00300")),
                version(&id, "2024-11-01", Some("2025-07-01"), false, Some("C2024C00500")),
            ]})
            .to_string())
        },
        events: Vec::new(),
    };
    let (result, stdout) = in_force(&mut s, &co.module, "2025-07-01");
    result.unwrap();
    // One history request per title, each followed by the pause; no isCurrent probe.
    assert_eq!(s.events.len(), 4);
    assert_eq!(
        s.events[0],
        "GET https://api.prod.legislation.gov.au/v1/versions?$top=60&$orderby=start%20desc&$filter=titleId%20eq%20%27C2099A00001%27&$select=titleId,start,end,isCurrent,compilationNumber,registerId"
    );
    assert_eq!(s.events[1], "sleep 1.5");
    // A version starting on the date holds it; the one ending then does not.
    let rows = resolved(&co.module);
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(
        rows[0],
        json!({"id": rid(1), "name": "Act 0001", "isPrincipal": true, "collection": "Act",
               "versionStart": "2025-07-01", "compilationNumber": "7",
               "compilationRegisterId": "C2025C00300", "version_is_current": false,
               "current_version_start": "2026-10-01"})
    );
    assert!(
        stdout.starts_with("in force on 2025-07-01: 2 principal title(s)\n"),
        "{stdout}"
    );
    assert!(stdout.contains("\nresolved: 2   failed: 0\n"), "{stdout}");
}

#[test]
fn a_title_with_nothing_earlier_to_fetch_is_listed_and_left_out() {
    let co = checkout(&titles(7));
    let mut s = Script {
        answer: |url: &str| {
            let id = history_of(url);
            let rows = match id.as_str() {
                // A version that starts after the current one, with a compilation registered
                // for it (5) or, as for the ITAA 1997 on 14 November 2026, without one (6).
                "C2099A00005" | "C2099A00006" => vec![
                    version(
                        &id,
                        "2024-06-01",
                        None,
                        false,
                        (id == "C2099A00005").then_some("C2024C00009"),
                    ),
                    version(
                        &id,
                        "2024-01-01",
                        Some("2024-06-01"),
                        true,
                        Some("C2024C00008"),
                    ),
                ],
                // In force now: the default build holds it.
                "C2099A00001" => vec![version(&id, "2024-01-01", None, true, Some("C2024C00001"))],
                // No compilation was published for the version then in force.
                "C2099A00002" => vec![
                    version(&id, "2025-01-01", None, true, Some("C2025C00001")),
                    version(&id, "2024-01-01", Some("2025-01-01"), false, None),
                ],
                // Made after the date.
                "C2099A00003" => vec![version(&id, "2025-01-01", None, true, Some("C2025C00002"))],
                // The history page ends too soon, but the dated result is empty.
                "C2099A00004" if url.contains("$top=60&") => later_history(&id),
                "C2099A00004" => vec![],
                _ => vec![
                    version(&id, "2024-07-01", None, true, Some("C2024C00003")),
                    version(
                        &id,
                        "2023-01-01",
                        Some("2024-07-01"),
                        false,
                        Some("C2023C00003"),
                    ),
                ],
            };
            Ok(json!({"value": rows}).to_string())
        },
        events: Vec::new(),
    };
    let (result, stdout) = in_force(&mut s, &co.module, "2024-06-30");
    result.unwrap();
    for line in [
        "   skipped C2099A00001: in force now, so the default build holds it\n",
        "   skipped C2099A00002: the Register published no compilation for the version in force then\n",
        "   skipped C2099A00003: no version was in force then\n",
        "   skipped C2099A00004: no version was in force then\n",
        "   skipped C2099A00005: the version then starts after the current one, so is not in force yet\n",
        "   skipped C2099A00006: the version then starts after the current one, so is not in force yet\n",
        "\nresolved: 1   failed: 0\n",
    ] {
        assert!(stdout.contains(line), "{line}{stdout}");
    }
    let rows = resolved(&co.module);
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["id"], rid(7));
    assert_eq!(rows[0]["current_version_start"], "2024-07-01");
    assert_eq!(calls(&s), (8, 8));
}

#[test]
fn a_current_version_with_no_compilation_is_not_said_to_be_held() {
    let co = checkout(&titles(2));
    let mut s = Script {
        answer: |url: &str| {
            let id = history_of(url);
            let document = (id == rid(1)).then_some("C2024C00001");
            let current = version(&id, "2024-01-01", None, true, document);
            Ok(json!({"value": [current]}).to_string())
        },
        events: Vec::new(),
    };
    let argv = ["--in-force-on", "2024-06-30", "--report-omissions"].map(String::from);
    let mut out = Run::default();
    let code = versions::run_cli(&mut s, co.module.to_str().unwrap(), &argv, &mut out);
    assert!(matches!(code, Ok(0)));
    let report = std::fs::read_to_string(co.module.join("dated_resolution.json")).unwrap();
    let report: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(
        report["current"],
        json!([{"id": rid(1), "versionStart": "2024-01-01", "compilationRegisterId": "C2024C00001"}])
    );
    let reason = "the Register published no compilation for the version in force then";
    assert_eq!(
        report["omissions"],
        json!([{"register_id": rid(2), "reason": reason}])
    );
}

#[test]
fn an_older_compilation_is_resolved_after_the_history_page_runs_out() {
    for short_page in [false, true] {
        let co = checkout(&titles(1));
        let mut s = Script {
            answer: |url: &str| {
                let id = history_of(url);
                if url.contains("$top=60&") {
                    let mut history = later_history(&id);
                    history[59]["start"] = json!("2020-09-03T00:00:00");
                    if short_page {
                        return Ok(json!({
                            "value": &history[59..],
                            "@odata.nextLink": "unused"
                        })
                        .to_string());
                    }
                    return Ok(json!({"value": history}).to_string());
                }
                let mut earlier = version(
                    &id,
                    "2020-07-01",
                    Some("2020-09-03"),
                    false,
                    Some("C2020C00257"),
                );
                earlier["compilationNumber"] = json!("170");
                Ok(json!({"value": [earlier]}).to_string())
            },
            events: Vec::new(),
        };
        let (result, stdout) = in_force(&mut s, &co.module, "2020-07-01");
        result.unwrap();
        assert_eq!(calls(&s), (2, 2));
        assert_eq!(s.events[1], "sleep 1.5");
        assert_eq!(
            s.events[2],
            "GET https://api.prod.legislation.gov.au/v1/versions?$top=2&$filter=\
             titleId%20eq%20%27C2099A00001%27%20and%20start%20le%202020-07-01T00%3A00%3A00\
             %20and%20%28end%20eq%20null%20or%20end%20gt%202020-07-01T00%3A00%3A00%29\
             &$select=titleId,start,end,isCurrent,compilationNumber,registerId"
        );
        let rows = resolved(&co.module);
        assert_eq!(rows[0]["id"], rid(1));
        assert_eq!(rows[0]["compilationRegisterId"], "C2020C00257");
        assert_eq!(rows[0]["compilationNumber"], "170");
        assert_eq!(rows[0]["versionStart"], "2020-07-01");
        assert_eq!(rows[0]["current_version_start"], "2020-09-03");
        assert!(stdout.contains("\nresolved: 1   failed: 0\n"), "{stdout}");
    }
}

#[test]
fn an_unreliable_dated_result_keeps_the_old_manifest() {
    for bad in [
        "503",
        "no value",
        "continuation",
        "overlap",
        "expired",
        "wrong title",
        "unknown current",
    ] {
        let co = checkout(&titles(1));
        let manifest = co.module.join("acts_resolved.json");
        std::fs::write(&manifest, "old").unwrap();
        let mut s = Script {
            answer: |url: &str| {
                let id = history_of(url);
                if url.contains("$top=60&") {
                    // A continuation can also make a short page incomplete.
                    return Ok(json!({"value": [], "@odata.nextLink": "unused"}).to_string());
                }
                let mut row = version(
                    &id,
                    "2024-01-01",
                    Some("2025-01-01"),
                    false,
                    Some("C2024C00001"),
                );
                let payload = match bad {
                    "503" => return Err(Failure::Status(503)),
                    "no value" => json!({}),
                    "continuation" => json!({"value": [], "@odata.nextLink": "unused"}),
                    "overlap" => json!({"value": [row, row]}),
                    _ => {
                        match bad {
                            "expired" => row["end"] = json!("2024-06-30T00:00:00"),
                            "wrong title" => row["titleId"] = json!(rid(2)),
                            "unknown current" => row["isCurrent"] = json!("false"),
                            _ => unreachable!(),
                        }
                        json!({"value": [row]})
                    }
                };
                Ok(payload.to_string())
            },
            events: Vec::new(),
        };
        let (result, stdout) = in_force(&mut s, &co.module, "2024-06-30");
        assert!(result.is_err(), "{bad}: {stdout}");
        assert!(
            stdout.contains("   FAILED C2099A00001 Act 0001\n"),
            "{bad}: {stdout}"
        );
        let gets = if bad == "503" { 4 } else { 2 };
        assert_eq!(calls(&s), (gets, 2), "{bad}");
        assert_eq!(std::fs::read_to_string(manifest).unwrap(), "old", "{bad}");
    }
}

#[test]
fn a_failed_or_malformed_history_fails_the_stage_and_keeps_the_old_manifest() {
    for bad in ["503", "no end", "no start", "overlap"] {
        let co = checkout(&titles(2));
        std::fs::write(co.module.join("acts_resolved.json"), "old").unwrap();
        let mut s = Script {
            answer: |url: &str| {
                let id = history_of(url);
                if id == rid(1) {
                    return Ok(json!({"value": [
                        version(&id, "2025-01-01", None, true, Some("C2025C00001")),
                        version(&id, "2024-01-01", Some("2025-01-01"), false, Some("C2024C00001")),
                    ]})
                    .to_string());
                }
                let mut row = version(
                    &id,
                    "2024-01-01",
                    Some("2025-01-01"),
                    false,
                    Some("C2024C00002"),
                );
                let rows = match bad {
                    "503" => return Err(Failure::Status(503)),
                    "no end" => {
                        row.as_object_mut().unwrap().remove("end");
                        vec![row]
                    }
                    "no start" => {
                        row["start"] = json!(null);
                        vec![row]
                    }
                    _ => vec![
                        row,
                        version(&id, "2024-03-01", None, true, Some("C2024C00003")),
                    ],
                };
                Ok(json!({"value": rows}).to_string())
            },
            events: Vec::new(),
        };
        let (result, stdout) = in_force(&mut s, &co.module, "2024-07-01");
        let Err(error) = result else {
            panic!("expected a RuntimeError for {bad}")
        };
        assert_eq!(
            error.to_string(),
            "version resolution incomplete for 1 title(s); refusing to write acts_resolved.json",
            "{bad}"
        );
        assert!(
            stdout.contains("   FAILED C2099A00002 Act 0002\n"),
            "{bad}: {stdout}"
        );
        assert_eq!(
            std::fs::read_to_string(co.module.join("acts_resolved.json")).unwrap(),
            "old"
        );
    }
}

#[test]
fn the_date_must_be_a_calendar_date() {
    for bad in ["2025-7-01", "2025-02-30", "1 July 2025"] {
        let mut out = Run::default();
        let refused = versions::main(&["--in-force-on".into(), bad.into()], &mut out);
        let Err(tax_radar_au::argparse::Exit::Error(text)) = refused else {
            panic!("expected a usage error for {bad}")
        };
        assert!(text.contains("--in-force-on must be YYYY-MM-DD"), "{text}");
    }
}
