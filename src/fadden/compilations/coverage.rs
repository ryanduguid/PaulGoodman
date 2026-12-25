// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Per-title compilation window coverage and 30 June balance-date checks.
use std::collections::{BTreeMap, BTreeSet};

use super::{FOLDER, listed_dates, root_windows, window};
use crate::fadden::corpus_paths::{child, iso_date, register_id};
use crate::fadden::rates::thousands;
use crate::fadden::{Exc, get, getitem, iterate, json_error};
use crate::py::Date;
use crate::pyjson::{self, Json};
use crate::pypath;

/// Merged compilation-window coverage for one listed title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleCoverage {
    pub register_id: String,
    pub days_covered: i64,
    pub span_days: i64,
    pub first_date: String,
    pub last_date: String,
    windows: Vec<(i64, i64)>,
}

impl TitleCoverage {
    /// Whether the half-open merged windows cover proleptic ordinal `day`.
    #[must_use]
    pub fn covers(&self, day: i64) -> bool {
        self.windows.iter().any(|&(s, e)| s <= day && day < e)
    }
}

fn strict_date(raw: &str) -> Option<Date> {
    iso_date(raw).ok().and_then(|d| Date::fromisoformat(&d))
}

fn merge_intervals(mut intervals: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    intervals.sort_unstable();
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (start, end) in intervals {
        if end <= start {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
            continue;
        }
        merged.push((start, end));
    }
    merged
}

fn collect_dated_windows(
    dist_root: &str,
    src: &Json,
    held: &mut BTreeMap<String, Vec<(String, Option<String>)>>,
) -> Result<(), Exc> {
    let folder = pypath::join(dist_root, FOLDER);
    for on in listed_dates(src)? {
        let dir = pypath::join(&folder, &on);
        let path = match child(&dir, &["sources.json"]) {
            Ok(path) if std::fs::metadata(&path).is_ok_and(|m| m.is_file()) => path,
            _ => continue,
        };
        let text = crate::pyio::read_text(&path)?;
        let listing = pyjson::loads_standard(&text).map_err(json_error)?;
        for title in iterate(getitem(&listing, "titles")?)? {
            let rid = register_id(getitem(&title, "register_id")?)?;
            let (start, end) = window(&title, &on, &rid)?;
            held.entry(rid).or_default().push((start, Some(end)));
        }
    }
    Ok(())
}

/// Compute merged day coverage per title from root and earlier compilation windows.
///
/// An open current compilation ends inclusively on the title's `retrieved`
/// date when present, falling back to `sources.json`'s `retrieved` date.
/// Titles without any valid bounded window are omitted so minimal fixtures
/// produce no extra output.
#[must_use = "title coverage should be reported or checked"]
pub fn title_coverage(dist_root: &str, src: &Json) -> Result<Vec<TitleCoverage>, Exc> {
    let mut held: BTreeMap<String, Vec<(String, Option<String>)>> = BTreeMap::new();
    root_windows(src, &mut held)?;
    collect_dated_windows(dist_root, src, &mut held)?;
    let retrieved_end = src
        .get("retrieved")
        .and_then(Json::as_str)
        .and_then(strict_date)
        .and_then(|d| d.add_days(1))
        .map(|d| d.ordinal());
    let mut per_title_retrieved: BTreeMap<String, i64> = BTreeMap::new();
    for title in iterate(getitem(src, "titles")?)? {
        if let Ok(rid) = register_id(getitem(&title, "register_id")?)
            && let Some(end) = title
                .get("retrieved")
                .and_then(Json::as_str)
                .and_then(strict_date)
                .and_then(|d| d.add_days(1))
                .map(|d| d.ordinal())
        {
            per_title_retrieved.insert(rid, end);
        }
    }
    let mut out = Vec::new();
    for (rid, raw_windows) in held {
        let mut intervals = Vec::new();
        for (start, end) in raw_windows {
            let Some(start_date) = strict_date(&start) else {
                continue;
            };
            let end_ord = match end {
                Some(ref d) => strict_date(d).map(|dt| dt.ordinal()),
                None => per_title_retrieved.get(&rid).copied().or(retrieved_end),
            };
            if let Some(end_ord) = end_ord {
                intervals.push((start_date.ordinal(), end_ord));
            }
        }
        let merged = merge_intervals(intervals);
        if merged.is_empty() {
            continue;
        }
        let days_covered: i64 = merged.iter().map(|&(s, e)| e - s).sum();
        let first_ord = merged[0].0;
        let last_ord = merged[merged.len() - 1].1;
        let Some(first_date) = Date::from_ordinal(first_ord) else {
            continue;
        };
        let Some(last_date) = Date::from_ordinal(last_ord - 1) else {
            continue;
        };
        out.push(TitleCoverage {
            register_id: rid,
            days_covered,
            span_days: last_ord - first_ord,
            first_date: first_date.isoformat(),
            last_date: last_date.isoformat(),
            windows: merged,
        });
    }
    Ok(out)
}

