// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Frozen golden parity and contract tests for `fadden stage3a-diagnostics`.
//!
//! Replays `tests/golden/stage3a_diagnostics.cases.json` (captured from the
//! retired `tools/stage3a_diagnostics.py` before its deletion) against the
//! compiled `fadden` binary, asserting byte-identical `stdout`, exact exit
//! codes, exact `stderr` and platform text-mode line endings.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;
use tax_radar_au::argparse::Exit;
use tax_radar_au::fadden::{Run, stage3a_diagnostics};
use tax_radar_au::pyjson::Json;
use tax_radar_au::sha256_hex;

fn decode_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex"))
        .collect()
}

fn build_stdin(case: &Value) -> Vec<u8> {
    if let Some(text) = case["stdin_text"].as_str() {
        return text.as_bytes().to_vec();
    }
    if let Some(hex) = case["stdin_hex"].as_str() {
        return decode_hex(hex);
    }
    let repeat = &case["stdin_repeat"];
    let prefix = repeat["prefix"].as_str().expect("prefix");
    let item = repeat["item"].as_str().expect("item");
    let sep = repeat["sep"].as_str().expect("sep");
    let count = usize::try_from(repeat["count"].as_u64().expect("count")).expect("count usize");
    let suffix = repeat["suffix"].as_str().expect("suffix");
    let mut out = String::from(prefix);
    for i in 0..count {
        if i > 0 && !sep.is_empty() {
            out.push_str(sep);
        }
        if item.contains("{i:05d}") {
            out.push_str(&item.replace("{i:05d}", &format!("{i:05}")));
        } else {
            out.push_str(item);
        }
    }
    if let Some(suffix_item) = repeat["suffix_item"].as_str() {
        for _ in 0..count {
            out.push_str(suffix_item);
        }
    }
    out.push_str(suffix);
    out.into_bytes()
}

fn check_line_endings(name: &str, stream: &str, raw: &[u8]) {
    let text = std::str::from_utf8(raw).unwrap_or_else(|e| panic!("{name} {stream} utf8: {e}"));
    if cfg!(windows) {
        let stripped = text.replace("\r\n", "");
        assert!(
            !stripped.contains('\n'),
            "{name} {stream}: found bare LF on Windows"
        );
    } else {
        assert!(
            !text.contains("\r\n"),
            "{name} {stream}: found CRLF on non-Windows"
        );
    }
}

fn run_binary(argv: &[String], stdin_bytes: &[u8]) -> (i32, Vec<u8>, Vec<u8>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .arg("stage3a-diagnostics")
        .args(argv)
        .env("COLUMNS", "80")
        .env("LINES", "24")
        .env("PYTHON_COLORS", "0")
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn fadden");
    let mut pipe = child.stdin.take().expect("stdin pipe");
    let input = stdin_bytes.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = pipe.write_all(&input);
    });
    let output = child.wait_with_output().expect("wait fadden");
    let _ = writer.join();
    (
        output.status.code().expect("exit code"),
        output.stdout,
        output.stderr,
    )
}

fn verify_in_process(
    name: &str,
    argv: &[String],
    mut stdin_bytes: &[u8],
    expected_code: i32,
    expected_out: &str,
    expected_err: &str,
) {
    let mut in_proc = Run::default();
    let in_code = match stage3a_diagnostics::run_with_reader(argv, &mut stdin_bytes, &mut in_proc) {
        Ok(c) => c,
        Err(Exit::Help(text)) => {
            in_proc.stdout.extend_from_slice(text.as_bytes());
            0
        }
        Err(Exit::Error(text)) => {
            in_proc.stderr.extend_from_slice(text.as_bytes());
            2
        }
    };
    assert_eq!(in_code, expected_code, "in-process exit mismatch on {name}");
    if !name.starts_with("cli_") {
        assert_eq!(
            std::str::from_utf8(&in_proc.stdout).unwrap(),
            expected_out,
            "in-process stdout mismatch on {name}"
        );
        assert_eq!(
            std::str::from_utf8(&in_proc.stderr).unwrap(),
            expected_err,
            "in-process stderr mismatch on {name}"
        );
    }
}

