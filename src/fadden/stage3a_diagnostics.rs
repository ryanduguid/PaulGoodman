// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Pure stdin-to-stdout diagnostic projector for failed Stage 3A captures.
//!
//! Used only when the capture/export step of `publish-live-evidence.yml` fails.
//! Performs zero filesystem I/O: reads bounded bytes from stdin and emits a
//! strictly allowlisted JSON projection (or Markdown summary with `--summary`)
//! to stdout. Never emits raw HTTP bodies, headers, URLs, credentials, local
//! runner paths or unbounded error text. Preserves exact UTC ISO 8601 strings
//! verbatim.
use std::collections::BTreeMap;
use std::io::{self, Read};

use super::{Exc, Run, getitem, head, iterate, py_len};
use crate::argparse::{Action, Exit, Get, Parser};
use crate::pyjson::{self, Json, PyStr};
use crate::pyvalue;

pub const DIAGNOSTIC_SCHEMA: &str = "au-tax-stage3a-failure-diagnostics.v1";
pub const MAX_OBSERVATION_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_NON_OK_ITEMS: usize = 1000;
const SUMMARY_MAX_ITEMS: usize = 50;

const OBSERVATION_SCHEMAS: [&str; 1] = ["au-tax-register-observation.v4"];
const RUN_STATUSES: [&str; 2] = ["VERIFIED", "BLOCKED"];
const OBSERVATION_STATES: [&str; 5] = [
    "UNCHANGED",
    "SUPERSEDED",
    "CURRENT_NO_PUBLISHED_COMPILATION",
    "NO_LONGER_IN_FORCE",
    "LOOKUP_FAILED",
];
const OK_STATES: [&str; 2] = ["UNCHANGED", "SUPERSEDED"];
const FAILURE_CATEGORIES: [&str; 10] = [
    "TRANSPORT_ERROR",
    "HTTP_STATUS",
    "RESPONSE_TOO_LARGE",
    "UNSUPPORTED_MEDIA_TYPE",
    "INVALID_JSON",
    "INVALID_ODATA_SHAPE",
    "IDENTITY_MISMATCH",
    "INCONSISTENT_CHRONOLOGY",
    "INVALID_EXCHANGE",
    "NO_VERSION_EVIDENCE",
];
const INPUT_STATES: [&str; 4] = ["missing", "non-regular", "oversized", "unreadable"];

fn is_register_id(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 11
        && b[0].is_ascii_uppercase()
        && b[1..5].iter().all(u8::is_ascii_digit)
        && b[5].is_ascii_uppercase()
        && b[6..11].iter().all(u8::is_ascii_digit)
}

fn is_utc_timestamp(value: &str) -> bool {
    let b = value.as_bytes();
    if !(b.len() == 20 || (22..=27).contains(&b.len())) {
        return false;
    }
    let date_time_ok = b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[10] == b'T'
        && b[11..13].iter().all(u8::is_ascii_digit)
        && b[13] == b':'
        && b[14..16].iter().all(u8::is_ascii_digit)
        && b[16] == b':'
        && b[17..19].iter().all(u8::is_ascii_digit)
        && b[b.len() - 1] == b'Z';
    date_time_ok
        && (b.len() == 20 || (b[19] == b'.' && b[20..b.len() - 1].iter().all(u8::is_ascii_digit)))
}

fn allow_str(value: Option<&Json>, allowed: &[&str]) -> Json {
    match value.and_then(Json::as_str) {
        Some(text) if allowed.contains(&text) => Json::str(text),
        _ => Json::Null,
    }
}

fn match_str(value: Option<&Json>, predicate: fn(&str) -> bool) -> Json {
    match value.and_then(Json::as_str) {
        Some(text) if predicate(text) => Json::str(text),
        _ => Json::Null,
    }
}