/// Format one `dist_verify` output line per title with valid compilation windows.
#[must_use]
pub fn format_coverage(items: &[TitleCoverage]) -> Vec<String> {
    items
        .iter()
        .map(|item| {
            let days = usize::try_from(item.days_covered).unwrap_or(0);
            let span = usize::try_from(item.span_days).unwrap_or(0);
            format!(
                "  coverage {}: {} days ({}..={}, {} day span)",
                item.register_id,
                thousands(days),
                item.first_date,
                item.last_date,
                thousands(span),
            )
        })
        .collect()
}

/// Parse `<YYYY>..<YYYY>` or `<YYYY>..=<YYYY>` as an inclusive year range.
#[must_use = "parsed year range should be checked"]
pub fn parse_year_range(spec: &str) -> Result<(i32, i32), String> {
    let (left, right) = spec
        .split_once("..=")
        .or_else(|| spec.split_once(".."))
        .ok_or_else(|| "expected YYYY..YYYY year range".to_string())?;
    let parse_year = |raw: &str| -> Result<i32, String> {
        let bytes = raw.as_bytes();
        if bytes.len() != 4 || !bytes.iter().all(u8::is_ascii_digit) {
            return Err(format!("invalid year {raw:?}; expected 4 digits"));
        }
        let year = bytes
            .iter()
            .fold(0i32, |acc, &b| acc * 10 + i32::from(b - b'0'));
        if !(1000..=9999).contains(&year) {
            return Err(format!("year {year} out of range 1000..=9999"));
        }
        Ok(year)
    };
    let start = parse_year(left)?;
    let end = parse_year(right)?;
    if start > end {
        return Err(format!("start year {start} exceeds end year {end}"));
    }
    Ok((start, end))
}

struct Unavailable {
    global: BTreeSet<String>,
    by_title: BTreeMap<String, BTreeSet<String>>,
}

impl Unavailable {
    fn contains(&self, rid: &str, date: &str) -> bool {
        self.global.contains(date)
            || self
                .by_title
                .get(rid)
                .is_some_and(|dates| dates.contains(date))
    }
}

fn date_set(value: &Json) -> Result<BTreeSet<String>, Exc> {
    let mut out = BTreeSet::new();
    for item in iterate(value)? {
        let raw = item
            .as_str()
            .ok_or_else(|| Exc::value("unavailable_dates entries must be YYYY-MM-DD strings"))?;
        out.insert(iso_date(raw)?);
    }
    Ok(out)
}

fn parse_unavailable_dates(src: &Json) -> Result<Unavailable, Exc> {
    let mut out = Unavailable {
        global: BTreeSet::new(),
        by_title: BTreeMap::new(),
    };
    let Some(value) = get(src, "unavailable_dates")? else {
        return Ok(out);
    };
    match value {
        Json::Array(_) => out.global = date_set(value)?,
        Json::Object(pairs) => {
            for (key, dates) in pairs {
                let rid = register_id(&Json::Str(key.clone()))?;
                out.by_title.insert(rid, date_set(dates)?);
            }
        }
        _ => {
            return Err(Exc::value(
                "sources.json unavailable_dates must be an array or object",
            ));
        }
    }
    Ok(out)
}

