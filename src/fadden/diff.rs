// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden diff ROOT REGISTER_ID SECTION FROM_DATE TO_DATE`: which compilation of a
//! title is in force on each of 2 dates, and a line diff of one section between them.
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
use super::compare_builds::load_rows;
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

/// The compilation `rows` belong to, refusing a window its first row cannot give.
fn compilation(file: &str, rows: Vec<Json>) -> Result<Compilation, Exc> {
    let first = &rows[0];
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
/// a compilation held in more than one place is listed once, and overlapping
/// windows are refused.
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
        let held = compilation(&file, rows)?;
        if !found
            .iter()
            .any(|c| c.start == held.start && c.end == held.end)
        {
            found.push(held);
        }
    }
    let windows = found
        .iter()
        .map(|c| (c.start.clone(), c.end.clone()))
        .collect();
    if let Some(problem) = overlaps(rid, windows).into_iter().next() {
        return Err(Exc::value(problem));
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

fn request(args: &crate::argparse::Namespace) -> Result<Request, Exc> {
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
    match diff(&args, run) {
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
    let (rid, label) = (&request.rid, &request.label);
    let held = held(&request.root, rid)?;
    if held.is_empty() {
        return Err(Exc::value(format!("{rid} is not in this corpus")));
    }
    let [from, to] = [0, 1].map(|i| in_force(&held, rid, &request.dates[i]));
    let (from, to) = (from?, to?);
    let same = std::ptr::eq(from, to);
    let rows = [section(from, label)?, section(to, label)?];
    if rows.iter().all(Option::is_none) {
        return Err(Exc::value(format!(
            "s {label} is in neither compilation of {rid}"
        )));
    }
    let (old, new) = (lines(rows[0]), lines(rows[1]));
    let ops = if same {
        Vec::new()
    } else {
        line_diff(&old, &new)
    };
    let heading = |row: Option<&Json>| row.map_or(Json::Null, |row| row.at("heading").clone());
    let headings = [heading(rows[0]), heading(rows[1])];
    if request.json {
        let side = |i: usize, compilation: &Compilation| {
            obj(vec![
                ("date", Json::str(&request.dates[i])),
                ("compilation_number", compilation.number.clone()),
                ("compilation_date", Json::str(&compilation.start)),
                (
                    "superseded_from",
                    compilation.end.as_deref().map_or(Json::Null, Json::str),
                ),
                (
                    "row_id",
                    rows[i].map_or(Json::Null, |row| row.at("row_id").clone()),
                ),
                ("heading", headings[i].clone()),
            ])
        };
        let report = obj(vec![
            ("register_id", Json::str(rid)),
            ("section", Json::str(label)),
            ("from", side(0, from)),
            ("to", side(1, to)),
            ("same_compilation", Json::Bool(same)),
            (
                "held",
                Json::Array(held.iter().map(Compilation::listing).collect()),
            ),
            ("heading_changed", Json::Bool(headings[0] != headings[1])),
            (
                "lines",
                Json::Array(
                    ops.iter()
                        .map(|(op, text)| {
                            obj(vec![
                                ("op", Json::str(&op.to_string())),
                                ("text", text_json(text.to_vec())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]);
        return run.print_points(&dumps_line(&report, false));
    }
    run.print(&format!("{rid} s {label}"));
    for (i, compilation) in [from, to].into_iter().enumerate() {
        let row = match rows[i] {
            Some(row) => format!("row {}", py_str(row.at("row_id"))),
            None => format!("which does not hold s {label}"),
        };
        run.print(&format!(
            "  {}: compilation {} in force {}, {row}",
            request.dates[i],
            py_str(&compilation.number),
            compilation.span()
        ));
    }
    if same {
        let spans: Vec<String> = held.iter().map(Compilation::span).collect();
        run.print(&format!(
            "Both dates fall in one compilation; this corpus holds no other between them, so it shows no change. It holds compilations {}.",
            spans.join("; ")
        ));
    } else {
        if headings[0] != headings[1] {
            for (mark, heading) in ['-', '+'].into_iter().zip(&headings) {
                run.print(&format!("  heading {mark} {}", py_str(heading)));
            }
        }
        print_ops(run, &ops)?;
        let count = |mark: char| ops.iter().filter(|(op, _)| *op == mark).count();
        run.print(&format!(
            "{} lines removed, {} added.",
            count('-'),
            count('+')
        ));
    }
    run.print(
        "This compares the derived reading view; read both compilations on the Register \
         before relying on a change.",
    );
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
