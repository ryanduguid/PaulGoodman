// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The port of `fadden/versions.py` (removed after the port): deduplicate the discovered titles by Register id and
//! resolve each principal title's current version, 8 titles to a request,
//! writing `acts_resolved.json` beside the module. A batch the API cannot
//! answer switches the rest of the run to single-title lookups; an ambiguous
//! batch is retried title by title; a malformed one, or any title left
//! unresolved, stops the stage before anything is written.
use super::as_at::is_date;
use super::corpus_paths::{
    compilation_id, module_dir, register_id, require_builder_layout, script_dir_in, version_date,
    version_rows, write_json_atomic,
};
use super::discover::quote;
use super::http::{self, Http};
use super::{Exc, Run, get, getitem, head, iterate, json_error, probe13};
use crate::argparse::{Action, Exit, Get, Parser};
use crate::pyjson::set_field;
use crate::pyjson::{self, Json, PyStr};
use crate::pypath;
use crate::pyvalue::{self, py_str};

const API: &str = "https://api.prod.legislation.gov.au/v1";
const VERSION_BATCH_SIZE: usize = 8;
const RESOLUTION_DELAY: f64 = 1.5;
const INVALID_BATCH: &str = "invalid version batch; refusing to write acts_resolved.json";
/// The container level at which `json.dump` stops writing acts_resolved.json under
/// `python -m fadden` (CPython 3.15, base revision): a title member nested
/// 989 deep is written, 990 is refused (`tools/stage_depth_probe.py`).
const RESOLVED_DEPTH: usize = 991;

/// `_versions_url(title_ids)`.
fn versions_url(title_ids: &[String]) -> String {
    let mut condition = title_ids
        .iter()
        .map(|rid| format!("titleId eq '{rid}'"))
        .collect::<Vec<_>>()
        .join(" or ");
    if title_ids.len() > 1 {
        condition = format!("({condition})");
    }
    condition.push_str(" and isCurrent eq true");
    let top = if title_ids.len() > 1 {
        title_ids.len() + 1
    } else {
        1
    };
    format!(
        "{API}/versions?$top={top}&$filter={}&$select=titleId,start,compilationNumber,registerId",
        quote(&condition)
    )
}

/// A `ValueError` from the row checks becomes the batch's `RuntimeError`;
/// anything else escapes as Python's would.
fn as_invalid_batch(error: Exc) -> Exc {
    match error {
        Exc::Value { .. } => Exc::Runtime(INVALID_BATCH.into()),
        other => other,
    }
}

/// `_batch_rows(payload, title_ids)`: every row checked; the row of each id
/// in `title_ids` order, or `None` when a valid group needs singleton recovery.
fn batch_rows(payload: &Json, title_ids: &[String]) -> Result<Option<Vec<Json>>, Exc> {
    let invalid = || Exc::Runtime(INVALID_BATCH.into());
    let Some(Json::Array(rows)) = payload.get("value") else {
        return Err(invalid());
    };
    if payload.get("@odata.nextLink").is_some()
        || payload.get("@nextLink").is_some()
        || rows.len() > title_ids.len() + 1
    {
        return Err(invalid());
    }
    let mut by_id: Vec<Option<Json>> = vec![None; title_ids.len()];
    let mut duplicate = false;
    for row in rows {
        if !matches!(row, Json::Object(_)) {
            return Err(invalid());
        }
        let Some(Json::Str(rid)) = row.get("titleId") else {
            return Err(invalid());
        };
        // A lone surrogate can never equal a validated identifier.
        let Some(rid) = rid.as_str().map(str::to_string) else {
            return Err(invalid());
        };
        let Some(slot) = title_ids.iter().position(|id| *id == rid) else {
            return Err(invalid());
        };
        let single = Json::Object(vec![(
            PyStr::Text("value".into()),
            Json::Array(vec![row.clone()]),
        )]);
        version_rows(&single, &rid).map_err(as_invalid_batch)?;
        version_date(row.get("start")).map_err(as_invalid_batch)?;
        compilation_id(row).map_err(as_invalid_batch)?;
        duplicate |= by_id[slot].replace(row.clone()).is_some();
    }
    Ok(if duplicate {
        None
    } else {
        by_id.into_iter().collect()
    })
}