pub fn empty_projection(projection_status: &str) -> Json {
    Json::obj([
        ("diagnostic_schema", Json::str(DIAGNOSTIC_SCHEMA)),
        ("projection_status", Json::str(projection_status)),
        ("schema_version", Json::Null),
        ("observed_at", Json::Null),
        ("complete", Json::Null),
        ("run_status", Json::Null),
        ("observation_count", Json::Int(0.into())),
        ("state_counts", Json::Object(Vec::new())),
        ("non_ok_total", Json::Int(0.into())),
        ("non_ok_truncated", Json::Bool(false)),
        ("non_ok_items", Json::Array(Vec::new())),
    ])
}

fn project_item(item: &Json) -> (&'static str, Option<Json>) {
    if !matches!(item, Json::Object(_)) {
        return (
            "UNKNOWN",
            Some(Json::obj([
                ("register_id", Json::Null),
                ("state", Json::str("UNKNOWN")),
                ("error_category", Json::Null),
                ("checked_at", Json::Null),
            ])),
        );
    }
    let state = item
        .get("state")
        .and_then(Json::as_str)
        .and_then(|s| OBSERVATION_STATES.iter().copied().find(|&a| a == s))
        .unwrap_or("UNKNOWN");
    if OK_STATES.contains(&state) {
        return (state, None);
    }
    (
        state,
        Some(Json::obj([
            (
                "register_id",
                match_str(item.get("register_id"), is_register_id),
            ),
            ("state", Json::str(state)),
            (
                "error_category",
                allow_str(item.get("error_category"), &FAILURE_CATEGORIES),
            ),
            (
                "checked_at",
                match_str(item.get("checked_at"), is_utc_timestamp),
            ),
        ])),
    )
}

fn collect_items(items: &[Json], max_items: usize) -> (Json, usize, Vec<Json>) {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut non_ok_items: Vec<Json> = Vec::new();
    let mut non_ok_total: usize = 0;
    for item in items {
        let (state, projected) = project_item(item);
        *counts.entry(state).or_insert(0) += 1;
        if let Some(projected) = projected {
            non_ok_total += 1;
            if non_ok_items.len() < max_items {
                non_ok_items.push(projected);
            }
        }
    }
    let state_counts = Json::Object(
        counts
            .into_iter()
            .map(|(k, v)| (PyStr::Text(k.into()), Json::Int(v.into())))
            .collect(),
    );
    (state_counts, non_ok_total, non_ok_items)
}

/// Project a parsed JSON object into the bounded sanitised diagnostic schema.
pub fn project_observation_document(document: &Json, max_items: usize) -> Json {
    if !matches!(document, Json::Object(_)) {
        return empty_projection("invalid_schema");
    }
    let complete = match document.get("complete") {
        Some(Json::Bool(flag)) => Json::Bool(*flag),
        _ => Json::Null,
    };
    let items = match document.get("observations") {
        Some(Json::Array(items)) => items.as_slice(),
        _ => &[],
    };
    let (state_counts, non_ok_total, non_ok_items) = collect_items(items, max_items);
    let truncated = non_ok_total > non_ok_items.len();
    Json::obj([
        ("diagnostic_schema", Json::str(DIAGNOSTIC_SCHEMA)),
        ("projection_status", Json::str("projected")),
        (
            "schema_version",
            allow_str(document.get("schema_version"), &OBSERVATION_SCHEMAS),
        ),
        (
            "observed_at",
            match_str(document.get("observed_at"), is_utc_timestamp),
        ),
        ("complete", complete),
        (
            "run_status",
            allow_str(document.get("run_status"), &RUN_STATUSES),
        ),
        ("observation_count", Json::Int(items.len().into())),
        ("state_counts", state_counts),
        ("non_ok_total", Json::Int(non_ok_total.into())),
        ("non_ok_truncated", Json::Bool(truncated)),
        ("non_ok_items", Json::Array(non_ok_items)),
    ])
}

fn decode_bounded_json(raw: &[u8], max_bytes: usize) -> Result<Json, Json> {
    if raw.len() > max_bytes {
        return Err(empty_projection("observation_too_large"));
    }
    let Ok(text) = std::str::from_utf8(raw) else {
        return Err(empty_projection("malformed_json"));
    };
    pyjson::loads_standard(text).map_err(|_| empty_projection("malformed_json"))
}

