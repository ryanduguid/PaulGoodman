// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden diff ROOT REGISTER_ID SECTION FROM_DATE TO_DATE`: which compilation of a
//! title is in force on each of 2 dates, and a line diff of one section between them.
//! `fadden diff_title ROOT REGISTER_ID FROM_DATE TO_DATE` names the same 2 compilations
//! and lists the sections added, removed and changed between them, as `compare_builds`
//! decides them (text or heading differs), without their text.
//!
//! Reads the root's `markdown/<id>/sections.jsonl` and each
//! `compilations/<date>/markdown/<id>/sections.jsonl` that `quick --in-force-on` or
//! `dist` laid out. A compilation is in force from its `compilation_date` until its
//! `superseded_from`, the day the next one starts; the current one, which has none,
//! answers only up to the day the build retrieved it. A date no held compilation
//! covers is refused with the windows the corpus does hold. The comparison covers the
//! derived reading view, not the authorised text, and is no finding about an
//! amendment's legal effect.
use super::as_at::is_date;
use super::compare_builds::{compare_title, load_rows};
use super::compilations::{FOLDER, names, overlaps};
use super::corpus_paths::{child, register_id_str};
use super::{Exc, Run};
use crate::argparse::{Action, Exit, Get, Parser};
use crate::pyjson::{Json, obj, text_json};
use crate::pyvalue::{dumps_line, py_str, str_points};

/// Unchanged lines printed either side of a change.
const CONTEXT: usize = 2;

/// One compilation of the title, as its rows record it.
struct Compilation {
    start: String,
    /// The day the next compilation starts; None for the current one.
    end: Option<String>,
    retrieved: String,
    number: Json,
    rows: Vec<Json>,
}

impl Compilation {
    fn holds(&self, on: &str) -> bool {
        self.start.as_str() <= on
            && self
                .end
                .as_ref()
                .map_or(on <= self.retrieved.as_str(), |end| on < end.as_str())
    }

    fn span(&self) -> String {
        match &self.end {
            Some(end) => format!("from {} until {end}", self.start),
            None => format!("from {}, retrieved {}", self.start, self.retrieved),
        }
    }

    fn listing(&self) -> Json {
        obj(vec![
            ("compilation_number", self.number.clone()),
            ("compilation_date", Json::str(&self.start)),
            (
                "superseded_from",
                self.end.as_deref().map_or(Json::Null, Json::str),
            ),
            ("retrieved", Json::str(&self.retrieved)),
        ])
    }
}

/// The compilation `rows` belong to, refusing rows that disagree on its window and
/// a dated folder's compilation with no end, which only the root may hold.
fn compilation(file: &str, rows: Vec<Json>, dated: bool) -> Result<Compilation, Exc> {
    let first = &rows[0];
    for name in ["superseded_from", "retrieved"] {
        if rows.iter().any(|row| row.get(name) != first.get(name)) {
            return Err(Exc::value(format!("{file}: rows disagree on {name}")));
        }
    }
    let date = |name: &str| {
        first
            .get(name)
            .and_then(Json::as_str)
            .filter(|text| is_date(text))
            .map(str::to_string)
            .ok_or_else(|| Exc::value(format!("{file}: {name} is not a YYYY-MM-DD date")))
    };
    let end = match first.get("superseded_from") {
        None | Some(Json::Null) => None,
        Some(_) => Some(date("superseded_from")?),
    };
    if dated && end.is_none() {
        return Err(Exc::value(format!(
            "{file}: superseded_from is missing; a dated folder holds only earlier compilations"
        )));
    }
    Ok(Compilation {
        start: date("compilation_date")?,
        end,
        retrieved: date("retrieved")?,
        number: first
            .get("compilation_number")
            .cloned()
            .unwrap_or(Json::Null),
        rows,
    })
}