#[test]
fn frozen_golden_cases_match_byte_for_byte() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join("stage3a_diagnostics.cases.json");
    let text = std::fs::read_to_string(&path).expect("read golden cases");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("parse golden cases");
    assert!(cases.len() >= 50, "expected >= 50 golden cases");

    for case in &cases {
        let name = case["name"].as_str().expect("case name");
        let argv: Vec<String> = case["argv"]
            .as_array()
            .expect("argv array")
            .iter()
            .map(|v| v.as_str().expect("argv string").to_string())
            .collect();
        let stdin_bytes = build_stdin(case);
        let (code, raw_out, raw_err) = run_binary(&argv, &stdin_bytes);

        let expected_code = i32::try_from(case["exit_code"].as_i64().expect("exit_code")).unwrap();
        assert_eq!(code, expected_code, "exit code mismatch on {name}");

        check_line_endings(name, "stdout", &raw_out);
        check_line_endings(name, "stderr", &raw_err);

        let out = std::str::from_utf8(&raw_out)
            .expect("stdout utf8")
            .replace("\r\n", "\n");
        let err = std::str::from_utf8(&raw_err)
            .expect("stderr utf8")
            .replace("\r\n", "\n");

        if let Some(expected_out) = case["stdout"].as_str() {
            assert_eq!(out, expected_out, "stdout mismatch on {name}");
        } else {
            let expected_hash = case["stdout_sha256"].as_str().expect("stdout_sha256");
            let expected_len = usize::try_from(case["stdout_len"].as_u64().expect("stdout_len"))
                .expect("stdout_len usize");
            assert_eq!(out.len(), expected_len, "stdout length mismatch on {name}");
            assert_eq!(
                sha256_hex(out.as_bytes()),
                expected_hash,
                "stdout sha256 mismatch on {name}"
            );
        }
        let expected_err = case["stderr"].as_str().expect("stderr");
        assert_eq!(err, expected_err, "stderr mismatch on {name}");
        verify_in_process(name, &argv, &stdin_bytes, expected_code, &out, &err);
    }
}

#[test]
fn main_and_summary_error_paths_cover_all_guard_branches() {
    let mut direct = Run::default();
    assert_eq!(
        stage3a_diagnostics::main(&["--input-state".into(), "missing".into()], &mut direct)
            .unwrap(),
        0
    );
    for missing in [
        "schema_version",
        "observed_at",
        "complete",
        "run_status",
        "observation_count",
        "state_counts",
        "non_ok_items",
    ] {
        let mut doc = stage3a_diagnostics::empty_projection("projected");
        if let Json::Object(pairs) = &mut doc {
            pairs.retain(|(k, _)| k.as_str() != Some(missing));
        }
        assert_eq!(
            stage3a_diagnostics::format_summary(&doc)
                .unwrap_err()
                .class(),
            "KeyError"
        );
    }
    let bad_non_ok = Json::obj([
        (
            "diagnostic_schema",
            Json::str(stage3a_diagnostics::DIAGNOSTIC_SCHEMA),
        ),
        ("projection_status", Json::str("projected")),
        ("schema_version", Json::Null),
        ("observed_at", Json::Null),
        ("complete", Json::Null),
        ("run_status", Json::Null),
        ("observation_count", Json::Int(1.into())),
        ("state_counts", Json::Object(vec![])),
        ("non_ok_total", Json::Int(1.into())),
        ("non_ok_truncated", Json::Bool(true)),
        ("non_ok_items", Json::Array(vec![Json::obj([])])),
    ]);
    assert_eq!(
        stage3a_diagnostics::format_summary(&bad_non_ok)
            .unwrap_err()
            .class(),
        "KeyError"
    );
}

#[test]
fn implementation_performs_zero_filesystem_or_network_io() {
    let source = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("fadden")
            .join("stage3a_diagnostics.rs"),
    )
    .expect("read stage3a_diagnostics.rs");
    for forbidden in [
        "std::fs",
        "std::path",
        "std::env",
        "std::process",
        "std::net",
        "File::",
        "OpenOptions",
        "pyos",
        "pypath",
        "pyio",
        "corpus_paths",
    ] {
        assert!(
            !source.contains(forbidden),
            "stage3a_diagnostics.rs must not reference {forbidden}"
        );
    }
}
