// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden <stage> [arguments]`: run one ported corpus stage.
use std::io::Write;

use super::{
    Run, as_at, authorities, capture_register, check_current, compare_builds, diff, discover, dist,
    dist_verify, download, extract, finalize, live_evidence, monitor_contract, pii_scan, probe13,
    publication_bundles, quick, rates, retry13, rulings, rulings_targets, search,
    stage3a_diagnostics, state, versions, witness,
};
use crate::argparse::Exit;

/// The stages this binary runs: every stage `python -m fadden` lists.
/// `python -m fadden` forwards each of these here, and the
/// publication workflow runs `capture_register` and
/// `export_live_evidence_bundles` from a release build.
pub const STAGES: [&str; 28] = [
    "as_at",
    "authorities",
    "capture_register",
    "check_current",
    "compare_builds",
    "diff",
    "diff_title",
    "discover",
    "dist",
    "dist_verify",
    "download",
    "export_live_evidence_bundles",
    "export_monitor_contract",
    "export_publication_bundles",
    "extract",
    "finalize",
    "pii_scan",
    "pii_scan2",
    "probe13",
    "quick",
    "rates",
    "retry13",
    "rulings",
    "rulings_targets",
    "search",
    "state",
    "versions",
    "witness",
];

const USAGE: &str = "usage: fadden {as_at,authorities,capture_register,check_current,compare_builds,diff,diff_title,discover,dist,dist_verify,download,export_live_evidence_bundles,export_monitor_contract,export_publication_bundles,extract,finalize,pii_scan,pii_scan2,probe13,quick,rates,retry13,rulings,rulings_targets,search,state,versions,witness} [arguments ...]\n";

/// Text-mode output: newlines become the platform's line separator.
#[cfg(windows)]
fn text_mode(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for &b in bytes {
        if b == b'\n' {
            out.push(b'\r');
        }
        out.push(b);
    }
    out
}

/// Text-mode output: newlines are the platform's line separator already.
#[cfg(not(windows))]
fn text_mode(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

/// Write what a stage printed to the process's stdout, in text mode, now.
pub(super) fn write_stdout(bytes: &[u8]) {
    let _ = std::io::stdout().write_all(&text_mode(bytes));
    let _ = std::io::stdout().flush();
}

/// Write what a stage printed to the process's stderr, in text mode, now.
pub(super) fn write_stderr(bytes: &[u8]) {
    let _ = std::io::stderr().write_all(&text_mode(bytes));
    let _ = std::io::stderr().flush();
}

fn dispatch_stage(stage: &str, rest: &[String], run: &mut Run) -> Option<Result<i32, Exit>> {
    Some(match stage {
        "stage3a-diagnostics" => stage3a_diagnostics::main(rest, run),
        "as_at" => as_at::main(rest, run),
        "authorities" => authorities::main(rest, run),
        "capture_register" => capture_register::main(rest, run),
        "check_current" => check_current::main(rest, run),
        "compare_builds" => compare_builds::main(rest, run),
        "diff" => diff::main(rest, run),
        "diff_title" => diff::title_main(rest, run),
        "download" => download::main(rest, run),
        "quick" => quick::main(rest, run),
        "rates" => rates::main(rest, run),
        "retry13" => retry13::main(rest, run),
        "rulings" => rulings::main(rest, run),
        "rulings_targets" => rulings_targets::main(rest, run),
        "search" => search::main(rest, run),
        "state" => state::main(rest, run),
        "pii_scan" => pii_scan::main(rest, run),
        "pii_scan2" => pii_scan::main2(rest, run),
        "probe13" => probe13::main(rest, run),
        "discover" => discover::main(rest, run),
        "versions" => versions::main(rest, run),
        "witness" => witness::main(rest, run),
        "dist_verify" => dist_verify::main(rest, run),
        "dist" => dist::main(rest, run),
        "extract" => extract::main(rest, run),
        "finalize" => finalize::main(rest, run),
        "export_live_evidence_bundles" => live_evidence::main(rest, run),
        "export_monitor_contract" => monitor_contract::main(rest, run),
        "export_publication_bundles" => publication_bundles::main(rest, run),
        _ => return None,
    })
}

/// Run the command line; the result is the exit status.
pub fn main(argv: &[String]) -> i32 {
    let mut run = Run {
        live: true,
        ..Run::default()
    };
    let outcome = match argv.split_first() {
        Some((flag, _)) if flag == "--version" => Err(Exit::Help(format!(
            "fadden {}\n",
            env!("CARGO_PKG_VERSION")
        ))),
        Some((flag, _)) if flag == "-h" || flag == "--help" => Err(Exit::Help(format!(
            "{USAGE}\nRun one ported corpus-builder stage; `python -m fadden` forwards these stages here.\n"
        ))),
        other => other
            .and_then(|(stage, rest)| dispatch_stage(stage, rest, &mut run))
            .unwrap_or_else(|| {
                Err(Exit::Error(format!(
                    "{USAGE}fadden: error: choose a stage: {}\n",
                    STAGES.join(", ")
                )))
            }),
    };
    let code = match outcome {
        Ok(code) => code,
        Err(Exit::Help(text)) => {
            run.stdout.extend_from_slice(text.as_bytes());
            0
        }
        Err(Exit::Error(text)) => {
            run.stderr.extend_from_slice(text.as_bytes());
            2
        }
    };
    write_stdout(&run.stdout);
    write_stderr(&run.stderr);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_stage_routes_stage3a_diagnostics_and_rejects_unknown() {
        let mut run = Run::default();
        let result = dispatch_stage(
            "stage3a-diagnostics",
            &["--input-state".into(), "missing".into()],
            &mut run,
        );
        assert_eq!(result.unwrap().unwrap(), 0);
        assert!(
            std::str::from_utf8(&run.stdout)
                .unwrap()
                .contains("\"missing_observation\"")
        );
        assert!(dispatch_stage("not-a-stage", &[], &mut run).is_none());
        let help = ["--help".to_string()];
        assert!(matches!(
            dispatch_stage("rulings_targets", &help, &mut run),
            Some(Err(Exit::Help(_)))
        ));
        assert!(matches!(
            dispatch_stage("state", &help, &mut run),
            Some(Err(Exit::Help(_)))
        ));
    }
}