/// Return undeclared missing 30 June entries and the count of excused
/// (declared unavailable) 30 June dates in `start_year..=end_year`.
#[must_use = "30 June check result should be reported"]
pub fn june_30_report(
    src: &Json,
    coverage: &[TitleCoverage],
    start_year: i32,
    end_year: i32,
) -> Result<(Vec<String>, usize), Exc> {
    if start_year > end_year {
        return Err(Exc::value("require-june-30 start year exceeds end year"));
    }
    let unavailable = parse_unavailable_dates(src)?;
    let by_id: BTreeMap<&str, &TitleCoverage> = coverage
        .iter()
        .map(|item| (item.register_id.as_str(), item))
        .collect();
    let mut titles = BTreeSet::new();
    for title in iterate(getitem(src, "titles")?)? {
        titles.insert(register_id(getitem(&title, "register_id")?)?);
    }
    let mut missing = Vec::new();
    let mut excused = 0usize;
    for rid in titles {
        let covered = by_id.get(rid.as_str()).copied();
        let mut gaps = Vec::new();
        for year in start_year..=end_year {
            let june_30 = Date::new(i64::from(year), 6, 30).map_err(Exc::value)?;
            let iso = june_30.isoformat();
            let held = covered.is_some_and(|item| item.covers(june_30.ordinal()));
            if !held {
                if unavailable.contains(&rid, &iso) {
                    excused += 1;
                } else {
                    gaps.push(iso);
                }
            }
        }
        if !gaps.is_empty() {
            missing.push(format!("{rid}: {}", gaps.join(", ")));
        }
    }
    Ok((missing, excused))
}

