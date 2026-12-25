// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden/check_current.py`: report which titles in a built corpus the
//! Register has moved on from. Read-only: it reads `sources.json`, asks the
//! Register for each title's current version and writes nothing.
//!
//! The Python module stays beside this stage: finalize ships it, with
//! `corpus_paths.py` and `http_fetch.py`, at a finished corpus's root, so
//! anyone holding the corpus can run it with Python's standard library alone.
//! `tests/corpus/test_rust_parity.py` keeps the two equal.
//!
//! A title is unchanged, superseded (a later compilation is published), has
//! no compilation published (the version in force has no document), is no
//! longer in force (repealed, ceased or sunset) or failed its lookup. The
//! Register reports a repealed title as its own current row, so the row's
//! status is read before its compilation fields; an empty current result is
//! asked again without the `isCurrent` filter, where some versions mean the
//! title has left force and none means the lookup failed.
use super::corpus_paths::{
    abspath, child, compilation_id, corpus_root, register_id, require_builder_layout,
    script_dir_in, version_date, version_rows,
};
use super::http::{self, Http};
use super::{Exc, Run, get, getitem, head, iterate, json_error, pts as text, py_len as len};
use crate::argparse::Exit;
use crate::pyjson::{self, Json};
use crate::pyos;
use crate::pypath;
use crate::pyvalue::str_points;

const USAGE: &str = "usage: fadden check_current [--corpus-dir DIR] [collection]";
const COLLECTIONS: [&str; 3] = ["Act", "LegislativeInstrument", "NotifiableInstrument"];

const API: &str = "https://api.prod.legislation.gov.au/v1";
const DELAY: f64 = 1.5;

/// `"%-<width>s" % value`.
fn padded(value: &Json, width: usize) -> Vec<u32> {
    let mut points = str_points(value);
    points.resize(points.len().max(width), u32::from(' '));
    points
}

/// `a[field][:n]` as `%s` prints it.
fn name(a: &Json, n: usize) -> Result<Vec<u32>, Exc> {
    Ok(str_points(&head(getitem(a, "name")?, n)?))
}

/// The rows for `rid` under `filter`, or None when the lookup failed, answered
/// for another title or was malformed.
fn versions(http: &mut dyn Http, filter: &str, rid: &str) -> Result<Option<Vec<Json>>, Exc> {
    // `urllib.parse.quote`: the filter holds only a validated id, spaces and quotes.
    let filter = filter.replace(' ', "%20").replace('\'', "%27");
    let url = format!(
        "{API}/versions?$top=1&$filter={filter}&$select=titleId,start,compilationNumber,registerId,status"
    );
    Ok(http::fetch_json(http, &url)?.and_then(|d| version_rows(&d, rid).ok()))
}

struct Args {
    corpus_dir: Option<String>,
    collection: Option<String>,
}

fn parse_args(argv: &[String]) -> Result<Args, &'static str> {
    let mut corpus_dir = None;
    let mut positional = Vec::new();
    let mut iter = argv.iter();
    while let Some(arg) = iter.next() {
        if arg == "--corpus-dir" {
            if corpus_dir.is_some() {
                return Err(USAGE);
            }
            let value = iter.next().filter(|v| !v.is_empty()).ok_or(USAGE)?;
            corpus_dir = Some(value.clone());
        } else if let Some(value) = arg.strip_prefix("--corpus-dir=") {
            if corpus_dir.is_some() || value.is_empty() {
                return Err(USAGE);
            }
            corpus_dir = Some(value.to_string());
        } else if arg.starts_with('-') {
            return Err(USAGE);
        } else {
            positional.push(arg.as_str());
        }
    }
    let mut pos = positional.into_iter();
    if corpus_dir.is_none()
        && let Some(first) = pos.next()
    {
        if !first.is_empty() && !COLLECTIONS.contains(&first) && pyos::isdir(first) {
            corpus_dir = Some(first.to_string());
        } else {
            if pos.next().is_some() {
                return Err(USAGE);
            }
            let collection = (!first.is_empty()).then(|| first.to_string());
            return Ok(Args {
                corpus_dir: None,
                collection,
            });
        }
    }
    let collection = pos.next().filter(|w| !w.is_empty()).map(str::to_string);
    if pos.next().is_some() {
        return Err(USAGE);
    }
    Ok(Args {
        corpus_dir,
        collection,
    })
}

/// The corpus's `sources.json`: directly from `corpus_dir` when given, or
/// from the checkout/deployed module root after refusing installed directories.
fn sources(module: &str, corpus_dir: Option<&str>) -> Result<Json, Exc> {
    let root = if let Some(dir) = corpus_dir {
        dir.to_string()
    } else {
        let directory = script_dir_in(module, "check_current.py")?;
        // Finalize ships the Python module at the corpus root, beside sources.json;
        // a checkout's output is under its `corpus/` directory.
        let flat = abspath(module);
        let shipped =
            std::fs::metadata(pypath::join(&flat, "sources.json")).is_ok_and(|m| m.is_file());
        let root = if shipped {
            flat
        } else {
            corpus_root(&directory)
        };
        require_builder_layout(&directory)?;
        root
    };
    let source = crate::pyio::read_text(&child(&root, &["sources.json"])?)?;
    pyjson::loads_standard(&source).map_err(json_error)
}