/// Every compilation of `rid` the root and its dated folders hold, oldest first;
/// a compilation held in more than one place is listed once, its copies' rows identical,
/// and overlapping windows are refused.
fn held(root: &str, rid: &str) -> Result<Vec<Compilation>, Exc> {
    let mut bases = vec![root.to_string()];
    let folder = child(root, &[FOLDER])?;
    if crate::pyos::isdir(&folder) {
        for on in names(&folder)?.into_iter().filter(|name| is_date(name)) {
            bases.push(child(&folder, &[&on])?);
        }
    }
    let mut found: Vec<Compilation> = Vec::new();
    for base in bases {
        let file = child(&base, &["markdown", rid, "sections.jsonl"])?;
        if !std::path::Path::new(&file).is_file() {
            continue;
        }
        let rows = load_rows(&base, rid)?;
        if rows.is_empty() {
            continue;
        }
        let held = compilation(&file, rows, base != root)?;
        match found
            .iter()
            .find(|c| c.start == held.start && c.end == held.end)
        {
            None => found.push(held),
            Some(copy) if copy.rows == held.rows => {}
            Some(copy) => {
                return Err(Exc::value(format!(
                    "2 copies of the compilation of {rid} {} differ",
                    copy.span()
                )));
            }
        }
    }
    let windows = found
        .iter()
        .map(|c| (c.start.clone(), c.end.clone()))
        .collect();
    if let Some(problem) = overlaps(rid, windows).into_iter().next() {
        return Err(Exc::value(problem));
    }
    if found.is_empty() {
        return Err(Exc::value(format!("{rid} is not in this corpus")));
    }
    found.sort_by(|a, b| a.start.cmp(&b.start));
    Ok(found)
}

/// The row holding section `label`, refusing a label the compilation repeats.
fn section<'a>(compilation: &'a Compilation, label: &str) -> Result<Option<&'a Json>, Exc> {
    let rows: Vec<&Json> = compilation
        .rows
        .iter()
        .filter(|row| row.get("section").and_then(Json::as_str) == Some(label))
        .collect();
    match rows.as_slice() {
        [] => Ok(None),
        [row] => Ok(Some(row)),
        more => Err(Exc::value(format!(
            "s {label} appears {} times in the compilation {}; diff needs a label it holds once",
            more.len(),
            compilation.span()
        ))),
    }
}

/// A row's text as lines of code points; an absent row has none.
fn lines(row: Option<&Json>) -> Vec<Vec<u32>> {
    row.map_or_else(Vec::new, |row| {
        str_points(row.at("text"))
            .split(|&c| c == u32::from('\n'))
            .map(<[u32]>::to_vec)
            .collect()
    })
}

/// Each line of `old` and `new` in order, marked ' ' (both), '-' (old only) or '+'
/// (new only), from a longest common subsequence.
fn line_diff<'a>(old: &'a [Vec<u32>], new: &'a [Vec<u32>]) -> Vec<(char, &'a [u32])> {
    let (n, m) = (old.len(), new.len());
    let mut common = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            common[i][j] = if old[i] == new[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n || j < m {
        if i < n && j < m && old[i] == new[j] {
            out.push((' ', &old[i][..]));
            (i, j) = (i + 1, j + 1);
        } else if i < n && (j == m || common[i + 1][j] >= common[i][j + 1]) {
            out.push(('-', &old[i][..]));
            i += 1;
        } else {
            out.push(('+', &new[j][..]));
            j += 1;
        }
    }
    out
}

fn parser() -> Parser {
    Parser::new("python -m fadden diff")
        .description(
            "Show which held compilation of a title is in force on each of 2 dates, and a \
             line diff of one section between them.",
        )
        .arg(Action::positional("corpus_root").help("corpus root built by quick or dist"))
        .arg(Action::positional("register_id").help("the title's Register id"))
        .arg(
            Action::positional("section")
                .help("section label as the build writes it, such as 104-10"),
        )
        .arg(Action::positional("from_date").help("earlier date, YYYY-MM-DD"))
        .arg(Action::positional("to_date").help("later date, YYYY-MM-DD"))
        .arg(Action::flag("--json").help("print one JSON object"))
}

struct Request {
    root: String,
    rid: String,
    label: String,
    dates: [String; 2],
    json: bool,
}

/// The validated `from_date` and `to_date`, the earlier first.
fn dates(args: &crate::argparse::Namespace) -> Result<[String; 2], Exc> {
    let arg = |name: &str| args.str(name).unwrap_or_default();
    let dates = [arg("from_date"), arg("to_date")];
    for date in &dates {
        if !is_date(date) {
            return Err(Exc::value(format!("dates must be YYYY-MM-DD, not {date}")));
        }
    }
    if dates[0] >= dates[1] {
        return Err(Exc::value("FROM_DATE must be before TO_DATE"));
    }
    Ok(dates)
}

fn request(args: &crate::argparse::Namespace) -> Result<Request, Exc> {
    let arg = |name: &str| args.str(name).unwrap_or_default();
    let dates = dates(args)?;
    Ok(Request {
        root: arg("corpus_root"),
        rid: register_id_str(&arg("register_id"))?,
        label: arg("section"),
        dates,
        json: args.flag("json"),
    })
}

/// The held compilation in force on `on`, or a refusal naming the windows held.
fn in_force<'a>(held: &'a [Compilation], rid: &str, on: &str) -> Result<&'a Compilation, Exc> {
    held.iter().find(|c| c.holds(on)).ok_or_else(|| {
        let spans: Vec<String> = held.iter().map(Compilation::span).collect();
        Exc::value(format!(
            "this corpus holds no compilation of {rid} in force on {on}; it holds compilations {}",
            spans.join("; ")
        ))
    })
}

pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let args = parser().parse(argv)?;
    let result = diff(&args, run);
    finish(run, result)
}

/// The exit status for a stage's result: a refusal prints its reason and exits 1.
fn finish(run: &mut Run, result: Result<(), Exc>) -> Result<i32, Exit> {
    match result {
        Ok(()) => Ok(0),
        Err(error @ (Exc::Os(_) | Exc::Value { .. })) => {
            run.eprint(&format!("error: {error}"));
            Ok(1)
        }
        Err(error) => Ok(run.uncaught(&error)),
    }
}

fn diff(args: &crate::argparse::Namespace, run: &mut Run) -> Result<(), Exc> {
    let request = request(args)?;
    let held = held(&request.root, &request.rid)?;
    let found = find(&request, &held)?;
    let [old, new] = found.rows.map(lines);
    let ops = if found.same() {
        Vec::new()
    } else {
        line_diff(&old, &new)
    };
    if request.json {
        print_json(run, &found, &ops)
    } else {
        print_text(run, &found, &ops)
    }
}

/// What `diff` found: the compilation in force on each date and its section row.
struct Found<'a> {
    request: &'a Request,
    held: &'a [Compilation],
    sides: [&'a Compilation; 2],
    rows: [Option<&'a Json>; 2],
    headings: [Json; 2],
}

impl Found<'_> {
    fn same(&self) -> bool {
        std::ptr::eq(self.sides[0], self.sides[1])
    }
}

fn find<'a>(request: &'a Request, held: &'a [Compilation]) -> Result<Found<'a>, Exc> {
    let (rid, label) = (&request.rid, &request.label);
    let from = in_force(held, rid, &request.dates[0])?;
    let to = in_force(held, rid, &request.dates[1])?;
    let rows = [section(from, label)?, section(to, label)?];
    if rows.iter().all(Option::is_none) {
        return Err(Exc::value(format!(
            "s {label} is in neither compilation of {rid}"
        )));
    }
    let headings = rows.map(|row| row.map_or(Json::Null, |row| row.at("heading").clone()));
    Ok(Found {
        request,
        held,
        sides: [from, to],
        rows,
        headings,
    })
}

/// The JSON fields naming `compilation`, the one in force on `date`.
fn side_fields(date: &str, compilation: &Compilation) -> Vec<(&'static str, Json)> {
    vec![
        ("date", Json::str(date)),
        ("compilation_number", compilation.number.clone()),
        ("compilation_date", Json::str(&compilation.start)),
        (
            "superseded_from",
            compilation.end.as_deref().map_or(Json::Null, Json::str),
        ),
    ]
}

/// The text line naming `compilation`, the one in force on `date`.
fn side_line(date: &str, compilation: &Compilation) -> String {
    format!(
        "  {date}: compilation {} in force {}",
        py_str(&compilation.number),
        compilation.span()
    )
}

