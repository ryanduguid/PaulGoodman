//! Facts the build derives from the snapshot's own sources: paragraph citations in page
//! text, reporting tiers stated in catalogue titles and the period text of each version.
//! Anything a source does not state stays empty.

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move catalogue and date tests to their own module.

use crate::Page;
use serde_json::{Value, json};

/// One paragraph cited as `paragraph LABEL of AASB N` in a page's text.
#[derive(Debug, PartialEq)]
pub(crate) struct Citation {
    pub pdf_page: u32,
    pub line: usize,
    pub standard: String,
    pub label: String,
}

/// Strips markup and trailing punctuation from one word.
fn clean(word: &str) -> &str {
    word.trim_matches(['*', '_'])
        .trim_end_matches([',', ';', ':', '.', ')', ']', '*', '_'])
}

/// A parenthesised subparagraph tail such as `(c)` or `(ii)` after `clean` stripped `)`.
fn subparagraph(word: &str) -> bool {
    word.strip_prefix('(').is_some_and(|rest| {
        (1..=3).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_lowercase())
    })
}

/// `AASB N` when `words` start with it; N is digits or `S` and digits.
fn standard(words: &[(usize, &str)]) -> Option<String> {
    let [(_, of), (_, aasb), (_, number), ..] = words else {
        return None;
    };
    let number = clean(number);
    let digits = number.strip_prefix('S').unwrap_or(number);
    (clean(of) == "of"
        && clean(aasb) == "AASB"
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then(|| format!("AASB {number}"))
}

/// The labels listed from the start of `words`, and how many words they use. A range cites
/// its endpoints only; a lettered subparagraph such as `35(a)` or `35(a)–(c)` cites its parent.
fn labels<'a>(words: &[(usize, &'a str)]) -> (Vec<&'a str>, usize) {
    let mut labels = Vec::new();
    let mut used = 0;
    for (_, word) in words {
        let word = clean(word);
        if matches!(word, "and" | "or" | "to") || (!labels.is_empty() && subparagraph(word)) {
            used += 1;
            continue;
        }
        let parts: Vec<&str> = word
            .split(['–', '-'])
            .enumerate()
            .filter(|(index, part)| *index == 0 || !subparagraph(part))
            .map(|(_, part)| part.split('(').next().unwrap_or_default())
            .collect();
        if !parts
            .iter()
            .all(|part| crate::paragraphs::valid_label(part))
        {
            break;
        }
        labels.extend(parts);
        used += 1;
    }
    (labels, used)
}

/// Every `paragraph(s) LABEL[, LABEL and LABEL] of AASB N` in the pages' text.
pub(crate) fn citations(pages: &[Page]) -> Vec<Citation> {
    let mut found = Vec::new();
    for page in pages {
        let words: Vec<(usize, &str)> = page
            .text
            .lines()
            .enumerate()
            .flat_map(|(index, line)| line.split_whitespace().map(move |w| (index + 1, w)))
            .collect();
        for (start, (line, word)) in words.iter().enumerate() {
            let word = clean(word)
                .trim_start_matches(['(', '['])
                .to_ascii_lowercase();
            if !matches!(word.as_str(), "paragraph" | "paragraphs") {
                continue;
            }
            let (listed, used) = labels(&words[start + 1..]);
            let Some(standard) = standard(&words[start + 1 + used..]) else {
                continue;
            };
            found.extend(listed.into_iter().map(|label| Citation {
                pdf_page: page.page,
                line: *line,
                standard: standard.clone(),
                label: label.to_owned(),
            }));
        }
    }
    found
}

fn names(metadata: &[Value]) -> impl Iterator<Item = &str> {
    metadata
        .iter()
        .flat_map(|row| [&row["standard"], &row["title"]])
        .filter_map(Value::as_str)
}

/// What kind of document cites: from its catalogue rows only.
pub(crate) fn kind(metadata: &[Value]) -> &'static str {
    let named = |test: &dyn Fn(&str) -> bool| names(metadata).any(test);
    if named(&|name| {
        name.strip_prefix("AASB ")
            .unwrap_or(name)
            .starts_with("Interpretation")
    }) {
        "interpretation"
    } else if named(&|name| name.contains("Agenda Decision")) {
        "agenda_decision"
    } else if metadata.iter().any(|row| row["standard"].is_string()) {
        "standard"
    } else if named(&|name| name.contains("Amendments")) {
        "amending_standard"
    } else {
        "other"
    }
}

/// The tier a title states: `Tier N Entities` or a closing `Tier N Disclosures`.
fn stated_tier(title: &str) -> Option<u64> {
    let (_, rest) = title.split_once("Tier ")?;
    let (number, rest) = rest.split_once(' ')?;
    let tier = number.parse().ok()?;
    (rest.starts_with("Entities") || rest.trim_end() == "Disclosures").then_some(tier)
}

/// The reporting tier a document's catalogue title states, with that title; else null.
pub(crate) fn reporting_tier(catalogue: &Value, metadata: &[Value]) -> Value {
    let standards: Vec<&str> = metadata
        .iter()
        .filter_map(|row| row["standard"].as_str())
        .collect();
    let listed = catalogue["listings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| {
            row["standard"]
                .as_str()
                .is_some_and(|s| standards.contains(&s))
        })
        .filter_map(|row| row["title"].as_str());
    let own = metadata.iter().filter_map(|row| row["title"].as_str());
    let tiers: Vec<(u64, &str)> = listed
        .chain(own)
        .filter_map(|title| Some((stated_tier(title)?, title)))
        .collect();
    match tiers.first() {
        Some((tier, title)) if tiers.iter().all(|(other, _)| other == tier) => {
            json!({"tier":tier,"basis":title})
        }
        _ => json!({"tier":null,"basis":null}),
    }
}