/// Titles by register id, in first-seen order.
type ById = Vec<(String, Json)>;

/// `titles_all.json` deduplicated by register id (the last row wins, the
/// first keeps its place), and its principal titles sorted by name.
fn principal_titles(scratch: &str) -> Result<(ById, Vec<Json>), Exc> {
    let text = crate::pyio::read_text(&pypath::join(scratch, "titles_all.json"))?;
    let rows = pyjson::loads_standard(&text).map_err(json_error)?;

    // Proper dedup by register id: the last row wins, the first keeps its place.
    let mut by_id: ById = Vec::new();
    for row in iterate(&rows)? {
        let rid = register_id(getitem(&row, "id")?)?;
        match by_id.iter_mut().find(|(id, _)| *id == rid) {
            Some(entry) => entry.1 = row,
            None => by_id.push((rid, row)),
        }
    }
    let mut principal = Vec::new();
    for (_, row) in &by_id {
        if get(row, "isPrincipal")?.is_some_and(Json::truthy) {
            principal.push(row.clone());
        }
    }
    let mut names = Vec::with_capacity(principal.len());
    for row in &principal {
        names.push(getitem(row, "name")?.clone());
    }
    let mut order: Vec<usize> = (0..principal.len()).collect();
    crate::pysort::sort(&mut order, |&a, &b| {
        super::rates::py_lt(&names[a], &names[b])
    })?;
    let principal = order.into_iter().map(|i| principal[i].clone()).collect();
    Ok((by_id, principal))
}