/// What to say when both dates fall in one compilation.
fn same_notice(held: &[Compilation]) -> String {
    let spans: Vec<String> = held.iter().map(Compilation::span).collect();
    format!(
        "Both dates fall in one compilation; this corpus holds no other between them, so it shows no change. It holds compilations {}.",
        spans.join("; ")
    )
}

const CAVEAT: &str = "This compares the derived reading view; read both compilations on the \
                      Register before relying on a change.";

fn print_json(run: &mut Run, found: &Found<'_>, ops: &[(char, &[u32])]) -> Result<(), Exc> {
    let side = |i: usize| {
        let mut fields = side_fields(&found.request.dates[i], found.sides[i]);
        fields.push((
            "row_id",
            found.rows[i].map_or(Json::Null, |row| row.at("row_id").clone()),
        ));
        fields.push(("heading", found.headings[i].clone()));
        obj(fields)
    };
    let lines = ops
        .iter()
        .map(|(op, text)| {
            obj(vec![
                ("op", Json::str(&op.to_string())),
                ("text", text_json(text.to_vec())),
            ])
        })
        .collect();
    let report = obj(vec![
        ("register_id", Json::str(&found.request.rid)),
        ("section", Json::str(&found.request.label)),
        ("from", side(0)),
        ("to", side(1)),
        ("same_compilation", Json::Bool(found.same())),
        (
            "held",
            Json::Array(found.held.iter().map(Compilation::listing).collect()),
        ),
        (
            "heading_changed",
            Json::Bool(found.headings[0] != found.headings[1]),
        ),
        ("lines", Json::Array(lines)),
    ]);
    run.print_points(&dumps_line(&report, false))
}

fn print_text(run: &mut Run, found: &Found<'_>, ops: &[(char, &[u32])]) -> Result<(), Exc> {
    let (rid, label) = (&found.request.rid, &found.request.label);
    run.print(&format!("{rid} s {label}"));
    for (i, compilation) in found.sides.into_iter().enumerate() {
        let row = match found.rows[i] {
            Some(row) => format!("row {}", py_str(row.at("row_id"))),
            None => format!("which does not hold s {label}"),
        };
        run.print(&format!(
            "{}, {row}",
            side_line(&found.request.dates[i], compilation)
        ));
    }
    if found.same() {
        run.print(&same_notice(found.held));
    } else {
        if found.headings[0] != found.headings[1] {
            for (mark, heading) in ['-', '+'].into_iter().zip(&found.headings) {
                run.print(&format!("  heading {mark} {}", py_str(heading)));
            }
        }
        print_ops(run, ops)?;
        let count = |mark: char| ops.iter().filter(|(op, _)| *op == mark).count();
        run.print(&format!(
            "{} lines removed, {} added.",
            count('-'),
            count('+')
        ));
    }
    run.print(CAVEAT);
    Ok(())
}

/// Changed lines with `CONTEXT` unchanged lines either side; `...` marks a gap.
fn print_ops(run: &mut Run, ops: &[(char, &[u32])]) -> Result<(), Exc> {
    let mut gap = false;
    for (index, (mark, text)) in ops.iter().enumerate() {
        let near = &ops[index.saturating_sub(CONTEXT)..(index + CONTEXT + 1).min(ops.len())];
        if near.iter().all(|(op, _)| *op == ' ') {
            gap = true;
            continue;
        }
        if gap {
            run.print("  ...");
            gap = false;
        }
        let mut line: Vec<u32> = format!("  {mark} ").chars().map(u32::from).collect();
        line.extend_from_slice(text);
        run.print_points(&line)?;
    }
    if gap {
        run.print("  ...");
    }
    Ok(())
}

fn title_parser() -> Parser {
    Parser::new("python -m fadden diff_title")
        .description(
            "Show which held compilation of a title is in force on each of 2 dates, and the \
             sections added, removed and changed between them, matched on container and \
             label: one that moved or whose container was retitled is listed as removed and \
             added.",
        )
        .arg(Action::positional("corpus_root").help("corpus root built by quick or dist"))
        .arg(Action::positional("register_id").help("the title's Register id"))
        .arg(Action::positional("from_date").help("earlier date, YYYY-MM-DD"))
        .arg(Action::positional("to_date").help("later date, YYYY-MM-DD"))
        .arg(Action::flag("--json").help("print one JSON object"))
}