/// The titles to check, or None once the collection filter has kept none.
fn titles(module: &str, args: &Args, run: &mut Run) -> Result<Option<Json>, Exc> {
    let src = sources(module, args.corpus_dir.as_deref())?;
    // sources.json before instruments were added called this key "acts".
    let mut acts = match get(&src, "titles")? {
        Some(titles) if titles.truthy() => titles.clone(),
        _ => getitem(&src, "acts")?.clone(),
    };
    if let Some(want) = args.collection.as_deref() {
        let mut kept = Vec::new();
        for a in iterate(&acts)? {
            if get(&a, "collection")?.and_then(Json::as_str) == Some(want) {
                kept.push(a);
            }
        }
        if kept.is_empty() {
            run.print(&format!(
                "No titles in collection {}.",
                crate::py::repr_str(want)
            ));
            return Ok(None);
        }
        acts = Json::Array(kept);
    }
    let retrieved = str_points(getitem(&src, "retrieved")?);
    let count = len(&acts)?;
    let minutes = ((count as f64 * DELAY / 60.0).round_ties_even() as i64).max(1);
    run.print_points(
        &[
            text("Built "),
            retrieved,
            text(&format!(
                ". Checking {count} titles against the Register.  Roughly {minutes} minutes.\n"
            )),
        ]
        .concat(),
    )?;
    Ok(Some(acts))
}

/// What the Register says of one title.
enum Outcome {
    Unchanged,
    /// A later compilation is published: its number and start date.
    Superseded(Json, String),
    /// The version in force, from this date, has no document yet.
    Unpublished(String),
    /// Repealed, ceased or sunset.
    Gone,
    Failed,
    /// The current row's date or document id did not validate.
    Unreadable,
}

/// Look up one title. A repealed or ceased title comes back as its own
/// current row, so the status is read before the compilation fields; an empty
/// current result is asked again without the `isCurrent` filter.
fn classify(http: &mut dyn Http, a: &Json, rid: &str) -> Result<Outcome, Exc> {
    let current = format!("titleId eq '{rid}' and isCurrent eq true");
    let Some(rows) = versions(http, &current, rid)? else {
        return Ok(Outcome::Failed);
    };
    let Some(row) = rows.first() else {
        // Every row version_rows returns is this title's.
        let any = versions(http, &format!("titleId eq '{rid}'"), rid)?;
        http.sleep(DELAY);
        return Ok(match any {
            Some(rows) if !rows.is_empty() => Outcome::Gone,
            _ => Outcome::Failed,
        });
    };
    if !matches!(row.get("status"), None | Some(Json::Null))
        && row.get("status").and_then(Json::as_str) != Some("InForce")
    {
        return Ok(Outcome::Gone);
    }
    let Ok((day, document)) =
        version_date(row.get("start")).and_then(|day| compilation_id(row).map(|id| (day, id)))
    else {
        return Ok(Outcome::Unreadable);
    };
    let number = row.get("compilationNumber").unwrap_or(&Json::Null);
    if str_points(number) == str_points(getitem(a, "compilation_number")?)
        && getitem(a, "compilation_date")?.as_str() == Some(day.as_str())
    {
        return Ok(Outcome::Unchanged);
    }
    // A current version with no document is a compilation the Register has
    // yet to publish: re-downloading it answers 404.
    Ok(match document {
        None => Outcome::Unpublished(day),
        Some(_) => Outcome::Superseded(number.clone(), day),
    })
}

/// `"  %-12s " % a["register_id"]`, which every report line starts with.
fn lead(a: &Json) -> Result<Vec<u32>, Exc> {
    Ok([
        text("  "),
        padded(getitem(a, "register_id")?, 12),
        text(" "),
    ]
    .concat())
}