/// Decode bounded UTF-8 JSON bytes and return their sanitised projection.
pub fn project_observation_bytes(raw: &[u8], max_bytes: usize, max_items: usize) -> Json {
    match decode_bounded_json(raw, max_bytes) {
        Ok(document) => project_observation_document(&document, max_items),
        Err(empty) => empty,
    }
}

/// Decode a bounded diagnostic projection document for `--summary`.
pub fn load_projection_for_summary(raw: &[u8], max_bytes: usize) -> Json {
    let document = match decode_bounded_json(raw, max_bytes) {
        Ok(document) => document,
        Err(empty) => return empty,
    };
    if matches!(document, Json::Object(_))
        && document.get("diagnostic_schema").and_then(Json::as_str) == Some(DIAGNOSTIC_SCHEMA)
    {
        document
    } else {
        empty_projection("invalid_schema")
    }
}

fn or_default(item: &Json, key: &str, fallback: &str) -> Result<String, Exc> {
    let value = getitem(item, key)?;
    Ok(if value.truthy() {
        pyvalue::py_str(value)
    } else {
        fallback.into()
    })
}

fn format_state_counts(value: &Json) -> Result<Option<String>, Exc> {
    if !value.truthy() {
        return Ok(None);
    }
    let Json::Object(pairs) = value else {
        return Err(Exc::Attribute(format!(
            "'{}' object has no attribute 'items'",
            pyvalue::type_name(value)
        )));
    };
    let text = pairs
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                pyvalue::py_str(&Json::Str(k.clone())),
                pyvalue::py_str(v)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Ok(Some(text))
}

fn append_non_ok_table(
    lines: &mut Vec<String>,
    projection: &Json,
    non_ok: &Json,
) -> Result<(), Exc> {
    lines.extend([
        String::new(),
        "| Register ID | State | Error category | Checked at |".into(),
        "| --- | --- | --- | --- |".into(),
    ]);
    let slice = head(non_ok, SUMMARY_MAX_ITEMS)?;
    for item in iterate(&slice)? {
        let rid = or_default(&item, "register_id", "-")?;
        let state = or_default(&item, "state", "UNKNOWN")?;
        let category = or_default(&item, "error_category", "-")?;
        let checked = or_default(&item, "checked_at", "-")?;
        lines.push(format!(
            "| `{rid}` | `{state}` | `{category}` | `{checked}` |"
        ));
    }
    let total_items = py_len(non_ok)?;
    if total_items > SUMMARY_MAX_ITEMS || getitem(projection, "non_ok_truncated")?.truthy() {
        let shown = total_items.min(SUMMARY_MAX_ITEMS);
        let non_ok_total = pyvalue::py_str(getitem(projection, "non_ok_total")?);
        lines.push(format!(
            "\nShowing {shown} of {non_ok_total} non-OK observations; \
             see the uploaded diagnostic JSON artefact for the bounded list."
        ));
    }
    Ok(())
}

