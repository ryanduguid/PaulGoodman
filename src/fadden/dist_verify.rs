// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden/dist_verify.py`: verify the distribution before it goes anywhere.
//!
//! Checks the claims the distribution makes about itself rather than trusting
//! the build that made it: no personal names or unapproved contact details,
//! no image bytes, every row parses, every title listed in sources.json is
//! present, and nothing links to a title that was removed. Each earlier
//! compilation under `compilations/` must match its listing, digests and
//! window, without overlapping another compilation of its title.
//!
//! The exit status is a three-state contract: 0 every check passed, 1 a check
//! failed and the distribution is not fit to publish, 2 the verifier could not
//! run, so nothing was checked. Anything unexpected lands in the 2 band and
//! says so; only the checks themselves produce a 1.
use super::rates::thousands;
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet, hash_map::Entry};

thread_local! {
    static REQUIRE_JUNE_30: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

struct June30Guard(Option<(i32, i32)>);

impl Drop for June30Guard {
    fn drop(&mut self) {
        REQUIRE_JUNE_30.set(self.0);
    }
}

fn report_coverage(
    dist_root: &str,
    src: &Json,
    june_30_range: Option<(i32, i32)>,
    run: &mut Run,
    check: &mut impl FnMut(&mut Run, &str, bool, &str),
) -> Result<(), Exc> {
    let coverage = super::compilations::title_coverage(dist_root, src)?;
    if !coverage.is_empty() {
        run.print("");
        for line in super::compilations::format_coverage(&coverage) {
            run.print(&line);
        }
    }
    if let Some((start_year, end_year)) = june_30_range {
        let (missing, excused) =
            super::compilations::june_30_report(src, &coverage, start_year, end_year)?;
        let detail = if missing.is_empty() {
            if excused > 0 {
                format!("{start_year}..={end_year} ({excused} declared unavailable)")
            } else {
                format!("{start_year}..={end_year}")
            }
        } else {
            missing
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        check(
            run,
            "every 30 June in range is covered or declared unavailable",
            missing.is_empty(),
            &detail,
        );
    }
    Ok(())
}

use super::corpus_paths::{
    child, corpus_root, module_dir, register_id, register_id_str, reject_symlinks, relative,
    require_builder_layout, script_dir_in,
};
use super::pii::{self, Approved};
use super::{Exc, Run, get, getitem, head_str as head_chars, iterate, json_error, pts};
use crate::argparse::Exit;
use crate::py;
use crate::pyio::Lines;
use crate::pyjson::{self, Json};
use crate::pyos;
use crate::pypath;
use crate::pyvalue::{self, py_eq, repr, str_points};

/// Accounting standards made as legislative instruments carry their own
/// copyright notices, which the Register's CC BY 4.0 grant does not cover
/// (each read at source on 27 September 2026).
pub const LICENCE_EXCLUDED: [&str; 5] = [
    "F2015L01601", // AASB 112 Income Taxes
    "F2021L00963", // AASB 2021-5
    "F2023L00949", // AASB 2023-2
    "F2023L01301", // AASB 2023-4
    "F2024L00075", // AASB 1056 Superannuation Entities
];

type P = Vec<u32>;

type PrivacyHook = Box<dyn FnMut(&str) -> Option<(bool, Vec<pii::Unapproved>)>>;

thread_local! {
    static PRIVACY_HOOK: std::cell::RefCell<Option<PrivacyHook>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `hook(title_file)` before each title file's privacy scan on this
/// thread; findings it returns replace the scan. For tests.
#[doc(hidden)]
pub fn set_privacy_hook(hook: impl FnMut(&str) -> Option<(bool, Vec<pii::Unapproved>)> + 'static) {
    PRIVACY_HOOK.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

/// `_entry_kind(entry, is_junction)`: what a top-level entry is, links not followed.
pub fn entry_kind(path: &str) -> &'static str {
    if pyos::islink(path) {
        return "symlink";
    }
    #[cfg(windows)]
    if pyos::isjunction(path) {
        return "junction";
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return "unreadable";
    };
    #[cfg(windows)]
    if pyos::is_reparse_point(&meta) {
        return "reparse point";
    }
    if meta.is_dir() {
        "directory"
    } else if meta.is_file() {
        "file"
    } else {
        "other"
    }
}

/// `_title_tree(directory)`: the contained regular files (as resolved paths)
/// and nested directories of a link-free title tree.
pub fn title_tree(directory: &str) -> Result<(Vec<String>, Vec<String>), Exc> {
    reject_symlinks(directory)?;
    let mut files = Vec::new();
    let mut nested = Vec::new();
    for step in pyos::walk(directory, |s| s.dirs.sort()) {
        let step = step?;
        for name in &step.dirs {
            nested.push(relative(&pypath::join(&step.top, name), directory));
        }
        let mut names = step.files.clone();
        names.sort();
        for name in names {
            let rel = relative(&pypath::join(&step.top, &name), directory);
            let contained = child(directory, &[&rel])?;
            if !std::fs::metadata(&contained).is_ok_and(|m| m.is_file()) {
                return Err(Exc::value("title tree contains a non-regular file"));
            }
            files.push(contained);
        }
    }
    Ok((files, nested))
}

/// `_expected_title_files(rid, title)`: the declared outputs, and whether the
/// manifest's paths name exactly those.
pub fn expected_title_files(rid: &str, title: &Json) -> Result<(BTreeSet<String>, bool), Exc> {
    let field = |name: &str| title.get(name).unwrap_or(&Json::Null);
    let mut expected: BTreeSet<String> =
        [String::from("sections.jsonl"), format!("{rid}.md")].into();
    let mut ok = py_eq(
        field("markdown"),
        &Json::str(&format!("markdown/{rid}/{rid}.md")),
    ) && py_eq(
        field("sections_jsonl"),
        &Json::str(&format!("markdown/{rid}/sections.jsonl")),
    );
    let endnotes = field("endnotes");
    if endnotes.truthy() {
        expected.insert("endnotes.md".into());
        ok = ok && py_eq(endnotes, &Json::str(&format!("markdown/{rid}/endnotes.md")));
    } else if ok {
        // `endnotes in {None, False}`: membership hashes the value first.
        if matches!(endnotes, Json::Array(_) | Json::Object(_)) {
            return Err(Exc::Type(format!(
                "cannot use '{0}' as a set element (unhashable type: '{0}')",
                pyvalue::type_name(endnotes)
            )));
        }
        ok = py_eq(endnotes, &Json::Null) || py_eq(endnotes, &Json::Bool(false));
    }
    Ok((expected, ok))
}

/// `collections.Counter` over string keys, in first-insertion order.
#[derive(Default)]
struct Tally {
    entries: Vec<(P, usize)>,
    index: HashMap<P, usize>,
}

impl Tally {
    fn add(&mut self, key: P, n: usize) {
        match self.index.entry(key) {
            Entry::Occupied(entry) => self.entries[*entry.get()].1 += n,
            Entry::Vacant(entry) => {
                let key = entry.key().clone();
                entry.insert(self.entries.len());
                self.entries.push((key, n));
            }
        }
    }

    fn get(&self, key: &[u32]) -> usize {
        self.index.get(key).map_or(0, |&slot| self.entries[slot].1)
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn total(&self) -> usize {
        self.entries.iter().map(|(_, n)| n).sum()
    }

    /// `str(dict(counter))`.
    fn repr(&self) -> String {
        let body: Vec<String> = self
            .entries
            .iter()
            .map(|(k, n)| format!("{}: {n}", pyvalue::repr_points(k)))
            .collect();
        format!("{{{}}}", body.join(", "))
    }
}

/// `os.path.splitext(name)[1].lower()`.
fn extension(name: &str) -> String {
    let Some(dot) = name.rfind('.') else {
        return String::new();
    };
    if name[..dot].chars().all(|c| c == '.') {
        return String::new();
    }
    name[dot..].to_lowercase()
}

fn read_text(path: &str) -> Result<String, Exc> {
    Ok(crate::pyio::read_text(path)?)
}

/// `t.split()` word count over the text's code points.
pub(super) fn words(points: &[u32]) -> usize {
    points
        .split(|&cp| char::from_u32(cp).is_some_and(py::is_space))
        .filter(|w| !w.is_empty())
        .count()
}

/// `str` or None: the value when it is a `str`.
fn as_points(value: &Json) -> Option<P> {
    match value {
        Json::Str(s) => Some(s.code_points()),
        _ => None,
    }
}

/// `a or b`.
fn or<'a>(a: &'a Json, b: &'a Json) -> &'a Json {
    if a.truthy() { a } else { b }
}

type ContactKey = (String, &'static str, String);
/// A contact `(register id, kind, digest prefix)` and the files holding it.
type ContactCount = (ContactKey, usize);

fn count_contact(
    counts: &mut Vec<ContactCount>,
    index: &mut HashMap<ContactKey, usize>,
    key: ContactKey,
) {
    match index.entry(key) {
        Entry::Occupied(entry) => counts[*entry.get()].1 += 1,
        Entry::Vacant(entry) => {
            let key = entry.key().clone();
            entry.insert(counts.len());
            counts.push((key, 1));
        }
    }
}

/// `verify_distribution`, optionally failing when any 30 June in
/// `june_30_range` (inclusive years) is neither covered by a compilation window
/// nor declared in `sources.json`'s `unavailable_dates`.
pub fn verify_distribution_with(
    dist_root: &str,
    policy: &str,
    june_30_range: Option<(i32, i32)>,
    run: &mut Run,
) -> Result<Vec<String>, Exc> {
    let _guard = June30Guard(REQUIRE_JUNE_30.replace(june_30_range));
    verify_distribution(dist_root, policy, run)
}

/// `verify_distribution(distribution, contact_allowlist)`: run every check on
/// one tree, printing each, and return the labels that failed.
pub fn verify_distribution(
    dist_root: &str,
    policy: &str,
    run: &mut Run,
) -> Result<Vec<String>, Exc> {
    let mut fails: Vec<String> = Vec::new();
    let mut check = |run: &mut Run, label: &str, ok: bool, detail: &str| {
        let mut line = format!("  {label:<52} {}", if ok { "PASS" } else { "FAIL" });
        if !detail.is_empty() {
            line.push_str("  ");
            line.push_str(detail);
        }
        run.print(&line);
        if !ok {
            fails.push(label.to_string());
        }
    };

    let approved: Vec<Approved> = pii::load_contact_allowlist(policy)?;
    let src = pyjson::loads_standard(&read_text(&child(dist_root, &["sources.json"])?)?)
        .map_err(json_error)?;
    let titles = iterate(getitem(&src, "titles")?)?;
    let mut by_id: HashMap<String, Json> = HashMap::with_capacity(titles.len());
    for t in &titles {
        let rid = register_id(getitem(t, "register_id")?)?;
        by_id.insert(rid, t.clone());
    }
    let empty = Json::Object(Vec::new());
    let title_of = |rid: &str| by_id.get(rid).unwrap_or(&empty);
    let listed: BTreeSet<String> = by_id.keys().cloned().collect();
    let markdown_root = child(dist_root, &["markdown"])?;
    // An error part-way through the listing stops the verifier, as Python's
    // scandir iteration raises; the entries already seen are not a complete tree.
    let names = super::compilations::names(&markdown_root)?;
    let (mut present, mut stray) = (BTreeSet::new(), Vec::new());
    for name in names {
        let kind = entry_kind(&pypath::join(&markdown_root, &name));
        match register_id_str(&name) {
            Ok(rid) if kind == "directory" => {
                present.insert(rid);
            }
            _ => stray.push(format!("{name} [{kind}]")),
        }
    }
    let excluded = match get(&src, "excluded_titles")? {
        Some(value) => iterate(value)?,
        None => Vec::new(),
    };
    let mut removed = BTreeSet::new();
    for e in &excluded {
        removed.insert(register_id(getitem(e, "register_id")?)?);
    }

    check(
        run,
        "every listed title has a directory",
        listed.is_subset(&present),
        &format!("missing {}", listed.difference(&present).count()),
    );
    let mut unexpected: Vec<String> = present
        .difference(&listed)
        .map(|r| format!("{r} [directory]"))
        .collect();
    unexpected.extend(stray);
    let shown = if unexpected.is_empty() {
        String::new()
    } else {
        format!(
            ": {}",
            unexpected
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    check(
        run,
        "no directory beyond what is listed",
        unexpected.is_empty(),
        &format!("unexpected {}{shown}", unexpected.len()),
    );
    check(
        run,
        "no removed title present",
        removed.is_disjoint(&present),
        "",
    );
    let licensed: Vec<&str> = LICENCE_EXCLUDED
        .iter()
        .copied()
        .filter(|r| present.contains(*r))
        .collect();
    let mut licensed_sorted = licensed.clone();
    licensed_sorted.sort_unstable();
    check(
        run,
        "no title under a restrictive copyright notice",
        licensed.is_empty(),
        &licensed_sorted.join(", "),
    );

    let (mut rows, mut bad, mut section_rows, mut rid_mismatch) = (0usize, 0usize, 0usize, 0usize);
    let mut hot = Tally::default();
    let mut contact_hot: Vec<ContactCount> = Vec::new();
    let mut contact_hot_index: HashMap<ContactKey, usize> = HashMap::new();
    let mut private_file_hot = Tally::default();
    let mut kind_counts = Tally::default();
    let (mut rows_by_coll, mut words_by_coll) = (Tally::default(), Tally::default());
    let mut unsafe_row_paths = BTreeSet::new();
    let mut unreadable_title_files = BTreeSet::new();
    let mut invalid_inventories = BTreeSet::new();
    let unknown = Json::str("unknown");
    for rid in &present {
        let title_directory = pypath::join(&markdown_root, rid);
        let tree = title_tree(&title_directory)
            .and_then(|tree| child(&markdown_root, &[rid, "sections.jsonl"]).map(|p| (tree, p)));
        let ((title_files, nested), p) = match tree {
            Ok(found) => found,
            // title_tree and child only fail with Exc::Os or Exc::Value.
            Err(_) => {
                unsafe_row_paths.insert(rid.clone());
                continue;
            }
        };
        let relative_files: BTreeSet<String> = title_files
            .iter()
            .map(|f| relative(f, &title_directory))
            .collect();
        let (expected_files, metadata_ok) = expected_title_files(rid, title_of(rid))?;
        if !nested.is_empty() || relative_files != expected_files || !metadata_ok {
            invalid_inventories.insert(rid.clone());
        }
        let mut unreadable_paths = BTreeSet::new();
        // The contacts the file scan found in the rows file, and those its
        // decoded rows hold: each counts once for the file.
        let (rows_file, mut in_file, mut in_rows) =
            (pypath::normcase(&p), BTreeSet::new(), BTreeSet::new());
        for title_file in &title_files {
            let injected =
                PRIVACY_HOOK.with(|h| h.borrow_mut().as_mut().and_then(|hook| hook(title_file)));
            let scanned = match injected {
                Some(found) => Ok(found),
                None => pii::privacy_findings_in_file(title_file, rid, &approved),
            };
            match scanned {
                // privacy_findings_in_file only fails with unreadable Os/Unicode errors.
                Err(_) => {
                    unreadable_title_files.insert(rid.clone());
                    unreadable_paths.insert(pypath::normcase(title_file));
                }
                Ok((pair, contacts)) => {
                    if pair {
                        private_file_hot.add(pts(rid), 1);
                    }
                    for (kind, digest, _) in contacts {
                        let key = (rid.clone(), kind, digest[..16].to_string());
                        if pypath::normcase(title_file) == rows_file {
                            in_file.insert(key.clone());
                        }
                        count_contact(&mut contact_hot, &mut contact_hot_index, key);
                    }
                }
            }
        }
        if !std::fs::metadata(&p).is_ok_and(|m| m.is_file())
            || unreadable_paths.contains(&pypath::normcase(&p))
        {
            continue;
        }
        let read = (|| -> Result<(), Exc> {
            let mut lines = Lines::open(&p)?;
            while let Some(line) = lines.next_line() {
                let line = line?;
                if py::strip(&line).is_empty() {
                    continue;
                }
                rows += 1;
                // Only TypeError and ValueError count as a malformed row.
                let loaded = pyjson::loads_standard(&line);
                if let Err(error @ pyjson::DecodeError::Recursion(_)) = loaded {
                    return Err(json_error(error));
                }
                let parsed = (|| -> Option<(Json, P, P, P)> {
                    let r = loaded.ok()?;
                    if !matches!(r, Json::Object(_)) {
                        return None;
                    }
                    let field = |name: &str| r.get(name).unwrap_or(&Json::Null);
                    let text = if field("text").truthy() {
                        as_points(field("text"))?
                    } else {
                        Vec::new()
                    };
                    let title_collection = title_of(rid).get("collection").unwrap_or(&Json::Null);
                    let coll = as_points(or(or(field("collection"), title_collection), &unknown))?;
                    let kind = if field("kind").truthy() {
                        as_points(field("kind"))?
                    } else if field("section").truthy() {
                        pts("section")
                    } else {
                        pts("unnumbered")
                    };
                    Some((r.clone(), text, coll, kind))
                })();
                let Some((r, text, coll, kind)) = parsed else {
                    bad += 1;
                    continue;
                };
                if !py_eq(r.get("register_id").unwrap_or(&Json::Null), &Json::str(rid)) {
                    rid_mismatch += 1;
                }
                rows_by_coll.add(coll.clone(), 1);
                words_by_coll.add(coll, words(&text));
                kind_counts.add(kind, 1);
                if r.get("section").is_some_and(Json::truthy) {
                    section_rows += 1;
                }
                let (pair, contacts) = pii::privacy_findings_in_row(&r, rid, &approved);
                if pair {
                    hot.add(pts(rid), 1);
                }
                for (kind, digest, _) in contacts {
                    in_rows.insert((rid.clone(), kind, digest[..16].to_string()));
                }
            }
            Ok(())
        })();
        for key in in_rows.difference(&in_file) {
            count_contact(&mut contact_hot, &mut contact_hot_index, key.clone());
        }
        match read {
            Ok(()) => {}
            Err(error) if pii::unreadable(&error) => {
                unreadable_title_files.insert(rid.clone());
            }
            Err(error) => return Err(error),
        }
    }
    let first_five =
        |set: &BTreeSet<String>| set.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
    check(
        run,
        "every JSONL row parses",
        bad == 0,
        &format!("{} rows, {bad} malformed", thousands(rows)),
    );
    check(
        run,
        "each JSONL row matches its title directory",
        rid_mismatch == 0,
        &format!("{rid_mismatch} mismatched register ids"),
    );
    check(
        run,
        "title files stay inside real link-free directories",
        unsafe_row_paths.is_empty(),
        &first_five(&unsafe_row_paths),
    );
    check(
        run,
        "title file inventory matches declared outputs",
        invalid_inventories.is_empty(),
        &first_five(&invalid_inventories),
    );
    check(
        run,
        "all distributed title files are validated UTF-8 text",
        unreadable_title_files.is_empty(),
        &first_five(&unreadable_title_files),
    );
    check(
        run,
        "no title file names private individuals",
        private_file_hot.is_empty(),
        &head_chars(&private_file_hot.repr(), 60),
    );
    check(
        run,
        "no row names private individuals",
        hot.is_empty(),
        &head_chars(&hot.repr(), 60),
    );
    // The order of these findings is the binary's (sorted per title); CPython
    // iterated a set, whose order follows its string hashes.
    let contacts_shown: Vec<String> = contact_hot
        .iter()
        .map(|((rid, kind, digest), n)| {
            format!(
                "({}, {}, {}): {n}",
                py::repr_str(rid),
                py::repr_str(kind),
                py::repr_str(digest)
            )
        })
        .collect();
    check(
        run,
        "no unapproved contact identifiers",
        contact_hot.is_empty(),
        &head_chars(&format!("{{{}}}", contacts_shown.join(", ")), 120),
    );

    let counts_value = get(&src, "counts")?.cloned().unwrap_or(Json::Null);
    let counts = if counts_value.truthy() {
        counts_value
    } else {
        Json::Object(Vec::new())
    };
    let count = |name: &str| -> Result<Json, Exc> {
        Ok(get(&counts, name)?.cloned().unwrap_or(Json::Null))
    };
    let expected_collections = group_collections(&titles, &unknown)?;
    let mut expected_by_coll: Vec<(Json, Json)> = Vec::with_capacity(expected_collections.len());
    for (coll, n_titles) in expected_collections {
        let key = as_points(&coll);
        let (n_rows, n_words) = key
            .as_ref()
            .map_or((0, 0), |k| (rows_by_coll.get(k), words_by_coll.get(k)));
        expected_by_coll.push((
            coll,
            Json::obj([
                ("titles", Json::Int(n_titles.into())),
                ("rows", Json::Int(n_rows.into())),
                ("words", Json::Int(n_words.into())),
            ]),
        ));
    }
    let int = |n: usize| Json::Int(n.into());
    let titles_count = titles.len();
    check(
        run,
        "sources count: titles",
        py_eq(&count("titles")?, &int(titles_count)),
        &format!("{} vs {titles_count}", repr(&count("titles")?)),
    );
    let act = Json::str("Act");
    let acts = titles
        .iter()
        .filter(|t| py_eq(t.get("collection").unwrap_or(&Json::Null), &act))
        .count();
    let instruments = titles_count - acts;
    check(
        run,
        "sources count: acts and instruments",
        py_eq(&count("acts")?, &int(acts)) && py_eq(&count("instruments")?, &int(instruments)),
        &format!(
            "{}/{} vs {acts}/{instruments}",
            repr(&count("acts")?),
            repr(&count("instruments")?)
        ),
    );
    check(
        run,
        "sources count: rows",
        py_eq(&count("jsonl_rows")?, &int(rows)),
        &format!("{} vs {rows}", repr(&count("jsonl_rows")?)),
    );
    let total_words = words_by_coll.total();
    check(
        run,
        "sources count: words",
        py_eq(&count("words_body_only")?, &int(total_words)),
        &format!("{} vs {total_words}", repr(&count("words_body_only")?)),
    );
    check(
        run,
        "sources count: section rows",
        py_eq(&count("rows_with_section_id")?, &int(section_rows)),
        &format!(
            "{} vs {section_rows}",
            repr(&count("rows_with_section_id")?)
        ),
    );
    check(
        run,
        "sources count: tracked row kinds",
        py_eq(
            &count("rows_container")?,
            &int(kind_counts.get(&pts("container"))),
        ) && py_eq(
            &count("rows_unnumbered")?,
            &int(kind_counts.get(&pts("unnumbered"))),
        ) && py_eq(
            &count("rows_introductory")?,
            &int(kind_counts.get(&pts("introductory"))),
        ),
        &kind_counts.repr(),
    );
    let by_collection = count("by_collection")?;
    check(
        run,
        "sources collection counts",
        same_dict(&by_collection, &expected_by_coll),
        &pyvalue::points_lossy(
            &str_points(&by_collection)
                .into_iter()
                .take(80)
                .collect::<Vec<_>>(),
        ),
    );
    let epub_bytes = count("epub_bytes")?;
    check(
        run,
        "sources declares no distributed EPUB bytes",
        py_eq(&epub_bytes, &int(0)),
        &pyvalue::points_lossy(&str_points(&epub_bytes)),
    );
    check(
        run,
        "title metadata does not point to excluded EPUBs",
        titles.iter().all(|t| {
            t.get("epub").is_none_or(|v| matches!(v, Json::Null))
                && matches!(t.get("epub_included"), Some(Json::Bool(false)))
        }),
        "",
    );

    let walked = pyos::walk(dist_root, |_| {}).collect::<Result<Vec<_>, _>>()?;
    let mut exts = Tally::default();
    let mut size: u64 = 0;
    for step in &walked {
        for name in &step.files {
            exts.add(pts(&extension(name)), 1);
        }
    }
    let images = [".png", ".jpg", ".jpeg", ".gif", ".svg", ".epub"];
    check(
        run,
        "no image files",
        !images.iter().any(|e| exts.get(&pts(e)) > 0),
        &exts.repr(),
    );

    let idx = read_text(&child(dist_root, &["INDEX.md"])?)?;
    check(
        run,
        "INDEX links no removed title",
        !removed.iter().any(|r| idx.contains(r.as_str())),
        "",
    );
    let headline = format!(
        "{} titles ({acts} Acts, {instruments} instruments), {} retrieval rows, {} words.",
        thousands(titles_count),
        thousands(rows),
        thousands(total_words)
    );
    check(
        run,
        "INDEX headline matches generated counts",
        idx.contains(&headline),
        "",
    );
    let rd = read_text(&child(dist_root, &["README.md"])?)?;
    // finalize wraps its licence paragraph, so match its EPUB sentences on
    // collapsed whitespace.
    let flat = rd.split_whitespace().collect::<Vec<_>>().join(" ");
    check(
        run,
        "README states the real title count",
        rd.contains(&format!("{titles_count} in-force principal")),
        "",
    );
    check(
        run,
        "README headline matches generated counts",
        rd.contains(&format!(
            "{acts} Acts and {instruments} legislative and notifiable"
        )) && rd.contains(&format!(
            "{} retrieval rows, {} words.",
            thousands(rows),
            thousands(total_words)
        )),
        "",
    );
    check(
        run,
        "README does not promise EPUB files",
        !rd.contains("epub/<register_id>.epub")
            && !flat.contains("The EPUBs are unchanged")
            && !flat.contains("It is embedded in the EPUBs"),
        "",
    );
    check(
        run,
        "README does not claim rows naming people",
        !rd.contains("titles name people") && !rd.contains("disciplined agents"),
        "",
    );
    let removed_md = read_text(&child(dist_root, &["REMOVED.md"])?)?;
    check(
        run,
        "REMOVED.md lists every exclusion",
        removed.iter().all(|r| removed_md.contains(r.as_str())),
        "",
    );

    let mut rate_ids: Vec<pyjson::PyStr> = Vec::new();
    let mut rates_bad = 0usize;
    let mut lines = Lines::open(&child(dist_root, &["rates", "rates.jsonl"])?)?;
    while let Some(line) = lines.next_line() {
        let line = line?;
        if py::strip(&line).is_empty() {
            continue;
        }
        match pyjson::loads_standard(&line) {
            Err(error @ pyjson::DecodeError::Recursion(_)) => return Err(json_error(error)),
            parsed => match parsed.ok().as_ref().and_then(rate_register_id) {
                Some(id) => rate_ids.push(id),
                None => rates_bad += 1,
            },
        }
    }
    check(
        run,
        "every rates JSONL row parses",
        rates_bad == 0,
        &format!("{rates_bad} malformed"),
    );
    check(
        run,
        "no rates entry cites a removed title",
        !rate_ids.iter().any(|id| in_register_set(&removed, id)),
        "",
    );
    check(
        run,
        "every rates entry cites a present title",
        rate_ids.iter().all(|id| in_register_set(&present, id)),
        "",
    );
    let rates_md = read_text(&child(dist_root, &["rates", "RATES.md"])?)?;
    let distinct: HashSet<&pyjson::PyStr> = rate_ids
        .iter()
        .filter(|id| id.points().next().is_some())
        .collect();
    let rate_headline = format!(
        "{} entries across {} titles.",
        thousands(rate_ids.len()),
        thousands(distinct.len())
    );
    check(
        run,
        "RATES headline matches filtered JSONL",
        rates_md.contains(&rate_headline),
        "",
    );
    let mut named = false;
    for e in &excluded {
        let name = e.get("name").unwrap_or(&Json::Null);
        if !name.truthy() {
            continue;
        }
        let Json::Str(text) = name else {
            return Err(Exc::Type(format!(
                "'in <string>' requires string as left operand, not {}",
                pyvalue::type_name(name)
            )));
        };
        if text.as_str().is_some_and(|t| rates_md.contains(t)) {
            named = true;
            break;
        }
    }
    check(run, "RATES contains no removed-title name", !named, "");
    for (label, ok, detail) in super::compilations::verify(dist_root, &src, &removed, &approved)? {
        check(run, label, ok, &detail);
    }
    for (label, ok, detail) in super::rulings_dist::verify(dist_root)? {
        check(run, label, ok, &detail);
    }
    report_coverage(dist_root, &src, REQUIRE_JUNE_30.get(), run, &mut check)?;

    for step in &walked {
        for name in &step.files {
            let path = pypath::join(&step.top, name);
            let meta = std::fs::metadata(&path)
                .map_err(pyos::OsError::with(Some(&path), pyos::Style::Native))?;
            size += meta.len();
        }
    }
    run.print(&format!(
        "\n{} titles | {} rows | {:.1} MB | {} removed",
        thousands(titles_count),
        thousands(rows),
        size as f64 / 1e6,
        removed.len()
    ));
    if fails.is_empty() {
        run.print("RESULT: all checks passed");
    } else {
        let shown: Vec<String> = fails.iter().map(|f| py::repr_str(f)).collect();
        run.print(&format!("RESULT: FAILED: [{}]", shown.join(", ")));
    }
    Ok(fails)
}

/// Deduplicate, sort and count title collections with Python dict/equality rules.
fn group_collections(titles: &[Json], unknown: &Json) -> Result<Vec<(Json, usize)>, Exc> {
    let mut collections: Vec<Json> = Vec::new();
    let mut counts: HashMap<pyvalue::Key, usize> = HashMap::new();
    for t in titles {
        let c = or(t.get("collection").unwrap_or(&Json::Null), unknown).clone();
        let key = pyvalue::key(&c).map_err(|m| {
            Exc::Type(format!(
                "cannot use '{}' as a set element ({m})",
                pyvalue::type_name(&c)
            ))
        })?;
        match counts.entry(key) {
            Entry::Occupied(mut entry) => *entry.get_mut() += 1,
            Entry::Vacant(entry) => {
                entry.insert(1);
                collections.push(c);
            }
        }
    }
    sort_values(&mut collections)?;
    Ok(collections
        .into_iter()
        .map(|coll| {
            let n = if matches!(coll, Json::Float(f) if f.is_nan()) {
                0
            } else {
                let key = pyvalue::key(&coll).expect("validated hashable collection");
                counts.get(&key).copied().unwrap_or(0)
            };
            (coll, n)
        })
        .collect())
}

/// Extract the string `register_id` from a parsed `rates.jsonl` object row.
fn rate_register_id(record: &Json) -> Option<pyjson::PyStr> {
    match record {
        Json::Object(_) => match record.get("register_id") {
            Some(Json::Str(id)) => Some(id.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `id` matches a validated register id string in `set`.
fn in_register_set(set: &BTreeSet<String>, id: &pyjson::PyStr) -> bool {
    id.as_str().is_some_and(|s| set.contains(s))
}

/// `sorted(values)` for hashable JSON scalars, or the TypeError Python raises
/// for values that do not order.
fn sort_values(values: &mut [Json]) -> Result<(), Exc> {
    let all_str = values.iter().all(|v| matches!(v, Json::Str(_)));
    if all_str {
        values.sort_by_key(|v| as_points(v).unwrap_or_default());
        return Ok(());
    }
    let as_float = |v: &Json| match v {
        Json::Bool(b) => Some(f64::from(u8::from(*b))),
        Json::Int(i) => Some(i.to_string().parse().unwrap_or(f64::NAN)),
        Json::Float(f) => Some(*f),
        _ => None,
    };
    if values.iter().all(|v| as_float(v).is_some()) {
        values.sort_by(|a, b| {
            as_float(a)
                .partial_cmp(&as_float(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        return Ok(());
    }
    if values.len() < 2 {
        return Ok(());
    }
    // Mixed types: which pair Python's sort meets first follows the set's
    // hash order, so the names in this message can come in the other order.
    let a = values
        .iter()
        .find(|v| !matches!(v, Json::Str(_)))
        .unwrap_or(&values[0]);
    Err(Exc::Type(format!(
        "'<' not supported between instances of 'str' and '{}'",
        pyvalue::type_name(a)
    )))
}

/// `value == expected` for a dict built with JSON-value keys.
fn same_dict(value: &Json, expected: &[(Json, Json)]) -> bool {
    let Json::Object(pairs) = value else {
        return false;
    };
    pairs.len() == expected.len()
        && expected.iter().all(|(k, v)| {
            let Json::Str(key) = k else {
                return false;
            };
            pairs
                .iter()
                .any(|(pk, pv)| pk.code_points() == key.code_points() && pyvalue::item_eq(pv, v))
        })
}

fn parse_args(argv: &[String]) -> Result<Option<(i32, i32)>, &'static str> {
    let usage = "usage: fadden dist_verify [--require-june-30 START..END]";
    let mut range = None;
    let mut iter = argv.iter();
    while let Some(arg) = iter.next() {
        let spec = if arg == "--require-june-30" {
            iter.next().map(String::as_str).ok_or(usage)?
        } else if let Some(value) = arg.strip_prefix("--require-june-30=") {
            value
        } else {
            return Err(usage);
        };
        if range.is_some() {
            return Err(usage);
        }
        range = Some(super::compilations::parse_year_range(spec).map_err(|_| usage)?);
    }
    Ok(range)
}

/// `python -m fadden dist_verify [--require-june-30 START..END]`:
/// 0 clean, 1 a check failed, 2 usage or verifier error.
pub fn main(argv: &[String], run: &mut Run) -> Result<i32, Exit> {
    let range = parse_args(argv).map_err(|usage| Exit::Error(format!("{usage}\n")))?;
    main_in(&module_dir(), range, run)
}

fn main_in(module: &str, june_30_range: Option<(i32, i32)>, run: &mut Run) -> Result<i32, Exit> {
    let setup = (|| -> Result<(String, String), Exc> {
        let directory = script_dir_in(module, "dist_verify.py")?;
        let dist = child(&corpus_root(&directory), &["dist"])?;
        require_builder_layout(&directory)?;
        Ok((dist, pypath::join(module, "pii_contact_allowlist.json")))
    })();
    let (dist, policy) = match setup {
        Ok(found) => found,
        Err(error) => return Ok(run.uncaught(&error)),
    };
    Ok(
        match verify_distribution_with(&dist, &policy, june_30_range, run) {
            Ok(fails) => i32::from(!fails.is_empty()),
            Err(error) => {
                // CPython printed the whole traceback here; the binary prints its last line.
                run.eprint(&format!("{}: {error}", error.class()));
                run.print("RESULT: VERIFIER ERROR: the checks did not run, so this distribution is unverified, not clean");
                2
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_values_same_dict_and_expected_files_cover_edge_types() {
        let mut nums = vec![Json::Float(1.5), Json::Bool(true), Json::Int(2.into())];
        sort_values(&mut nums).unwrap();
        assert_eq!(
            nums,
            vec![Json::Bool(true), Json::Float(1.5), Json::Int(2.into())]
        );
        let mut one = vec![Json::Null];
        sort_values(&mut one).unwrap();
        let mut mixed = vec![Json::str("a"), Json::Null];
        assert!(matches!(sort_values(&mut mixed), Err(Exc::Type(m)) if m.contains("NoneType")));
        let obj = Json::obj([("a", Json::Int(1.into()))]);
        assert!(!same_dict(
            &obj,
            &[(Json::Int(1.into()), Json::Int(1.into()))]
        ));
        let mut counts = Vec::new();
        let mut index = HashMap::new();
        let key = (
            "C2099A00001".to_string(),
            "email",
            "0123456789abcdef".to_string(),
        );
        count_contact(&mut counts, &mut index, key.clone());
        count_contact(&mut counts, &mut index, key);
        assert_eq!(counts[0].1, 2);
        let bad_endnotes = Json::obj([
            ("markdown", Json::str("markdown/C2099A00001/C2099A00001.md")),
            (
                "sections_jsonl",
                Json::str("markdown/C2099A00001/sections.jsonl"),
            ),
            ("endnotes", Json::Array(vec![])),
        ]);
        assert!(matches!(
            expected_title_files("C2099A00001", &bad_endnotes),
            Err(Exc::Type(m)) if m.contains("unhashable")
        ));
    }

    #[test]
    fn verify_distribution_and_main_cover_manifest_and_setup_edges() {
        let dir = tempfile::tempdir().unwrap();
        let dist = dir.path().join("dist");
        let md = dist.join("markdown").join("C2099A00001");
        std::fs::create_dir_all(&md).unwrap();
        std::fs::write(md.join("C2099A00001.md"), "ok\n").unwrap();
        std::fs::write(md.join("sections.jsonl"), "{}\n").unwrap();
        std::fs::write(dist.join("LICENCE-NOTICE.md"), "ok\n").unwrap();
        std::fs::write(dist.join("INDEX.md"), "ok\n").unwrap();
        std::fs::write(dist.join("README.md"), "ok\n").unwrap();
        std::fs::write(dist.join("REMOVED.md"), "ok\n").unwrap();
        std::fs::create_dir_all(dist.join("rates")).unwrap();
        std::fs::write(dist.join("rates/rates.jsonl"), "").unwrap();
        std::fs::write(dist.join("rates/RATES.md"), "ok\n").unwrap();
        std::fs::write(dist.join("MANIFEST.sha256"), "").unwrap();
        let policy = dir.path().join("policy.json");
        std::fs::write(&policy, r#"{"schema_version":1,"entries":[]}"#).unwrap();
        let title = |coll: &str| {
            format!(
                r#"{{"register_id":"C2099A00001","collection":{coll},"markdown":"markdown/C2099A00001/C2099A00001.md","sections_jsonl":"markdown/C2099A00001/sections.jsonl","endnotes":null}}"#
            )
        };
        let src = format!(
            r#"{{"titles":[{first},{second}],"counts":{{"by_collection":{{"First":{{"titles":1,"rows":0,"words":0}},"Second":{{"titles":1,"rows":1,"words":0}}}}}},"excluded_titles":[{{"register_id":"C2099A00002","name":""}}]}}"#,
            first = title(r#""First""#),
            second = title(r#""Second""#)
        );
        std::fs::write(dist.join("sources.json"), &src).unwrap();
        let mut run = Run::default();
        let fails = verify_distribution(dist.to_str().unwrap(), policy.to_str().unwrap(), &mut run)
            .unwrap();
        assert!(!fails.is_empty());
        assert!(!fails.iter().any(|f| f == "sources collection counts"));
        let src_unhash = format!(
            r#"{{"titles":[{}],"excluded_titles":[{{"register_id":"C2099A00002","name":""}}]}}"#,
            title("[1]")
        );
        std::fs::write(dist.join("sources.json"), &src_unhash).unwrap();
        assert!(matches!(
            verify_distribution(dist.to_str().unwrap(), policy.to_str().unwrap(), &mut Run::default()),
            Err(Exc::Type(m)) if m.contains("unhashable")
        ));
        let mut main_run = Run::default();
        assert_eq!(main(&[], &mut main_run).unwrap(), 2);
        let mut bad_setup_run = Run::default();
        assert_eq!(
            main_in(dir.path().to_str().unwrap(), None, &mut bad_setup_run).unwrap(),
            1
        );
        assert!(matches!(
            main(&["--require-june-30".into()], &mut Run::default()),
            Err(Exit::Error(_))
        ));
        assert!(matches!(
            main(
                &["--require-june-30=2026..2021".into()],
                &mut Run::default()
            ),
            Err(Exit::Error(_))
        ));
        assert!(matches!(
            main(&["--unknown".into()], &mut Run::default()),
            Err(Exit::Error(_))
        ));
        assert_eq!(
            parse_args(&["--require-june-30".into(), "2021..=2026".into()]).unwrap(),
            Some((2021, 2026))
        );
        assert!(
            parse_args(&[
                "--require-june-30=2021..2022".into(),
                "--require-june-30=2023..2024".into(),
            ])
            .is_err()
        );
    }

    fn write_minimal_dist(root: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let dist = root.join("dist");
        let md = dist.join("markdown").join("C2099A00001");
        std::fs::create_dir_all(&md).unwrap();
        std::fs::write(md.join("C2099A00001.md"), "ok\n").unwrap();
        std::fs::write(
            md.join("sections.jsonl"),
            r#"{"register_id":"C2099A00001","section":"1","text":"Clean text."}"#,
        )
        .unwrap();
        for name in ["LICENCE-NOTICE.md", "INDEX.md", "README.md", "REMOVED.md"] {
            std::fs::write(dist.join(name), "ok\n").unwrap();
        }
        std::fs::create_dir_all(dist.join("rates")).unwrap();
        std::fs::write(dist.join("rates/rates.jsonl"), "").unwrap();
        std::fs::write(dist.join("rates/RATES.md"), "ok\n").unwrap();
        let policy = root.join("policy.json");
        std::fs::write(&policy, r#"{"schema_version":1,"entries":[]}"#).unwrap();
        (dist, policy)
    }

    fn minimal_sources(extra: &str) -> String {
        format!(
            r#"{{"retrieved":"2024-07-01",{extra}"titles":[{{"register_id":"C2099A00001","collection":"Act","compilation_date":"2024-06-01","version_is_current":true,"markdown":"markdown/C2099A00001/C2099A00001.md","sections_jsonl":"markdown/C2099A00001/sections.jsonl","endnotes":null}}]}}"#
        )
    }

    #[test]
    fn verify_distribution_reports_days_covered_and_checks_june_30_range() {
        let dir = tempfile::tempdir().unwrap();
        let (dist, policy) = write_minimal_dist(dir.path());
        std::fs::write(dist.join("sources.json"), minimal_sources("")).unwrap();

        let mut run = Run::default();
        let fails = verify_distribution_with(
            dist.to_str().unwrap(),
            policy.to_str().unwrap(),
            Some((2023, 2024)),
            &mut run,
        )
        .unwrap();
        let out = String::from_utf8(run.stdout).unwrap();
        assert!(out.contains("coverage C2099A00001: 31 days"), "{out}");
        assert!(out.contains("C2099A00001: 2023-06-30"), "{out}");
        assert!(fails.iter().any(|f| f.contains("every 30 June in range")));

        let mut run_covered = Run::default();
        let fails_cov = verify_distribution_with(
            dist.to_str().unwrap(),
            policy.to_str().unwrap(),
            Some((2024, 2024)),
            &mut run_covered,
        )
        .unwrap();
        let out_cov = String::from_utf8(run_covered.stdout).unwrap();
        assert!(out_cov.contains("2024..=2024"), "{out_cov}");
        assert!(!fails_cov.iter().any(|f| f.contains("every 30 June")));
    }

    #[test]
    fn verify_distribution_honours_unavailable_dates_for_june_30_range() {
        let dir = tempfile::tempdir().unwrap();
        let (dist, policy) = write_minimal_dist(dir.path());
        std::fs::write(
            dist.join("sources.json"),
            minimal_sources(r#""unavailable_dates":{"C2099A00001":["2023-06-30"]},"#),
        )
        .unwrap();
        let mut run_ok = Run::default();
        let fails_ok = verify_distribution_with(
            dist.to_str().unwrap(),
            policy.to_str().unwrap(),
            Some((2023, 2024)),
            &mut run_ok,
        )
        .unwrap();
        let out_ok = String::from_utf8(run_ok.stdout).unwrap();
        assert!(
            out_ok.contains("2023..=2024 (1 declared unavailable)"),
            "{out_ok}"
        );
        assert!(!fails_ok.iter().any(|f| f.contains("every 30 June")));
    }

    #[test]
    fn tally_preserves_order_and_matches_linear() {
        let mut tally = Tally::default();
        assert!(tally.is_empty());
        assert_eq!(tally.total(), 0);
        assert_eq!(tally.get(&pts("missing")), 0);
        assert_eq!(tally.repr(), "{}");

        let mut linear_tally: Vec<(P, usize)> = Vec::new();
        let samples = ["zeta", "café", "alpha", "café", "§995", "zeta", "beta"];
        for (i, sample) in samples.iter().enumerate() {
            let key = pts(sample);
            let inc = if i == 6 { 0 } else { i + 1 };
            tally.add(key.clone(), inc);
            match linear_tally.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 += inc,
                None => linear_tally.push((key, inc)),
            }
        }
        assert!(!tally.is_empty());
        assert_eq!(tally.entries, linear_tally);
        assert_eq!(tally.get(&pts("café")), 6);
        assert_eq!(tally.get(&pts("beta")), 0);
        assert_eq!(tally.get(&pts("missing")), 0);
        assert_eq!(tally.total(), 21);
        let expected_repr = format!(
            "{{{}}}",
            linear_tally
                .iter()
                .map(|(k, n)| format!("{}: {n}", pyvalue::repr_points(k)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        assert_eq!(tally.repr(), expected_repr);
    }

    #[test]
    fn count_contact_preserves_order_and_matches_linear() {
        let mut counts = Vec::new();
        let mut index = HashMap::new();
        let mut linear_counts: Vec<ContactCount> = Vec::new();
        let contact_samples = [
            ("C2099A00002", "phone", "bbbbbbbbbbbbbbbb"),
            ("C2099A00001", "email", "aaaaaaaaaaaaaaaa"),
            ("C2099A00002", "phone", "bbbbbbbbbbbbbbbb"),
            ("C2099A00003", "email", "cccccccccccccccc"),
            ("C2099A00001", "email", "aaaaaaaaaaaaaaaa"),
            ("C2099A00002", "phone", "bbbbbbbbbbbbbbbb"),
        ];
        for (rid, kind, digest) in contact_samples {
            let key = (rid.to_string(), kind, digest.to_string());
            count_contact(&mut counts, &mut index, key.clone());
            match linear_counts.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 += 1,
                None => linear_counts.push((key, 1)),
            }
        }
        assert_eq!(counts, linear_counts);
    }

    #[test]
    fn group_collections_preserves_python_semantics() {
        let unknown = Json::str("unknown");
        let titles = vec![
            Json::obj([("collection", Json::str("Zeta"))]),
            Json::obj([]),
            Json::obj([("collection", Json::str("Alpha"))]),
            Json::obj([("collection", Json::str("Zeta"))]),
            Json::obj([("collection", Json::str(""))]),
        ];
        assert_eq!(
            group_collections(&titles, &unknown).unwrap(),
            vec![
                (Json::str("Alpha"), 1),
                (Json::str("Zeta"), 2),
                (Json::str("unknown"), 2),
            ]
        );

        let nan_only = vec![
            Json::obj([("collection", Json::Float(f64::NAN))]),
            Json::obj([("collection", Json::Float(f64::NAN))]),
        ];
        let grouped_nan = group_collections(&nan_only, &unknown).unwrap();
        assert_eq!(grouped_nan.len(), 1);
        assert!(matches!(grouped_nan[0].0, Json::Float(f) if f.is_nan()));
        assert_eq!(grouped_nan[0].1, 0);

        let equiv = vec![
            Json::obj([("collection", Json::Int(2.into()))]),
            Json::obj([("collection", Json::Int(1.into()))]),
            Json::obj([("collection", Json::Bool(true))]),
            Json::obj([("collection", Json::Float(1.0))]),
            Json::obj([("collection", Json::Float(2.5))]),
        ];
        assert_eq!(
            group_collections(&equiv, &unknown).unwrap(),
            vec![
                (Json::Int(1.into()), 3),
                (Json::Int(2.into()), 1),
                (Json::Float(2.5), 1),
            ]
        );
    }

    #[test]
    fn group_collections_rejects_unhashable_and_in_register_set_checks_ids() {
        let bad = vec![Json::obj([(
            "collection",
            Json::obj([("k", Json::Int(1.into()))]),
        )])];
        assert!(matches!(
            group_collections(&bad, &Json::str("unknown")),
            Err(Exc::Type(m)) if m == "cannot use 'dict' as a set element (unhashable type: 'dict')"
        ));

        let present: BTreeSet<String> = ["C2099A00001".to_string()].into_iter().collect();
        assert!(in_register_set(
            &present,
            &pyjson::PyStr::Text("C2099A00001".into())
        ));
        assert!(!in_register_set(
            &present,
            &pyjson::PyStr::Text("C2099A00002".into())
        ));
        assert!(!in_register_set(
            &present,
            &pyjson::PyStr::Lone(vec![0xD800])
        ));
        assert_eq!(
            rate_register_id(&Json::obj([("register_id", Json::str("C2099A00001"))])),
            Some(pyjson::PyStr::Text("C2099A00001".into()))
        );
        assert_eq!(
            rate_register_id(&Json::obj([("register_id", Json::Int(1.into()))])),
            None
        );
        assert_eq!(rate_register_id(&Json::Array(vec![])), None);
    }
}
