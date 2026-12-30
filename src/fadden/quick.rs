// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden/quick.py`: build and index a preset of principal Acts in an empty
//! folder, optionally holding earlier compilations under `compilations/<date>/`.
use std::path::Path;
use std::process::Command;

use rusqlite::{Connection, OpenFlags};

use super::corpus_paths::{module_dir, write_text};
use super::http::{self, Http};
use super::{Exc, Run, download, iterate, json_error, probe13, retry13, versions};
use crate::argparse::{Action, Exit, Get, Parser, Value as ArgValue};
use crate::py;
use crate::pyjson::{self, Json};
use crate::pyos::{OsError, Style};
use crate::pypath::{self, PyPath};
use crate::pyre;
use crate::pyvalue::dumps_with;

/// The 8 principal Acts the MCP server ranks first, then the SIS Act.
pub const PRESET: [&str; 9] = [
    "C2004A05138",
    "C2004A00446",
    "C1936A00027",
    "C1953A00001",
    "C2004A03280",
    "C2004A04402",
    "C2004A05128",
    "C2004A03348",
    "C2004A04633",
];

/// Files copied into `<staging>/build/`: the contact allowlist, and the
/// staleness checker finalize ships at the corpus root with the 2 modules it imports.
pub const SUPPORT: [&str; 4] = [
    "pii_contact_allowlist.json",
    "check_current.py",
    "corpus_paths.py",
    "http_fetch.py",
];
pub const SMOKE_QUERY: [&str; 2] = ["general", "deductions"];

pub const OMISSION_REASONS: [&str; 3] = [
    "the Register published no compilation for the version in force then",
    "no version was in force then",
    "the version then starts after the current one, so is not in force yet",
];

const OUTPUT_DEPTH: usize = 990;

mod dated;

use dated::add_compilations;
pub use dated::check_windows;

pub fn quick_error(message: impl Into<String>) -> Exc {
    Exc::Other {
        class: "QuickError",
        message: message.into(),
    }
}

fn copy_file(source: &str, destination: &str) -> Result<(), Exc> {
    std::fs::copy(source, destination).map_err(|e| OsError::new(&e, Some(source), Style::Errno))?;
    Ok(())
}

/// Lay out a stage folder holding `SUPPORT` and `titles_all.json`.
pub fn lay_out(module: &str, scratch: &str, titles: &Json) -> Result<(), Exc> {
    crate::pyos::makedirs(&PyPath::new(scratch))?;
    for name in SUPPORT {
        copy_file(&pypath::join(module, name), &pypath::join(scratch, name))?;
    }
    let points = dumps_with(titles, Some(1), true, false);
    write_text(&pypath::join(scratch, "titles_all.json"), &points)
}

/// Validate `out` is absent or empty, select the 9 preset titles from
/// `titles_principal.json`, and create `<out>.building/build/`.
pub fn prepare(module: &str, out: &str) -> Result<String, Exc> {
    let out_path = Path::new(out);
    if out_path.exists()
        && std::fs::read_dir(out_path)
            .map_err(OsError::with(Some(out), Style::Errno))?
            .next()
            .is_some()
    {
        return Err(quick_error(format!(
            "{out} is not empty; name an absent or empty folder"
        )));
    }
    let principal_path = pypath::join(module, "titles_principal.json");
    let principal_text = crate::pyio::read_text(&principal_path)?;
    let rows = pyjson::loads_standard(&principal_text).map_err(json_error)?;
    let mut titles = Vec::new();
    for row in iterate(&rows)? {
        if let Some(id) = row.get("id").and_then(Json::as_str)
            && PRESET.contains(&id)
        {
            titles.push(row);
        }
    }
    if titles.len() != PRESET.len() {
        return Err(quick_error(
            "titles_principal.json no longer holds every preset Act",
        ));
    }
    let out_p = PyPath::new(out);
    let staging = out_p
        .parent()
        .join(&format!("{}.building", out_p.name()))
        .display();
    if Path::new(&staging).exists() {
        return Err(quick_error(format!(
            "{staging} holds an earlier partial build; remove it first"
        )));
    }
    std::fs::create_dir(&staging).map_err(|e| OsError::new(&e, Some(&staging), Style::Errno))?;
    let build_dir = pypath::join(&staging, "build");
    lay_out(module, &build_dir, &Json::Array(titles))?;
    Ok(staging)
}