/// Resolve every principal title's current version, with the module in `scratch`.
pub fn run(http: &mut dyn Http, scratch: &str, run: &mut Run) -> Result<(), Exc> {
    require_builder_layout(&script_dir_in(scratch, "versions.py")?)?;
    let (by_id, principal) = principal_titles(scratch)?;

    // titles_all.json holds Acts and both kinds of instrument, so both totals
    // count titles; each row's own `collection` says which kind it is.
    let mut by_collection: Vec<(pyvalue::Key, Json, usize)> = Vec::new();
    for (_, row) in &by_id {
        let name = match get(row, "collection")? {
            Some(value) if value.truthy() => value.clone(),
            _ => Json::str("unknown"),
        };
        let key = pyvalue::key(&name).map_err(|_| {
            let kind = pyvalue::type_name(&name);
            Exc::Type(format!(
                "cannot use '{kind}' as a dict key (unhashable type: '{kind}')"
            ))
        })?;
        match by_collection.iter_mut().find(|(k, _, _)| *k == key) {
            Some(entry) => entry.2 += 1,
            None => by_collection.push((key, name, 1)),
        }
    }
    run.print(&format!("distinct in-force titles: {}", by_id.len()));
    run.print(&format!("distinct principal titles:   {}", principal.len()));
    crate::pysort::sort(&mut by_collection, |a, b| super::rates::py_lt(&a.1, &b.1))?;
    // `print("by collection:", ", ".join("%s %d" % ...))`, printed as Python prints a str.
    let mut line: Vec<u32> = "by collection: ".chars().map(u32::from).collect();
    for (position, (_, name, count)) in by_collection.iter().enumerate() {
        if position > 0 {
            line.extend(", ".chars().map(u32::from));
        }
        line.extend(pyvalue::str_points(name));
        line.extend(format!(" {count}").chars().map(u32::from));
    }
    run.print_points(&line)?;

    // Probe the versions filter shape once before looping.
    let probe = http::fetch_json(
        http,
        &format!(
            "{API}/versions?$top=2&$filter={}&$select=titleId,start,compilationNumber,isCurrent",
            quote("titleId eq 'C2004A05138' and isCurrent eq true")
        ),
    )?;
    let shown = match &probe {
        Some(document @ Json::Object(pairs)) if !pairs.is_empty() => {
            document.get("value").cloned().unwrap_or(Json::Null)
        }
        _ => Json::Null,
    };
    let dumped: String = pyvalue::points_lossy(&pyvalue::dumps_line(&shown, true))
        .chars()
        .take(200)
        .collect();
    run.print(&format!("\nprobe isCurrent filter: {dumped}"));
    let has_rows = match &probe {
        Some(Json::Object(pairs)) if !pairs.is_empty() => probe
            .as_ref()
            .and_then(|d| d.get("value"))
            .is_some_and(Json::truthy),
        _ => false,
    };
    if !has_rows {
        // The probe is diagnostic; resolution failures below prevent a partial manifest.
        run.print(
            "!! isCurrent filter probe returned no rows; current-version resolution will still be attempted",
        );
    }

    let (mut resolved, mut failed): (Vec<Json>, Vec<Json>) = (Vec::new(), Vec::new());
    let (mut index, mut batching) = (0, true);
    while index < principal.len() {
        let size = if batching { VERSION_BATCH_SIZE } else { 1 };
        let group = &principal[index..(index + size).min(principal.len())];
        let mut title_ids = Vec::with_capacity(group.len());
        for title in group {
            title_ids.push(register_id(getitem(title, "id")?)?);
        }
        let batch = http::fetch_json(http, &versions_url(&title_ids))?;
        http.sleep(RESOLUTION_DELAY);
        if group.len() > 1 && batch.is_none() {
            // No decoded rows to admit; use the singleton path for this run.
            run.print("!! version batch unavailable; switching to single-title lookups");
            batching = false;
            continue;
        }
        let rows_by_id = if group.len() > 1 {
            batch_rows(batch.as_ref().unwrap_or(&Json::Null), &title_ids)?
        } else {
            Some(Vec::new())
        };
        if rows_by_id.is_none() {
            run.print(&format!(
                "!! ambiguous version batch; retrying {} title(s) individually",
                group.len()
            ));
        }
        for (offset, title) in group.iter().enumerate() {
            let position = index + offset + 1;
            let rid = getitem(title, "id")?;
            let rid_text = py_str(rid);
            let payload = match &rows_by_id {
                None => {
                    let payload =
                        http::fetch_json(http, &versions_url(std::slice::from_ref(&rid_text)))?;
                    http.sleep(RESOLUTION_DELAY);
                    payload.unwrap_or(Json::Null)
                }
                Some(rows) if group.len() > 1 => Json::Object(vec![(
                    PyStr::Text("value".into()),
                    Json::Array(vec![rows[offset].clone()]),
                )]),
                Some(_) => batch.clone().unwrap_or(Json::Null),
            };
            // version_rows and the field checks: a ValueError is a failed title.
            let outcome = (|| -> Result<Option<(Json, String, Option<String>)>, Exc> {
                let versions = version_rows(&payload, &rid_text)?;
                let Some(first) = versions.first() else {
                    return Ok(None);
                };
                let start = version_date(first.get("start"))?;
                let document = compilation_id(first)?;
                Ok(Some((first.clone(), start, document)))
            })();
            // version_rows, version_date and compilation_id only fail with Exc::Value.
            let found = outcome.ok().flatten();
            match found {
                Some((first, start, document)) => {
                    let mut record = title.clone();
                    set_field(&mut record, "versionStart", Json::str(&start));
                    set_field(
                        &mut record,
                        "compilationNumber",
                        first
                            .get("compilationNumber")
                            .cloned()
                            .unwrap_or(Json::Null),
                    );
                    set_field(
                        &mut record,
                        "compilationRegisterId",
                        document.map_or(Json::Null, |d| Json::str(&d)),
                    );
                    resolved.push(record);
                }
                None => failed.push(title.clone()),
            }
            if position % 25 == 0 {
                run.print(&format!(
                    "  resolved {position}/{} (failed {})",
                    principal.len(),
                    failed.len()
                ));
            }
        }
        index += group.len();
    }

    finish(scratch, resolved, &failed, run)
}

/// Report the resolution and write `acts_resolved.json`, or refuse to.
fn finish(scratch: &str, resolved: Vec<Json>, failed: &[Json], run: &mut Run) -> Result<(), Exc> {
    check_resolution(resolved.len(), failed, run)?;
    write_json_atomic(
        &pypath::join(scratch, "acts_resolved.json"),
        &Json::Array(resolved),
        Some(1),
        RESOLVED_DEPTH,
    )
}