pub(crate) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Number of calendar days in `month` (1..=12) of `year`.
pub(crate) fn days_in_month(year: u32, month: usize) -> u32 {
    match month {
        2 if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The ISO date written as `1 January 2027` straight after `marker`.
fn date_after(text: &str, marker: &str) -> Option<String> {
    let (_, rest) = text.split_once(marker)?;
    let mut words = rest.split_whitespace();
    let day: u32 = words.next()?.parse().ok()?;
    let name = words.next()?;
    let month = MONTHS.iter().position(|m| *m == name)? + 1;
    let year: u32 = clean(words.next()?).parse().ok()?;
    ((1000..=9999).contains(&year) && (1..=days_in_month(year, month)).contains(&day))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// The period bounds one catalogue text states, as ISO dates. `complete` is false when the
/// text names a date in a way not read here.
#[derive(Clone, Default, PartialEq)]
struct Periods {
    from: Option<String>,
    before: Option<String>,
    ends_before: Option<String>,
    ends_from: Option<String>,
    complete: bool,
}

/// Reads the mandatory periods; an early-application sentence is optional and not read.
fn periods(text: &str) -> Periods {
    let text = ["Early application", "Earlier application"]
        .iter()
        .fold(text, |text, marker| {
            text.split(marker).next().unwrap_or_default()
        });
    // 'but before' bounds whichever clause it follows: period beginnings or period ends.
    let ends_clause = text.find("but before ").is_some_and(|at| {
        text[..at].rfind("end on or after ") > text[..at].rfind("beginning on or after ")
    });
    let but_before = date_after(text, "but before ");
    let (but_before, ends_but_before) = if ends_clause {
        (None, but_before)
    } else {
        (but_before, None)
    };
    let found = Periods {
        from: date_after(text, "beginning on or after "),
        before: but_before.or_else(|| date_after(text, "beginning before ")),
        ends_before: ends_but_before.or_else(|| date_after(text, "end before ")),
        ends_from: date_after(text, "end on or after "),
        complete: false,
    };
    let read = [
        &found.from,
        &found.before,
        &found.ends_before,
        &found.ends_from,
    ]
    .iter()
    .filter(|date| date.is_some())
    .count();
    let stated = text
        .split_whitespace()
        .filter(|word| MONTHS.contains(&clean(word)))
        .count();
    Periods {
        complete: read == stated,
        ..found
    }
}

/// One text's status on `day`, or `None` when the text is not fully read.
fn status(periods: &Periods, day: &str) -> Option<&'static str> {
    let passed = |date: &Option<String>| date.as_deref().is_some_and(|d| d <= day);
    if !periods.complete {
        None
    } else if periods.from.as_deref().is_some_and(|f| f > day) {
        Some("not_yet_effective")
    } else if passed(&periods.before) || passed(&periods.ends_before) {
        Some("superseded")
    } else {
        periods.from.is_some().then_some("current")
    }
}

/// Whether `day` is a valid calendar ISO date `YYYY-MM-DD`.
pub(crate) fn valid_iso_date(day: &str) -> bool {
    let b = day.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || ![0, 1, 2, 3, 5, 6, 8, 9]
            .into_iter()
            .all(|i| b[i].is_ascii_digit())
    {
        return false;
    }
    let digit = |i: usize| u32::from(b[i] - b'0');
    let year = digit(0) * 1000 + digit(1) * 100 + digit(2) * 10 + digit(3);
    let month = (digit(5) * 10 + digit(6)) as usize;
    let date = digit(8) * 10 + digit(9);
    (1000..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&date)
}

/// Whether `validity` establishes that the document is superseded at `as_at`:
/// `Some(true)` for `superseded`, `Some(false)` for `current` or
/// `not_yet_effective`, and `None` when the source is silent or unread.
pub(crate) fn superseded_flag(validity: &Value) -> Option<bool> {
    validity["status"]
        .as_str()
        .map(|status| status == "superseded")
}

/// The periods a document's catalogue rows state, and its status at `as_at`:
/// `not_yet_effective` before its first period may begin, `superseded` once
/// no period beginning on that date is covered, else `current`. The status needs every row
/// fully read and agreeing; the dates need every row to state the same periods. `superseded_by` is filled once every document is
/// known.
pub(crate) fn validity_at(as_at: Option<&str>, metadata: &[Value]) -> Value {
    let texts: Vec<&str> = metadata
        .iter()
        .filter_map(|row| row["applies_to_periods_text"].as_str())
        .collect();
    let stated: Vec<Periods> = texts.iter().map(|text| periods(text)).collect();
    let agreed = stated
        .first()
        .filter(|first| stated.iter().all(|p| p == *first))
        .cloned()
        .unwrap_or_default();
    let statuses: Vec<_> = stated
        .iter()
        .map(|p| as_at.and_then(|day| status(p, day)))
        .collect();
    let status = statuses
        .first()
        .filter(|first| statuses.iter().all(|s| s == *first))
        .copied()
        .flatten();
    json!({"status":status,"as_at":as_at,"applies_from":agreed.from,
        "applies_before":agreed.before,"periods_ending_before":agreed.ends_before,
        "periods_ending_on_or_after":agreed.ends_from,"superseded_by":[],"source_text":texts})
}

/// The periods a document's catalogue rows state, and its status at the catalogue's
/// retrieval date.
pub(crate) fn validity(catalogue: &Value, metadata: &[Value]) -> Value {
    validity_at(catalogue["retrieved_date"].as_str(), metadata)
}

#[cfg(test)]
mod tests;
