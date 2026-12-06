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
use super::{Exc, Run, get, getitem, head, iterate, json_error, round_half_even};
use crate::argparse::Exit;
use crate::pyjson::{self, Json};
use crate::pypath;
use crate::pyvalue::{str_points, type_name};

const API: &str = "https://api.prod.legislation.gov.au/v1";
const DELAY: f64 = 1.5;

/// `len(value)`, or the TypeError `len` raises.
fn len(value: &Json) -> Result<usize, Exc> {
    match value {
        Json::Array(items) => Ok(items.len()),
        Json::Object(pairs) => Ok(pairs.len()),
        Json::Str(s) => Ok(s.code_points().len()),
        other => Err(Exc::Type(format!(
            "object of type '{}' has no len()",
            type_name(other)
        ))),
    }
}

fn text(s: &str) -> Vec<u32> {
    s.chars().map(u32::from).collect()
}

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

/// The corpus's `sources.json`, after refusing an installed package directory.
fn sources(module: &str) -> Result<Json, Exc> {
    let directory = script_dir_in(module, "check_current.py")?;
    // Finalize ships the Python module at the corpus root, beside sources.json;
    // a checkout's output is under its `corpus/` directory.
    let flat = abspath(module);
    let shipped = std::fs::metadata(pypath::join(&flat, "sources.json")).is_ok_and(|m| m.is_file());
    let root = if shipped {
        flat
    } else {
        corpus_root(&directory)
    };
    require_builder_layout(&directory)?;
    let source = crate::pyio::read_text(&child(&root, &["sources.json"])?)?;
    pyjson::loads_standard(&source).map_err(json_error)
}

/// The titles to check, or None once the collection filter has kept none.
fn titles(module: &str, argv: &[String], run: &mut Run) -> Result<Option<Json>, Exc> {
    let src = sources(module)?;
    // sources.json before instruments were added called this key "acts".
    let mut acts = match get(&src, "titles")? {
        Some(titles) if titles.truthy() => titles.clone(),
        _ => getitem(&src, "acts")?.clone(),
    };
    if let Some(want) = argv.first().filter(|w| !w.is_empty()) {
        let mut kept = Vec::new();
        for a in iterate(&acts)? {
            if get(&a, "collection")?.and_then(Json::as_str) == Some(want.as_str()) {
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
    let minutes = round_half_even(count as f64 * DELAY / 60.0).max(1);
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

/// Check every title in the corpus `sources.json` names, with the module in
/// `module`; `argv[0]`, when given and not empty, keeps one collection.
pub fn run(http: &mut dyn Http, module: &str, argv: &[String], run: &mut Run) -> Result<(), Exc> {
    let Some(acts) = titles(module, argv, run)? else {
        return Ok(());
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
    report_gone_and_failed(run, &gone, &errors)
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

/// `python -m fadden check_current [collection]`: further arguments are ignored.
pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let mut http = http::connect();
    Ok(
        match self::run(http.as_mut(), &super::corpus_paths::module_dir(), argv, run) {
            Ok(()) => 0,
            Err(error) => run.uncaught(&error),
        },
    )
}