/// Abstraction over sub-stage execution so unit tests can mock stages cleanly
/// whilst production runs HTTP stages over one shared `Http` and local stages
/// in subprocesses with `FADDEN_MODULE_DIR=scratch`.
pub trait Runner {
    fn stage(&mut self, scratch: &str, args: &[&str], capture: bool) -> Result<String, Exc>;
    fn download(&mut self, scratch: &str, epub_dir: &str) -> Result<(), Exc>;
    fn retry13(&mut self, scratch: &str, epub_dir: &str) -> Result<(), Exc>;
    fn monotonic(&mut self) -> f64 {
        0.0
    }
    fn print(&mut self, line: &str);
}

/// Live runner using one shared `Http` instance and `binary` for local stages.
pub struct RealRunner<'a> {
    pub binary: String,
    pub http: &'a mut dyn Http,
    pub run: &'a mut Run,
}

impl<'a> RealRunner<'a> {
    fn run_child<T>(&mut self, body: impl FnOnce(&mut dyn Http, &mut Run) -> T) -> T {
        let mut child_run = Run::default();
        let outcome = body(self.http, &mut child_run);
        let stdout = String::from_utf8_lossy(&child_run.stdout).replace("\r\n", "\n");
        let stderr = String::from_utf8_lossy(&child_run.stderr).replace("\r\n", "\n");
        self.run.stdout.extend_from_slice(stdout.as_bytes());
        self.run.stderr.extend_from_slice(stderr.as_bytes());
        outcome
    }

    fn run_inprocess(&mut self, stage: &str, scratch: &str, args: &[&str]) -> Result<(), Exc> {
        let argv: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        let exit = self.run_child(|http, child_run| {
            if stage == "versions" {
                versions::run_cli(http, scratch, &argv, child_run)
            } else {
                match probe13::run(http, scratch, child_run) {
                    Ok(()) => Ok(0),
                    Err(err) => Ok(child_run.uncaught(&err)),
                }
            }
        });
        let code = match exit {
            Ok(c) => c,
            Err(Exit::Help(text)) => {
                self.run.stdout.extend_from_slice(text.as_bytes());
                0
            }
            Err(Exit::Error(text)) => {
                self.run.stderr.extend_from_slice(text.as_bytes());
                2
            }
        };
        if code != 0 {
            return Err(quick_error(format!("the {stage} stage exited {code}")));
        }
        Ok(())
    }
}