pub fn title_main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let args = title_parser().parse(argv)?;
    let result = title(&args, run);
    finish(run, result)
}

/// The items of the report's `name` list.
fn items<'a>(report: &'a Json, name: &str) -> &'a [Json] {
    let list = report.at(name);
    let Json::Array(v) = list else { unreachable!() };
    v
}

/// The labels listed as both removed and added: those sections may have moved, or sit in
/// a container that was retitled.
fn moved(report: &Json) -> Vec<Json> {
    let removed = items(report, "removed");
    let mut labels: Vec<Json> = Vec::new();
    for item in items(report, "added") {
        let label = item.at("section");
        if label.truthy()
            && !labels.contains(label)
            && removed.iter().any(|r| r.at("section") == label)
        {
            labels.push(label.clone());
        }
    }
    labels
}

fn title(args: &crate::argparse::Namespace, run: &mut Run) -> Result<(), Exc> {
    let dates = dates(args)?;
    let rid = register_id_str(&args.str("register_id").unwrap_or_default())?;
    let held = held(&args.str("corpus_root").unwrap_or_default(), &rid)?;
    let sides = [
        in_force(&held, &rid, &dates[0])?,
        in_force(&held, &rid, &dates[1])?,
    ];
    // One compilation on both dates compares with itself: nothing is added, removed or changed.
    let report = compare_title(&sides[0].rows, &sides[1].rows)?;
    let same = std::ptr::eq(sides[0], sides[1]);
    if args.flag("json") {
        let mut pairs = vec![("register_id", Json::str(&rid))];
        for (name, i) in [("from", 0), ("to", 1)] {
            pairs.push((name, obj(side_fields(&dates[i], sides[i]))));
        }
        pairs.push(("same_compilation", Json::Bool(same)));
        pairs.push((
            "held",
            Json::Array(held.iter().map(Compilation::listing).collect()),
        ));
        for name in ["added", "removed", "changed"] {
            pairs.push((name, report.at(name).clone()));
        }
        pairs.push(("moved_candidates", Json::Array(moved(&report))));
        return run.print_points(&dumps_line(&obj(pairs), false));
    }
    run.print(&format!("{rid} sections"));
    for i in 0..2 {
        run.print(&side_line(&dates[i], sides[i]));
    }
    if same {
        run.print(&same_notice(&held));
    } else {
        print_changes(run, &report);
    }
    run.print(CAVEAT);
    Ok(())
}

/// The listed sections, their count line and the note on any that may have moved.
fn print_changes(run: &mut Run, report: &Json) {
    for (name, mark) in [("added", '+'), ("removed", '-'), ("changed", '~')] {
        for item in items(report, name) {
            run.print(&place_line(mark, item));
        }
    }
    let count = |name: &str| items(report, name).len();
    run.print(&format!(
        "{} added, {} removed, {} changed.",
        count("added"),
        count("removed"),
        count("changed")
    ));
    let moved: Vec<String> = moved(report)
        .iter()
        .map(|label| format!("s {}", py_str(label)))
        .collect();
    if !moved.is_empty() {
        run.print(&format!(
            "Sections listed as both removed and added ({}) may have moved or had their \
             container retitled; fadden diff on a section shows its text.",
            moved.join(", ")
        ));
    }
}

/// One listed section: its mark, label and heading, then its container and, for a
/// changed one, what changed.
fn place_line(mark: char, item: &Json) -> String {
    let section = item.at("section");
    let label = if section.truthy() {
        format!("s {}", py_str(section))
    } else {
        "(no section label)".to_string()
    };
    let mut line = format!("  {mark} {label}  {}", py_str(item.at("heading")));
    if item.at("container").truthy() {
        line.push_str(&format!(" [in {}]", py_str(item.at("container"))));
    }
    if let Some(change) = item.get("change").and_then(Json::as_str) {
        line.push_str(&format!(" ({change})"));
    }
    line
}