fn check_resolution(resolved: usize, failed: &[Json], run: &mut Run) -> Result<(), Exc> {
    run.print(&format!(
        "\nresolved: {resolved}   failed: {}",
        failed.len()
    ));
    for title in failed.iter().take(10) {
        let mut line: Vec<u32> = "   FAILED ".chars().map(u32::from).collect();
        line.extend(pyvalue::str_points(getitem(title, "id")?));
        line.push(u32::from(' '));
        line.extend(pyvalue::str_points(&head(getitem(title, "name")?, 70)?));
        run.print_points(&line)?;
    }
    // The next stage treats acts_resolved.json as a complete work list, so a
    // network or API miss fails the stage instead of shrinking the corpus.
    if !failed.is_empty() {
        return Err(Exc::Runtime(format!(
            "version resolution incomplete for {} title(s); refusing to write acts_resolved.json",
            failed.len()
        )));
    }
    Ok(())
}

/// Why a title has no earlier compilation to fetch for a date.
const IN_FORCE_NOW: &str = "in force now, so the default build holds it";
const NO_DOCUMENT: &str = "the Register published no compilation for the version in force then";
pub(super) const NOT_IN_FORCE: &str = "no version was in force then";
const PAGE_TOO_SHORT: &str = "its newest 60 versions all start after the date";
const NOT_STARTED: &str = "the version then starts after the current one, so is not in force yet";

pub(super) fn is_omission_reason(reason: &str) -> bool {
    matches!(reason, NO_DOCUMENT | NOT_IN_FORCE | NOT_STARTED)
}