/// Run an external executable with `FADDEN_MODULE_DIR=scratch`, returning stdout if `capture`.
pub fn run_subprocess(
    binary: &str,
    scratch: &str,
    args: &[&str],
    capture: bool,
    run: &mut Run,
) -> Result<String, Exc> {
    let mut cmd = Command::new(binary);
    cmd.args(args).env("FADDEN_MODULE_DIR", scratch);
    let output = cmd
        .output()
        .map_err(OsError::with(Some(binary), Style::Errno))?;
    let stdout = String::from_utf8(output.stdout)
        .map_err(|_| Exc::value("stage output is not valid UTF-8"))?
        .replace("\r\n", "\n");
    if !capture {
        run.stdout.extend_from_slice(stdout.as_bytes());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    run.stderr.extend_from_slice(stderr.as_bytes());
    if !output.status.success() {
        let code = output.status.code().unwrap_or(1);
        let name = args.first().copied().unwrap_or(binary);
        return Err(quick_error(format!("the {name} stage exited {code}")));
    }
    Ok(if capture { stdout } else { String::new() })
}

impl<'a> Runner for RealRunner<'a> {
    fn stage(&mut self, scratch: &str, args: &[&str], capture: bool) -> Result<String, Exc> {
        let name = args.first().copied().unwrap_or("");
        if matches!(name, "versions" | "probe13") && !capture {
            self.run_inprocess(name, scratch, &args[1..])?;
            return Ok(String::new());
        }
        run_subprocess(&self.binary, scratch, args, capture, self.run)
    }

    fn download(&mut self, scratch: &str, epub_dir: &str) -> Result<(), Exc> {
        self.run_child(|http, child_run| {
            download::run(http, scratch, epub_dir, download::CRAWL_DELAY, child_run)
        })
    }

    fn retry13(&mut self, scratch: &str, epub_dir: &str) -> Result<(), Exc> {
        self.run_child(|http, child_run| {
            retry13::run(http, scratch, epub_dir, download::CRAWL_DELAY, child_run)
        })
    }

    fn monotonic(&mut self) -> f64 {
        self.http.monotonic()
    }

    fn print(&mut self, line: &str) {
        self.run.print(line);
    }
}

fn recover_missing(runner: &mut dyn Runner, scratch: &str, epub_dir: &str) -> Result<(), Exc> {
    let manifest_text = crate::pyio::read_text(&pypath::join(scratch, "manifest_raw.json"))?;
    let manifest = pyjson::loads_standard(&manifest_text).map_err(json_error)?;
    let has_missing = iterate(&manifest)?
        .into_iter()
        .any(|row| row.get("status").and_then(Json::as_str) == Some("no_epub"));
    if has_missing {
        runner.stage(scratch, &["probe13"], false)?;
        runner.retry13(scratch, epub_dir)?;
    }
    Ok(())
}

const CHECK_PRESET_SQL: &str = "SELECT 1 FROM rows WHERE register_id = ?1 LIMIT 1";

/// Every preset Act must hold indexed rows, or the build is not the preset.
pub fn check_preset(index: &str) -> Result<(), Exc> {
    let to_sqlite = |e: rusqlite::Error| Exc::Sqlite(e.to_string());
    let conn =
        Connection::open_with_flags(index, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(to_sqlite)?;
    let mut stmt = conn.prepare(CHECK_PRESET_SQL).map_err(to_sqlite)?;
    let mut missing = Vec::new();
    for rid in PRESET {
        if !stmt.exists([rid]).map_err(to_sqlite)? {
            missing.push(rid);
        }
    }
    if !missing.is_empty() {
        return Err(quick_error(format!(
            "the index holds no rows for {}",
            missing.join(", ")
        )));
    }
    Ok(())
}

fn assemble(runner: &mut dyn Runner, staging: &str) -> Result<String, Exc> {
    let scratch = pypath::join(staging, "build");
    let epub_dir = pypath::join(staging, "epub");
    runner.stage(&scratch, &["versions"], false)?;
    runner.download(&scratch, &epub_dir)?;
    recover_missing(runner, &scratch, &epub_dir)?;
    for name in ["extract", "pii_scan", "pii_scan2"] {
        runner.stage(&scratch, &[name], false)?;
    }
    runner.stage(&scratch, &["finalize", "--preset"], false)?;
    let index = pypath::join(staging, "index.sqlite");
    runner.stage(
        &scratch,
        &["search", "build", staging, "--out", &index],
        false,
    )?;
    check_preset(&index)?;
    let hit = runner.stage(
        &scratch,
        &[
            "search",
            "query",
            &index,
            SMOKE_QUERY[0],
            SMOKE_QUERY[1],
            "--limit",
            "1",
        ],
        true,
    )?;
    if !hit.starts_with("1. ") {
        return Err(quick_error(format!(
            "the build holds no row for '{}'",
            SMOKE_QUERY.join(" ")
        )));
    }
    Ok(hit)
}

/// Validate a date string as `YYYY-MM-DD`, returning Python's exact argparse
/// type-error wording without prefixing `'argument ...'`.
pub fn validate_in_force_date(value: &str) -> Result<(), String> {
    let q = py::repr_str(value);
    if !pyre::fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", 0, value) {
        return Err(format!("{q} is not a date as YYYY-MM-DD"));
    }
    let year: i64 = value[0..4].parse().unwrap_or(0);
    let month: i64 = value[5..7].parse().unwrap_or(0);
    let day: i64 = value[8..10].parse().unwrap_or(0);
    py::Date::new(year, month, day)
        .map(|_| ())
        .map_err(|err| format!("{q} is not a date: {err}"))
}

fn publish(staging: &str, out: &str) -> Result<(), Exc> {
    let out_path = Path::new(out);
    if out_path.exists() {
        std::fs::remove_dir(out_path).map_err(|e| OsError::new(&e, Some(out), Style::Errno))?;
    }
    std::fs::rename(staging, out).map_err(|e| OsError::new(&e, Some(staging), Style::Errno))?;
    Ok(())
}

fn is_wrapped_failure(err: &Exc) -> bool {
    matches!(
        err,
        Exc::Os(_)
            | Exc::Value { .. }
            | Exc::Runtime(_)
            | Exc::Sqlite(_)
            | Exc::Other {
                class: "fadden.download.DownloadError" | "QuickError",
                ..
            }
    )
}

/// Build beside `out`, then move the checked result to it; returns a query hit.
pub fn build(
    runner: &mut dyn Runner,
    module: &str,
    out: &str,
    dates: &[String],
) -> Result<String, Exc> {
    let staging = prepare(module, out)?;
    let attempt = (|| -> Result<String, Exc> {
        let hit = assemble(runner, &staging)?;
        if !dates.is_empty() {
            add_compilations(runner, module, &staging, dates)?;
        }
        publish(&staging, out)?;
        Ok(hit)
    })();
    match attempt {
        Ok(hit) => Ok(hit),
        Err(err) if is_wrapped_failure(&err) => Err(quick_error(format!(
            "{err}; the partial build stays in {staging}"
        ))),
        Err(err) => Err(err),
    }
}

/// Run `quick` CLI arguments with an explicit `Runner` and module directory.
pub fn run_cli(
    runner: &mut dyn Runner,
    module: &str,
    argv: &[String],
    run: &mut Run,
) -> Result<i32, Exit> {
    let parser = Parser::new("python -m fadden quick")
        .description("Build and index a preset of principal Acts, then print the MCP folder setting.")
        .arg(
            Action::option("--out")
                .required()
                .help("an absent or empty folder"),
        )
        .arg(
            Action::append("--in-force-on", ArgValue::List(Vec::new()))
                .metavar("YYYY-MM-DD")
                .help("also hold each Act's earlier compilation in force on this date; repeat for more"),
        );
    let args = parser.parse(argv)?;
    let out_raw = args.str("out").unwrap_or_default();
    let dates = args.list("in_force_on");
    for d in &dates {
        if let Err(reason) = validate_in_force_date(d) {
            return Err(parser.error(&format!("argument --in-force-on: {reason}")));
        }
    }
    let out = pypath::realpath(&out_raw).unwrap_or_else(|_| pypath::abspath(&out_raw));
    let started = runner.monotonic();
    match build(runner, module, &out, &dates) {
        Ok(hit) => {
            let elapsed = (runner.monotonic() - started).max(0.0);
            let secs = elapsed.round_ties_even() as i64;
            run.stdout.extend_from_slice(hit.as_bytes());
            run.print(&format!(
                "Built and indexed {} Acts in {secs} seconds.",
                PRESET.len()
            ));
            run.print(
                "Set this for the aus-accounting-mcp server, then call search_tax_legislation:",
            );
            run.print(&format!("AUS_ACCOUNTING_CORPUS_ROOT={out}"));
            Ok(0)
        }
        Err(err) if is_wrapped_failure(&err) => {
            run.eprint(&format!("error: {err}"));
            Ok(1)
        }
        Err(err) => Ok(run.uncaught(&err)),
    }
}

/// CLI entrypoint (`python -m fadden quick`).
pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let module = module_dir();
    // Local stages run in child processes of this same build, as Python's
    // quick ran the build `python -m fadden` chose. The path only re-runs
    // this program; nothing is trusted because of it.
    // nosemgrep: rust.lang.security.current-exe.current-exe
    let own = std::env::current_exe();
    let binary = own.map_or_else(|_| "fadden".into(), |p| p.to_string_lossy().into_owned());
    let mut http = http::connect();
    let mut runner_run = Run::default();
    let code = {
        let mut runner = RealRunner {
            binary,
            http: http.as_mut(),
            run: &mut runner_run,
        };
        run_cli(&mut runner, &module, argv, run)
    };
    run.stdout.splice(0..0, runner_run.stdout);
    run.stderr.splice(0..0, runner_run.stderr);
    code
}