fn run_parsed(http: &mut dyn Http, module: &str, args: &Args, run: &mut Run) -> Result<i32, Exc> {
    let Some(acts) = titles(module, args, run)? else {
        return Ok(0);
    };
    let titles = iterate(&acts)?;
    let mut unchanged = 0;
    let (mut stale, mut nodoc, mut gone, mut errors) = (vec![], vec![], vec![], vec![]);
    for (i, a) in (1..).zip(&titles) {
        let rid = register_id(getitem(a, "register_id")?)?;
        match classify(http, a, &rid)? {
            Outcome::Unchanged => unchanged += 1,
            Outcome::Superseded(number, day) => stale.push((a, number, day)),
            Outcome::Unpublished(day) => nodoc.push((a, day)),
            Outcome::Gone => gone.push(a),
            Outcome::Failed => errors.push(a),
            Outcome::Unreadable => {
                // Python's `continue`: no progress line and one wait.
                errors.push(a);
                http.sleep(DELAY);
                continue;
            }
        }
        if i % 25 == 0 {
            // A run over the whole corpus takes half an hour: show progress now.
            run.print(&format!("  checked {i}/{}", titles.len()));
            run.flush();
        }
        http.sleep(DELAY);
    }
    run.print(&format!(
        "\nunchanged: {unchanged}   superseded: {}   no compilation published: {}   \
         no longer in force: {}   lookup failed: {}",
        stale.len(),
        nodoc.len(),
        gone.len(),
        errors.len()
    ));
    report_moved(run, &nodoc, &stale)?;
    report_gone_and_failed(run, &gone, &errors)?;
    let issues = stale.len() + nodoc.len() + gone.len() + errors.len();
    Ok(i32::from(args.corpus_dir.is_some() && issues > 0))
}

/// Check every title in the corpus `sources.json` names, with the module in
/// `module`. When an explicit corpus directory is supplied (`--corpus-dir` or
/// a positional directory), returns exit status 1 if any title is superseded,
/// unpublished, no longer in force or failed its lookup.
pub fn run_status(
    http: &mut dyn Http,
    module: &str,
    argv: &[String],
    run: &mut Run,
) -> Result<i32, Exc> {
    let args = parse_args(argv).map_err(Exc::value)?;
    run_parsed(http, module, &args, run)
}

/// Check every title in the corpus `sources.json` names, with the module in
/// `module`; `argv[0]`, when given and not empty, keeps one collection.
pub fn run(http: &mut dyn Http, module: &str, argv: &[String], run: &mut Run) -> Result<(), Exc> {
    run_status(http, module, argv, run).map(|_| ())
}

/// Each line is printed before the next is read, so a field missing from a
/// later title fails after the earlier lines, as in Python.
fn report_moved(
    run: &mut Run,
    nodoc: &[(&Json, String)],
    stale: &[(&Json, Json, String)],
) -> Result<(), Exc> {
    if !nodoc.is_empty() {
        run.print(
            "\nNO COMPILATION PUBLISHED for the version now in force. The text here is the last \
             one the Register holds, already marked version_is_current: false. Re-downloading \
             returns 404 until the Register publishes the compilation:",
        );
        for (a, day) in nodoc {
            let held = str_points(getitem(a, "compilation_date")?);
            let since = text(&format!(", in force since {day}  "));
            run.print_points(&[lead(a)?, text("holds "), held, since, name(a, 44)?].concat())?;
        }
    }
    if !stale.is_empty() {
        run.print("\nSUPERSEDED, re-download these:");
        for (a, number, day) in stale {
            let line = [
                lead(a)?,
                text("comp "),
                str_points(getitem(a, "compilation_number")?),
                text(" ("),
                str_points(getitem(a, "compilation_date")?),
                text(") -> comp "),
                str_points(number),
                text(&format!(" ({day})  ")),
                name(a, 55)?,
            ];
            run.print_points(&line.concat())?;
        }
    }
    Ok(())
}

fn report_gone_and_failed(run: &mut Run, gone: &[&Json], errors: &[&Json]) -> Result<(), Exc> {
    if !gone.is_empty() {
        run.print(
            "\nNO LONGER IN FORCE (repealed, or sunset under Part 4 of the Legislation Act 2003). \
             Drop these:",
        );
        for a in gone {
            let collection = get(a, "collection")?
                .filter(|c| c.truthy())
                .cloned()
                .unwrap_or_else(|| Json::str("-"));
            let line = [lead(a)?, padded(&collection, 22), text(" "), name(a, 50)?];
            run.print_points(&line.concat())?;
        }
    }
    if !errors.is_empty() {
        run.print("\nLOOKUP FAILED:");
        for a in errors {
            run.print_points(&[lead(a)?, name(a, 60)?].concat())?;
        }
    }
    Ok(())
}

/// `fadden check_current [--corpus-dir DIR] [collection]`.
pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let mut http = http::connect();
    main_with(http.as_mut(), &super::corpus_paths::module_dir(), argv, run)
}

#[doc(hidden)]
pub fn main_with(
    http: &mut dyn Http,
    module: &str,
    argv: &[String],
    run: &mut Run,
) -> Result<i32, Exit> {
    let args = parse_args(argv).map_err(|usage| Exit::Error(format!("{usage}\n")))?;
    if let Some(dir) = args.corpus_dir.as_deref() {
        let sources_path = pypath::join(dir, "sources.json");
        if !pyos::isdir(dir) || !std::fs::metadata(&sources_path).is_ok_and(|m| m.is_file()) {
            return Err(Exit::Error(format!(
                "fadden check_current: corpus directory {dir:?} must exist and contain sources.json\n"
            )));
        }
    }
    Ok(match run_parsed(http, module, &args, run) {
        Ok(code) => code,
        Err(error) => run.uncaught(&error),
    })
}