/// Return one entry per title listing undeclared missing 30 June dates in `start_year..=end_year`.
#[must_use = "missing 30 June dates should be reported"]
pub fn missing_june_30(
    src: &Json,
    coverage: &[TitleCoverage],
    start_year: i32,
    end_year: i32,
) -> Result<Vec<String>, Exc> {
    june_30_report(src, coverage, start_year, end_year).map(|(missing, _)| missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_dated_sources(root: &std::path::Path, on: &str, body: &str) {
        let dir = root.join("compilations").join(on);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sources.json"), body).unwrap();
    }

    #[test]
    fn title_coverage_merges_overlapping_windows_and_handles_leap_year() {
        let dir = tempfile::tempdir().unwrap();
        // 2024 is a leap year (366 days in 2024-01-01..=2024-12-31).
        write_dated_sources(
            dir.path(),
            "2024-07-01",
            r#"{"in_force_on":"2024-07-01","titles":[
                {"register_id":"C2004A00001","compilation_date":"2024-01-01","superseded_from":"2024-09-01"},
                {"register_id":"C2004A00001","compilation_date":"2024-06-01","superseded_from":"2025-01-01"}
            ]}"#,
        );
        let src = pyjson::loads_standard(
            r#"{
                "retrieved":"2025-07-01",
                "compilations":["2024-07-01"],
                "titles":[
                    {"register_id":"C2004A00001","compilation_date":"2025-01-01","version_is_current":true}
                ]
            }"#,
        )
        .unwrap();
        let cov = title_coverage(&dir.path().to_string_lossy(), &src).unwrap();
        assert_eq!(cov.len(), 1);
        // 2024-01-01..2025-01-01 (366) + 2025-01-01..=2025-07-01 (182) = 548 days, no gap.
        assert_eq!(cov[0].days_covered, 548);
        assert_eq!(cov[0].span_days, 548);
        assert_eq!(cov[0].first_date, "2024-01-01");
        assert_eq!(cov[0].last_date, "2025-07-01");
        assert_eq!(
            format_coverage(&cov),
            vec!["  coverage C2004A00001: 548 days (2024-01-01..=2025-07-01, 548 day span)"]
        );
        assert!(missing_june_30(&src, &cov, 2024, 2025).unwrap().is_empty());
    }

    #[test]
    fn missing_june_30_flags_undeclared_gaps_and_honours_unavailable_dates() {
        let dir = tempfile::tempdir().unwrap();
        write_dated_sources(
            dir.path(),
            "2022-07-01",
            r#"{"in_force_on":"2022-07-01","titles":[
                {"register_id":"C2004A00001","compilation_date":"2022-07-01","superseded_from":"2022-12-31"}
            ]}"#,
        );
        let src_undeclared = pyjson::loads_standard(
            r#"{
                "retrieved":"2024-07-05",
                "compilations":["2022-07-01"],
                "titles":[
                    {"register_id":"C2004A00001","compilation_date":"2024-06-01","version_is_current":true},
                    {"register_id":"C2004A00002","version_is_current":true}
                ]
            }"#,
        )
        .unwrap();
        let cov = title_coverage(&dir.path().to_string_lossy(), &src_undeclared).unwrap();
        // C2004A00001 covers 2024-06-30, misses 2022-06-30 and 2023-06-30.
        // C2004A00002 has no windows, so misses all 3 years.
        assert_eq!(
            missing_june_30(&src_undeclared, &cov, 2022, 2024).unwrap(),
            vec![
                "C2004A00001: 2022-06-30, 2023-06-30",
                "C2004A00002: 2022-06-30, 2023-06-30, 2024-06-30",
            ]
        );

        let src_object_exceptions = pyjson::loads_standard(
            r#"{
                "retrieved":"2024-07-05",
                "compilations":["2022-07-01"],
                "unavailable_dates":{
                    "C2004A00001":["2022-06-30","2023-06-30"],
                    "C2004A00002":["2022-06-30","2023-06-30","2024-06-30"]
                },
                "titles":[
                    {"register_id":"C2004A00001","compilation_date":"2024-06-01","version_is_current":true},
                    {"register_id":"C2004A00002","version_is_current":true}
                ]
            }"#,
        )
        .unwrap();
        assert!(
            missing_june_30(&src_object_exceptions, &cov, 2022, 2024)
                .unwrap()
                .is_empty()
        );

        let src_array_exceptions = pyjson::loads_standard(
            r#"{
                "retrieved":"2024-07-05",
                "unavailable_dates":["2022-06-30","2023-06-30","2024-06-30"],
                "titles":[
                    {"register_id":"C2004A00001","compilation_date":"2024-06-01","version_is_current":true}
                ]
            }"#,
        )
        .unwrap();
        assert!(
            missing_june_30(&src_array_exceptions, &cov, 2022, 2024)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn parse_year_range_and_unavailable_dates_reject_invalid_inputs() {
        assert_eq!(parse_year_range("2021..2026").unwrap(), (2021, 2026));
        assert_eq!(parse_year_range("2021..=2021").unwrap(), (2021, 2021));
        for bad in ["2026..2021", "bad", "21..26", "2021..", "0999..2020"] {
            assert!(parse_year_range(bad).is_err(), "{bad}");
        }
        let bad_type = pyjson::loads_standard(r#"{"titles":[],"unavailable_dates":123}"#).unwrap();
        assert!(matches!(
            missing_june_30(&bad_type, &[], 2022, 2023),
            Err(Exc::Value { .. })
        ));
        let bad_date =
            pyjson::loads_standard(r#"{"titles":[],"unavailable_dates":["2022-02-30"]}"#).unwrap();
        assert!(matches!(
            missing_june_30(&bad_date, &[], 2022, 2023),
            Err(Exc::Value { .. })
        ));
        let non_str =
            pyjson::loads_standard(r#"{"titles":[],"unavailable_dates":[20220630]}"#).unwrap();
        assert!(matches!(
            missing_june_30(&non_str, &[], 2022, 2023),
            Err(Exc::Value { .. })
        ));
        assert!(matches!(
            missing_june_30(&bad_type, &[], 2024, 2023),
            Err(Exc::Value { .. })
        ));
        assert!(strict_date("2024W011").is_none());
    }

    #[test]
    fn title_coverage_uses_per_title_retrieved_and_skips_invalid_windows() {
        let dir = tempfile::tempdir().unwrap();
        let src = pyjson::loads_standard(
            r#"{
                "retrieved":"2024-06-30",
                "compilations":["2023-07-01"],
                "titles":[
                    {"register_id":"C2004A00001","compilation_date":"2024-06-01","retrieved":"2024-07-02","version_is_current":true},
                    {"register_id":"C2004A00002","compilation_date":"2024-07-05","version_is_current":true},
                    {"register_id":"C2004A00003","compilation_date":"2024-W01-1","version_is_current":true}
                ]
            }"#,
        )
        .unwrap();
        // Missing compilations/2023-07-01/sources.json is skipped cleanly;
        // C2004A00001 uses per-title retrieved 2024-07-02 (32 days);
        // C2004A00002 has end <= start and is omitted;
        // C2004A00003 has a non-YYYY-MM-DD start date and is omitted.
        let cov = title_coverage(&dir.path().to_string_lossy(), &src).unwrap();
        assert_eq!(cov.len(), 1);
        assert_eq!(cov[0].register_id, "C2004A00001");
        assert_eq!(cov[0].days_covered, 32);
        assert_eq!(cov[0].last_date, "2024-07-02");
        assert!(
            missing_june_30(&src, &cov, 2024, 2024)
                .unwrap()
                .iter()
                .any(|m| m.starts_with("C2004A00002:"))
        );
        assert_eq!(june_30_report(&src, &cov, 2024, 2024).unwrap().1, 0);
    }
}