#[cfg(test)]
mod tests {
    #[test]
    fn check_preset_refuses_a_missing_or_tableless_index() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.sqlite");
        assert!(matches!(
            check_preset(missing.to_str().unwrap()),
            Err(Exc::Sqlite(_))
        ));
        let empty = dir.path().join("empty.sqlite");
        std::fs::write(&empty, b"").unwrap();
        assert!(matches!(
            check_preset(empty.to_str().unwrap()),
            Err(Exc::Sqlite(_))
        ));
    }

    use super::*;

    fn write_indexed_rows(path: &Path, rids: &[&str]) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE rows (register_id TEXT NOT NULL, section_key TEXT);
             CREATE INDEX rows_section ON rows (register_id, section_key);",
        )
        .unwrap();
        for rid in rids {
            conn.execute(
                "INSERT INTO rows (register_id, section_key) VALUES (?1, '1')",
                [rid],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn check_preset_uses_index_search_and_accepts_complete_or_superset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.sqlite");
        let conn = write_indexed_rows(&path, &PRESET);
        let plan: String = conn
            .query_row(
                &format!("EXPLAIN QUERY PLAN {CHECK_PRESET_SQL}"),
                [PRESET[0]],
                |row| row.get(3),
            )
            .unwrap();
        assert!(
            plan.contains("SEARCH") && plan.contains("rows_section") && !plan.contains("SCAN"),
            "unexpected query plan: {plan}"
        );
        drop(conn);

        assert!(check_preset(path.to_str().unwrap()).is_ok());

        let extra_path = dir.path().join("extra.sqlite");
        let mut extra = Vec::from(PRESET);
        extra.push(PRESET[0]);
        extra.push("C1999A00001");
        drop(write_indexed_rows(&extra_path, &extra));
        assert!(check_preset(extra_path.to_str().unwrap()).is_ok());
    }

    #[test]
    fn check_preset_reports_missing_ids_for_partial_or_empty_index() {
        let dir = tempfile::tempdir().unwrap();
        let partial_path = dir.path().join("partial.sqlite");
        let mut partial: Vec<&str> = PRESET[1..PRESET.len() - 1].to_vec();
        partial.push("C1999A00002");
        drop(write_indexed_rows(&partial_path, &partial));
        let err = check_preset(partial_path.to_str().unwrap()).unwrap_err();
        assert!(matches!(
            err,
            Exc::Other {
                class: "QuickError",
                ..
            }
        ));
        assert_eq!(
            err.to_string(),
            format!(
                "the index holds no rows for {}, {}",
                PRESET[0],
                PRESET[PRESET.len() - 1]
            )
        );

        let empty_path = dir.path().join("empty_rows.sqlite");
        drop(write_indexed_rows(&empty_path, &[]));
        let err = check_preset(empty_path.to_str().unwrap()).unwrap_err();
        assert!(matches!(
            err,
            Exc::Other {
                class: "QuickError",
                ..
            }
        ));
        assert_eq!(
            err.to_string(),
            format!("the index holds no rows for {}", PRESET.join(", "))
        );
    }

    pub(super) struct FailStageRunner(pub &'static str);
    impl Runner for FailStageRunner {
        fn stage(&mut self, _: &str, args: &[&str], _: bool) -> Result<String, Exc> {
            if args.contains(&self.0) {
                Err(Exc::Type("boom".into()))
            } else {
                Ok(String::new())
            }
        }
        fn download(&mut self, _: &str, _: &str) -> Result<(), Exc> {
            Ok(())
        }
        fn retry13(&mut self, _: &str, _: &str) -> Result<(), Exc> {
            Ok(())
        }
        fn print(&mut self, _: &str) {}
    }

    #[test]
    fn quick_runner_inprocess_and_unwrapped_error_paths() {
        let mut tr = FailStageRunner("versions");
        assert_eq!(tr.monotonic(), 0.0);
        tr.print("");
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let mut r = Run::default();
        let argv = vec!["--out".into(), out.to_string_lossy().into()];
        assert_eq!(run_cli(&mut tr, &module_dir(), &argv, &mut r).unwrap(), 1);
        assert!(String::from_utf8_lossy(&r.stderr).contains("TypeError"));

        let staging = dir.path().join("stage");
        std::fs::create_dir_all(staging.join("build")).unwrap();
        std::fs::write(
            staging.join("build").join("manifest_raw.json"),
            r#"[{"status":"no_epub"}]"#,
        )
        .unwrap();
        let conn = Connection::open(staging.join("index.sqlite")).unwrap();
        conn.execute("CREATE TABLE rows (register_id TEXT)", [])
            .unwrap();
        for rid in PRESET {
            conn.execute("INSERT INTO rows (register_id) VALUES (?1)", [rid])
                .unwrap();
        }
        drop(conn);
        let s = staging.to_string_lossy().into_owned();
        assert!(matches!(
            assemble(&mut FailStageRunner("build"), &s),
            Err(Exc::Type(_))
        ));
        assert!(matches!(
            assemble(&mut FailStageRunner("query"), &s),
            Err(Exc::Type(_))
        ));

        let mut http = http::connect();
        let mut rr_run = Run::default();
        let mut rr = RealRunner {
            binary: "fadden".into(),
            http: http.as_mut(),
            run: &mut rr_run,
        };
        let d = dir.path().to_string_lossy().into_owned();
        rr.run_inprocess("versions", &d, &["--help"]).unwrap();
        assert!(
            rr.run_inprocess("versions", &d, &["--no-such-flag"])
                .is_err()
        );
        assert!(rr.run_inprocess("probe13", &d, &[]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn stage_output_that_is_not_utf8_is_refused() {
        let mut run = Run::default();
        let error = run_subprocess("printf", ".", &[r"\377"], true, &mut run)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "stage output is not valid UTF-8");
    }
}
