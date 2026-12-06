// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden <stage> [arguments]`: run one ported corpus stage.
use std::io::Write;

use super::{
    Run, as_at, authorities, capture_register, check_current, compare_builds, diff, discover, dist,
    dist_verify, download, extract, finalize, live_evidence, monitor_contract, pii_scan, probe13,
    publication_bundles, quick, rates, retry13, rulings, rulings_targets, search, state, versions,
    witness,
};
use crate::argparse::Exit;

/// The stages this binary runs: every stage `python -m fadden` lists.
/// `python -m fadden` forwards each of these here (`RUST_STAGES`), and the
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

/// Run the command line; the result is the exit status.
pub fn main(argv: &[String]) -> i32 {
    let mut run = Run {
        live: true,
        ..Run::default()
    };
    let outcome = match argv.split_first() {
        Some((stage, rest)) if stage == "as_at" => as_at::main(rest, &mut run),
        Some((stage, rest)) if stage == "authorities" => authorities::main(rest, &mut run),
        Some((stage, rest)) if stage == "capture_register" => {
            capture_register::main(rest, &mut run)
        }
        Some((stage, rest)) if stage == "check_current" => check_current::main(rest, &mut run),
        Some((stage, rest)) if stage == "compare_builds" => compare_builds::main(rest, &mut run),
        Some((stage, rest)) if stage == "diff" => diff::main(rest, &mut run),
        Some((stage, rest)) if stage == "diff_title" => diff::title_main(rest, &mut run),
        Some((stage, rest)) if stage == "download" => download::main(rest, &mut run),
        Some((stage, rest)) if stage == "quick" => quick::main(rest, &mut run),
        Some((stage, rest)) if stage == "rates" => rates::main(rest, &mut run),
        Some((stage, rest)) if stage == "retry13" => retry13::main(rest, &mut run),
        Some((stage, rest)) if stage == "rulings" => rulings::main(rest, &mut run),
        Some((stage, rest)) if stage == "rulings_targets" => rulings_targets::main(rest, &mut run),
        Some((stage, rest)) if stage == "search" => search::main(rest, &mut run),
        Some((stage, rest)) if stage == "state" => state::main(rest, &mut run),
        Some((stage, rest)) if stage == "pii_scan" => pii_scan::main(rest, &mut run),
        Some((stage, rest)) if stage == "pii_scan2" => pii_scan::main2(rest, &mut run),
        Some((stage, rest)) if stage == "probe13" => probe13::main(rest, &mut run),
        Some((stage, rest)) if stage == "discover" => discover::main(rest, &mut run),
        Some((stage, rest)) if stage == "versions" => versions::main(rest, &mut run),
        Some((stage, rest)) if stage == "witness" => witness::main(rest, &mut run),
        Some((stage, rest)) if stage == "dist_verify" => dist_verify::main(rest, &mut run),
        Some((stage, rest)) if stage == "dist" => dist::main(rest, &mut run),
        Some((stage, rest)) if stage == "extract" => extract::main(rest, &mut run),
        Some((stage, rest)) if stage == "finalize" => finalize::main(rest, &mut run),
        Some((stage, rest)) if stage == "export_live_evidence_bundles" => {
            live_evidence::main(rest, &mut run)
        }
        Some((stage, rest)) if stage == "export_monitor_contract" => {
            monitor_contract::main(rest, &mut run)
        }
        Some((stage, rest)) if stage == "export_publication_bundles" => {
            publication_bundles::main(rest, &mut run)
        }
        Some((flag, _)) if flag == "--version" => Err(Exit::Help(format!(
            "fadden {}\n",
            env!("CARGO_PKG_VERSION")
        ))),
        Some((flag, _)) if flag == "-h" || flag == "--help" => Err(Exit::Help(format!(
            "{USAGE}\nRun one ported corpus-builder stage; `python -m fadden` forwards these stages here.\n"
        ))),
        _ => Err(Exit::Error(format!(
            "{USAGE}fadden: error: choose a stage: {}\n",
            STAGES.join(", ")
        ))),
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
    let _ = std::io::stderr().write_all(&text_mode(&run.stderr));
    code
}