/// Format a compact Markdown summary containing only sanitised fields.
pub fn format_summary(projection: &Json) -> Result<String, Exc> {
    let field = |key: &str| getitem(projection, key).map(pyvalue::py_str);
    let mut lines = vec![
        "### Stage 3A failure diagnostics".to_string(),
        String::new(),
        format!("- Projection status: `{}`", field("projection_status")?),
        format!("- Schema version: `{}`", field("schema_version")?),
        format!("- Observed at: `{}`", field("observed_at")?),
        format!("- Complete: `{}`", field("complete")?),
        format!("- Run status: `{}`", field("run_status")?),
        format!("- Observations: `{}`", field("observation_count")?),
    ];
    if let Some(counts_text) = format_state_counts(getitem(projection, "state_counts")?)? {
        lines.push(format!("- State counts: {counts_text}"));
    }
    let non_ok = getitem(projection, "non_ok_items")?;
    if non_ok.truthy() {
        append_non_ok_table(&mut lines, projection, non_ok)?;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

fn dump_projection(projection: &Json) -> String {
    let mut out: String = pyvalue::dumps_with(projection, Some(2), true, false)
        .into_iter()
        .filter_map(char::from_u32)
        .collect();
    out.push('\n');
    out
}

fn input_state_status(state: &str) -> &'static str {
    match state {
        "missing" => "missing_observation",
        "unreadable" | "non-regular" => "unreadable_observation",
        _ => "observation_too_large",
    }
}

fn parser() -> Parser {
    Parser::new("fadden stage3a-diagnostics")
        .description("Project bounded sanitised Stage 3A failure diagnostics from stdin to stdout.")
        .arg(
            Action::flag("--summary")
                .help("Read projected diagnostic JSON from stdin and print Markdown summary."),
        )
        .arg(Action::option("--input-state").choices(&INPUT_STATES).help(
            "Emit a bounded projection for a pre-classified input state without reading stdin.",
        ))
}

fn read_bounded(reader: &mut dyn Read, max_bytes: usize) -> io::Result<Vec<u8>> {
    let mut raw = Vec::new();
    reader.take((max_bytes + 1) as u64).read_to_end(&mut raw)?;
    Ok(raw)
}

pub fn run_with_reader(argv: &[String], reader: &mut dyn Read, run: &mut Run) -> Result<i32, Exit> {
    let args = parser().parse(argv)?;
    if args.flag("summary") {
        let projection = match read_bounded(reader, MAX_OBSERVATION_BYTES) {
            Ok(raw) => load_projection_for_summary(&raw, MAX_OBSERVATION_BYTES),
            Err(_) => empty_projection("unreadable_observation"),
        };
        return match format_summary(&projection) {
            Ok(text) => {
                run.stdout.extend_from_slice(text.as_bytes());
                Ok(0)
            }
            Err(error) => Ok(run.uncaught(&error)),
        };
    }
    let projection = match args.str("input_state") {
        Some(state) => empty_projection(input_state_status(&state)),
        None => match read_bounded(reader, MAX_OBSERVATION_BYTES) {
            Ok(raw) => project_observation_bytes(&raw, MAX_OBSERVATION_BYTES, MAX_NON_OK_ITEMS),
            Err(_) => empty_projection("unreadable_observation"),
        },
    };
    let output = dump_projection(&projection);
    run.stdout.extend_from_slice(output.as_bytes());
    Ok(0)
}

pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let mut stdin = std::io::stdin();
    run_with_reader(argv, &mut stdin, run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_bounds_enforce_max_bytes_and_max_items() {
        let oversized = format!(
            "{{\"run_status\":\"BLOCKED\",\"pad\":\"{}\"}}",
            "x".repeat(2048)
        );
        assert_eq!(
            project_observation_bytes(oversized.as_bytes(), 128, MAX_NON_OK_ITEMS)
                .at("projection_status"),
            &Json::str("observation_too_large")
        );
        assert_eq!(
            load_projection_for_summary(&vec![b'x'; 256], 128).at("projection_status"),
            &Json::str("observation_too_large")
        );
        assert_eq!(
            project_observation_bytes(b"{bad", MAX_OBSERVATION_BYTES, MAX_NON_OK_ITEMS)
                .at("projection_status"),
            &Json::str("malformed_json")
        );

        let items = (0..5)
            .map(|i| {
                Json::obj([
                    ("register_id", Json::str(&format!("C2099A{i:05}"))),
                    ("state", Json::str("LOOKUP_FAILED")),
                    ("error_category", Json::str("TRANSPORT_ERROR")),
                    ("checked_at", Json::str("2026-12-15T01:23:48Z")),
                ])
            })
            .collect();
        let doc = Json::obj([
            (
                "schema_version",
                Json::str("au-tax-register-observation.v4"),
            ),
            ("observed_at", Json::str("2026-12-15T01:23:45Z")),
            ("complete", Json::Bool(true)),
            ("run_status", Json::str("BLOCKED")),
            ("observations", Json::Array(items)),
        ]);
        let bounded = project_observation_document(&doc, 2);
        assert_eq!(bounded.at("non_ok_total"), &Json::Int(5.into()));
        assert_eq!(bounded.at("non_ok_truncated"), &Json::Bool(true));
        assert_eq!(py_len(bounded.at("non_ok_items")).unwrap(), 2);
        let summary = format_summary(&bounded).unwrap();
        assert!(summary.contains("Showing 2 of 5 non-OK observations"));
    }

    #[test]
    fn main_handles_input_state_without_reading_stdin() {
        let mut run = Run::default();
        let code = main(&["--input-state".into(), "missing".into()], &mut run).unwrap();
        assert_eq!(code, 0);
        let text = std::str::from_utf8(&run.stdout).unwrap();
        assert!(text.contains("\"projection_status\": \"missing_observation\""));
    }

    #[test]
    fn summary_reports_attribute_error_for_non_object_state_counts() {
        let malformed = Json::obj([
            ("diagnostic_schema", Json::str(DIAGNOSTIC_SCHEMA)),
            ("projection_status", Json::str("projected")),
            ("schema_version", Json::Null),
            ("observed_at", Json::Null),
            ("complete", Json::Null),
            ("run_status", Json::Null),
            ("observation_count", Json::Int(0.into())),
            ("state_counts", Json::Array(vec![Json::Int(1.into())])),
            ("non_ok_total", Json::Int(0.into())),
            ("non_ok_truncated", Json::Bool(false)),
            ("non_ok_items", Json::Array(vec![])),
        ]);
        let err = format_summary(&malformed).unwrap_err();
        assert_eq!(err.class(), "AttributeError");
        assert_eq!(err.to_string(), "'list' object has no attribute 'items'");
    }

    #[test]
    fn run_with_reader_covers_in_process_projection_and_summary_round_trip() {
        let input = br#"{"schema_version":"au-tax-register-observation.v4","observed_at":"2026-12-15T01:23:45Z","complete":true,"run_status":"BLOCKED","observations":[{"register_id":"C2099A00000","state":"LOOKUP_FAILED","error_category":"TRANSPORT_ERROR","checked_at":"2026-12-15T01:23:48Z"}]}"#;
        let mut proj_run = Run::default();
        assert_eq!(
            run_with_reader(&[], &mut &input[..], &mut proj_run).unwrap(),
            0
        );
        let mut sum_run = Run::default();
        assert_eq!(
            run_with_reader(
                &["--summary".into()],
                &mut proj_run.stdout.as_slice(),
                &mut sum_run
            )
            .unwrap(),
            0
        );
        let summary = std::str::from_utf8(&sum_run.stdout).unwrap();
        assert!(summary.contains(
            "| `C2099A00000` | `LOOKUP_FAILED` | `TRANSPORT_ERROR` | `2026-12-15T01:23:48Z` |"
        ));
    }

    #[test]
    fn read_errors_emit_unreadable_observation_in_both_modes() {
        struct FailingReader(&'static [u8]);
        impl Read for FailingReader {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if !self.0.is_empty() {
                    let n = self.0.len().min(buf.len());
                    buf[..n].copy_from_slice(&self.0[..n]);
                    self.0 = &self.0[n..];
                    return Ok(n);
                }
                Err(io::Error::other("read failed"))
            }
        }
        let valid = br#"{"schema_version":"au-tax-register-observation.v4","observed_at":"2026-12-15T01:23:45Z","complete":true,"run_status":"BLOCKED","observations":[]}"#;
        let mut proj = Run::default();
        assert_eq!(
            run_with_reader(&[], &mut FailingReader(valid), &mut proj).unwrap(),
            0
        );
        let text = std::str::from_utf8(&proj.stdout).unwrap();
        assert!(text.contains("\"projection_status\": \"unreadable_observation\""));
        assert!(!text.contains("\"projected\""));

        let mut summary = Run::default();
        assert_eq!(
            run_with_reader(&["--summary".into()], &mut FailingReader(b""), &mut summary).unwrap(),
            0
        );
        let md = std::str::from_utf8(&summary.stdout).unwrap();
        assert!(md.contains("`unreadable_observation`"));
        assert!(!md.contains("`malformed_json`"));
    }
}