enum DatedSkip {
    Current {
        start: String,
        document: Option<String>,
    },
    BeforeFirst(String),
    Omitted(&'static str),
}

type DatedVersion = Result<(Json, String, String), DatedSkip>;

/// The version of a title in force on `on`: the one with `start <= on < end`,
/// the Register's `end` being the next version's start. `Err` names why there
/// is nothing to fetch.
fn version_on(versions: &[Json], on: &str) -> Result<DatedVersion, Exc> {
    let mut found: Option<(&Json, String, Option<String>)> = None;
    let mut earliest: Option<String> = None;
    for version in versions {
        let start = version_date(version.get("start"))?;
        let end = match version.get("end") {
            None => return Err(Exc::value("Register version has no end field")),
            Some(Json::Null) => None,
            Some(value) => Some(
                version_date(Some(value))
                    .map_err(|_| Exc::value("invalid Register version end"))?,
            ),
        };
        compilation_id(version)?;
        if earliest.as_ref().is_none_or(|e| start < *e) {
            earliest = Some(start.clone());
        }
        if start.as_str() <= on && end.as_deref().is_none_or(|e| on < e) {
            if found.is_some() {
                return Err(Exc::value("Register versions overlap on the date"));
            }
            found = Some((version, start, end));
        }
    }
    let Some((version, start, end)) = found else {
        if let Some(start) = earliest.filter(|start| on < start.as_str()) {
            if versions.len() >= probe13::HISTORY_PAGE {
                return Ok(Err(DatedSkip::Omitted(PAGE_TOO_SHORT)));
            }
            return Ok(Err(DatedSkip::BeforeFirst(start)));
        }
        return Ok(Err(DatedSkip::Omitted(NOT_IN_FORCE)));
    };
    match version.get("isCurrent") {
        Some(Json::Bool(true)) => {
            return Ok(Err(DatedSkip::Current {
                start,
                document: compilation_id(version)?,
            }));
        }
        Some(Json::Bool(false)) => {}
        _ => return Err(Exc::value("invalid Register version isCurrent")),
    }
    // Besides the current version, only one that starts after it is open-ended.
    let Some(end) = end else {
        return Ok(Err(DatedSkip::Omitted(NOT_STARTED)));
    };
    if compilation_id(version)?.is_none() {
        return Ok(Err(DatedSkip::Omitted(NO_DOCUMENT)));
    }
    Ok(Ok((version.clone(), start, end)))
}

fn has_continuation(payload: &Json) -> bool {
    payload
        .get("@odata.nextLink")
        .is_some_and(|value| !matches!(value, Json::Null))
}

fn older_version_on(http: &mut dyn Http, rid: &str, on: &str) -> Result<DatedVersion, Exc> {
    // The Register takes a date-time without a zone. Two rows suffice to detect
    // an ambiguous result because every returned window must hold the date.
    let at = format!("{on}T00:00:00");
    let condition =
        format!("titleId eq '{rid}' and start le {at} and (end eq null or end gt {at})");
    let url = format!(
        "{API}/versions?$top=2&$filter={}&$select=titleId,start,end,isCurrent,compilationNumber,registerId",
        quote(&condition)
    );
    let payload = http::fetch_json(http, &url)?;
    http.sleep(RESOLUTION_DELAY);
    let payload = payload.as_ref().unwrap_or(&Json::Null);
    let versions = version_rows(payload, rid)?;
    if versions.len() > 1 || has_continuation(payload) {
        return Err(Exc::value("ambiguous Register versions on the date"));
    }
    let outcome = version_on(&versions, on)?;
    if !versions.is_empty()
        && matches!(
            outcome,
            Err(DatedSkip::Omitted(NOT_IN_FORCE) | DatedSkip::BeforeFirst(_))
        )
    {
        return Err(Exc::value(
            "Register version does not hold the requested date",
        ));
    }
    Ok(outcome)
}

/// Resolve the version of each principal title in force on `on`, one history
/// request per title and a dated lookup if the history runs short. Write an
/// earlier compilation's `acts_resolved.json`:
/// `version_is_current` false and `current_version_start` the next version's
/// start. A title with nothing to fetch for the date is listed and left out;
/// a failed lookup fails the stage, as for current versions.
pub fn run_in_force_on(
    http: &mut dyn Http,
    scratch: &str,
    on: &str,
    run: &mut Run,
) -> Result<(), Exc> {
    resolve_in_force_on(http, scratch, on, false, run)
}

fn resolve_in_force_on(
    http: &mut dyn Http,
    scratch: &str,
    on: &str,
    report: bool,
    run: &mut Run,
) -> Result<(), Exc> {
    if !is_date(on) {
        return Err(Exc::value("--in-force-on must be a date as YYYY-MM-DD"));
    }
    require_builder_layout(&script_dir_in(scratch, "versions.py")?)?;
    let (_, principal) = principal_titles(scratch)?;
    let (mut resolved, mut failed, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for title in &principal {
        let rid = register_id(getitem(title, "id")?)?;
        let payload = http::fetch_json(http, &probe13::history_url(&rid))?;
        http.sleep(RESOLUTION_DELAY);
        match dated_record(
            http,
            title,
            &rid,
            on,
            payload.as_ref().unwrap_or(&Json::Null),
        ) {
            Ok(Ok(record)) => resolved.push(record),
            Ok(Err(reason)) => skipped.push((rid, reason)),
            Err(Exc::Value { .. }) => failed.push(title.clone()),
            Err(other) => return Err(other),
        }
    }
    run.print(&format!(
        "in force on {on}: {} principal title(s)",
        principal.len()
    ));
    for (rid, skip) in &skipped {
        let reason = match skip {
            DatedSkip::Current { .. } => IN_FORCE_NOW,
            DatedSkip::BeforeFirst(_) => NOT_IN_FORCE,
            DatedSkip::Omitted(reason) => reason,
        };
        run.print(&format!("   skipped {rid}: {reason}"));
    }
    if !report {
        return finish(scratch, resolved, &failed, run);
    }
    check_resolution(resolved.len(), &failed, run)?;
    write_dated_resolution(scratch, on, resolved, skipped)
}

fn dated_record(
    http: &mut dyn Http,
    title: &Json,
    rid: &str,
    on: &str,
    payload: &Json,
) -> Result<Result<Json, DatedSkip>, Exc> {
    let versions = version_rows(payload, rid)?;
    let outcome = match version_on(&versions, on)? {
        Err(DatedSkip::Omitted(PAGE_TOO_SHORT)) => older_version_on(http, rid, on)?,
        Err(DatedSkip::Omitted(NOT_IN_FORCE) | DatedSkip::BeforeFirst(_))
            if has_continuation(payload) =>
        {
            older_version_on(http, rid, on)?
        }
        other => other,
    };
    let (version, start, end) = match outcome {
        Ok(resolved) => resolved,
        Err(skip) => return Ok(Err(skip)),
    };
    let mut record = title.clone();
    set_field(&mut record, "versionStart", Json::str(&start));
    set_field(
        &mut record,
        "compilationNumber",
        version
            .get("compilationNumber")
            .cloned()
            .unwrap_or(Json::Null),
    );
    let document = compilation_id(&version)?.map_or(Json::Null, |id| Json::str(&id));
    set_field(&mut record, "compilationRegisterId", document);
    set_field(&mut record, "version_is_current", Json::Bool(false));
    set_field(&mut record, "current_version_start", Json::str(&end));
    Ok(Ok(record))
}

fn write_dated_resolution(
    scratch: &str,
    on: &str,
    resolved: Vec<Json>,
    skipped: Vec<(String, DatedSkip)>,
) -> Result<(), Exc> {
    let mut current = Vec::new();
    let mut omissions = Vec::new();
    for (rid, skip) in skipped {
        match skip {
            DatedSkip::Current { start, document } => current.push(Json::obj([
                ("id", Json::str(&rid)),
                ("versionStart", Json::str(&start)),
                (
                    "compilationRegisterId",
                    document.map_or(Json::Null, |id| Json::str(&id)),
                ),
            ])),
            DatedSkip::BeforeFirst(start) => omissions.push(Json::obj([
                ("register_id", Json::str(&rid)),
                ("reason", Json::str(NOT_IN_FORCE)),
                ("first_version_start", Json::str(&start)),
            ])),
            DatedSkip::Omitted(reason) => omissions.push(Json::obj([
                ("register_id", Json::str(&rid)),
                ("reason", Json::str(reason)),
            ])),
        }
    }
    write_json_atomic(
        &pypath::join(scratch, "dated_resolution.json"),
        &Json::obj([
            ("in_force_on", Json::str(on)),
            ("resolved", Json::Array(resolved)),
            ("current", Json::Array(current)),
            ("omissions", Json::Array(omissions)),
        ]),
        Some(1),
        RESOLVED_DEPTH + 1,
    )
}

/// `python -m fadden versions [--in-force-on YYYY-MM-DD]`: the current
/// versions, or with a date the earlier versions in force on it.
pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let mut http = http::connect();
    run_cli(http.as_mut(), &module_dir(), argv, run)
}

/// Run `versions` CLI arguments with an explicit `Http` client and `scratch` directory.
pub fn run_cli(
    http: &mut dyn Http,
    scratch: &str,
    argv: &[String],
    run: &mut Run,
) -> Result<i32, Exit> {
    let parser = Parser::new("python -m fadden versions")
        .description(
            "Resolve each principal title's current version, or the version in force on a date.",
        )
        .arg(
            Action::option("--in-force-on")
                .metavar("YYYY-MM-DD")
                .help("resolve the earlier compilations in force on this date"),
        )
        .arg(
            Action::flag("--report-omissions")
                .help("write the dated roster and omissions together"),
        );
    let args = parser.parse(argv)?;
    let on = args.str("in_force_on");
    let report = args.flag("report_omissions");
    if report && on.is_none() {
        return Err(parser.error("--report-omissions requires --in-force-on"));
    }
    if let Some(on) = on.as_deref().filter(|on| !is_date(on)) {
        return Err(parser.error(&format!(
            "--in-force-on must be YYYY-MM-DD, not {}",
            crate::py::repr_str(on)
        )));
    }
    let outcome = match on {
        Some(on) => resolve_in_force_on(http, scratch, &on, report, run),
        None => self::run(http, scratch, run),
    };
    Ok(match outcome {
        Ok(()) => 0,
        Err(error) => run.uncaught(&error),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct UncaughtHttp(usize);
    impl Http for UncaughtHttp {
        fn get(
            &mut self,
            _: &str,
            _: Option<usize>,
            _: &mut http::Request,
        ) -> Result<http::Response, http::Failure> {
            self.0 += 1;
            if self.0 == 1 {
                return Ok(http::Response {
                    url: String::new(),
                    content_type: "application/json".into(),
                    body: br#"{"value":[],"@odata.nextLink":"https://example.invalid/next"}"#
                        .to_vec(),
                });
            }
            Err(http::Failure::Uncaught {
                class: "UnicodeEncodeError",
                message: "boom".into(),
            })
        }
        fn sleep(&mut self, _: f64) {}
        fn today(&mut self) -> String {
            "2026-01-01".into()
        }
    }

    #[test]
    fn only_a_short_nonempty_history_can_prove_a_date_before_inception() {
        let row = |start: &str, end: &str| {
            Json::obj([
                ("start", Json::str(start)),
                ("end", Json::str(end)),
                ("registerId", Json::Null),
            ])
        };
        let later = row("2024-07-01", "2025-07-01");
        let earlier = row("2022-07-01", "2023-07-01");
        let dates = [later.clone(), earlier];
        assert!(
            matches!(version_on(&dates, "2022-06-30").unwrap(), Err(DatedSkip::BeforeFirst(start)) if start == "2022-07-01")
        );
        for rows in [&dates[..], &[]] {
            assert!(matches!(
                version_on(rows, "2024-06-30").unwrap(),
                Err(DatedSkip::Omitted(NOT_IN_FORCE))
            ));
        }
        assert!(matches!(
            version_on(&vec![later; probe13::HISTORY_PAGE], "2022-06-30").unwrap(),
            Err(DatedSkip::Omitted(PAGE_TOO_SHORT))
        ));
    }

    #[test]
    fn a_version_with_an_invalid_end_is_refused() {
        let version = Json::obj([
            ("start", Json::str("2025-01-01")),
            ("end", Json::str("soon")),
        ]);
        let error = version_on(&[version], "2025-06-01").err().unwrap();
        assert_eq!(error.to_string(), "invalid Register version end");
    }

    #[test]
    fn versions_batch_validation_and_cli_edge_cases() {
        assert_eq!(as_invalid_batch(Exc::Runtime("x".into())).to_string(), "x");
        let ids = vec!["C2004A05138".to_string()];
        let mk = |row: Json| Json::obj([("value", Json::Array(vec![row]))]);
        assert!(batch_rows(&mk(Json::obj([("titleId", Json::Int(1.into()))])), &ids).is_err());
        assert!(
            batch_rows(
                &mk(Json::obj([(
                    "titleId",
                    Json::Str(PyStr::Lone(vec![0xd800]))
                )])),
                &ids
            )
            .is_err()
        );
        let good = Json::obj([
            ("titleId", Json::str("C2004A05138")),
            ("start", Json::str("2025-01-01T00:00:00Z")),
            ("compilationNumber", Json::str("C1")),
            ("registerId", Json::str("C2025C00001")),
        ]);
        let dup = Json::obj([("value", Json::Array(vec![good.clone(), good]))]);
        assert_eq!(batch_rows(&dup, &ids).unwrap(), None);
        let mut h = UncaughtHttp(1);
        h.sleep(0.0);
        assert_eq!(h.today(), "2026-01-01");
        let mut r = Run::default();
        assert!(resolve_in_force_on(&mut h, ".", "bad", false, &mut r).is_err());
        assert!(run_cli(&mut h, ".", &["--report-omissions".into()], &mut r).is_err());
        let dir = tempfile::tempdir().unwrap();
        let build = dir.path().join("build");
        std::fs::create_dir(&build).unwrap();
        let b = build.to_string_lossy().into_owned();
        std::fs::write(
            build.join("titles_all.json"),
            r#"[{"id":"C2004A05138","name":"Act","isPrincipal":true,"collection":[1]}]"#,
        )
        .unwrap();
        assert!(matches!(run(&mut h, &b, &mut r), Err(Exc::Type(m)) if m.contains("unhashable")));
        std::fs::write(
            build.join("titles_all.json"),
            r#"[{"id":"C2004A05138","name":"Act","isPrincipal":true,"collection":"Act"}]"#,
        )
        .unwrap();
        let mut dated_http = UncaughtHttp(0);
        assert!(matches!(
            resolve_in_force_on(&mut dated_http, &b, "2025-01-01", false, &mut r),
            Err(Exc::UnicodeEncode(_))
        ));
    }
}
