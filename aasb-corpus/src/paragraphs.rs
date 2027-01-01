// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Split the workspace member into smaller modules.

use crate::{Page, Result, hash};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

/// Australian conceptual framework amendments also prefix Australian labels,
/// for example `AusCFAus136.1`. Keep their full spelling for lookup.
fn label_prefix(label: &str) -> (&str, &str) {
    if let Some(number) = label.strip_prefix("AusCFAus") {
        return ("", number);
    }
    let value = label.strip_prefix("Aus").unwrap_or(label);
    let prefix = value.bytes().take_while(u8::is_ascii_uppercase).count();
    value.split_at(prefix)
}

// Labels identify extracted text; uncertain boundaries must remain review items.
pub(crate) fn valid_label(label: &str) -> bool {
    let (prefix, number) = label_prefix(label);
    prefix.len() <= 3
        && number.split('.').all(|part| {
            let digits = part.bytes().take_while(u8::is_ascii_digit).count();
            digits > 0
                && part.len() - digits <= 2
                && part.as_bytes()[digits..].iter().all(u8::is_ascii_uppercase)
        })
}

// A wrapped insertion may be promoted to a subheading. Preserve the
// distinction from underlined chapter titles such as "# <u>5.5 Scope</u>".
fn before_underline(line: &str) -> &str {
    let line = line.trim_start_matches([' ', '\t']);
    if line.starts_with("##") {
        line.trim_start_matches('#').trim_start_matches([' ', '\t'])
    } else {
        line
    }
}

fn plain_start(line: &str) -> &str {
    before_underline(line)
        .trim_start_matches("<u>")
        .trim_start_matches([' ', '\t', '#', '*', '_'])
}

fn unstrike(label: &str) -> &str {
    label
        .strip_prefix("<s>")
        .and_then(|s| s.strip_suffix("</s>"))
        .unwrap_or(label)
}

fn label_at(raw: &str) -> Option<&str> {
    let line = plain_start(raw);
    let end = line.find(char::is_whitespace)?;
    let label = line[..end].trim_end_matches(['*', '_']);
    let label = label
        .strip_suffix("</u>")
        .filter(|_| before_underline(raw).starts_with("<u>"))
        .unwrap_or(label);
    let label = unstrike(label);
    let body = plain_start(&line[end..]);
    if valid_label(label)
        && !calendar_date(label, body)
        && !(label == "CO2" && body.trim_end_matches('*') == "equivalent")
        && !(label.starts_with("CU") && (body.starts_with("and CU") || body.starts_with("CU")))
        && body.chars().any(char::is_alphabetic)
        && !body.starts_with(['-', '–', '—', '|'])
    {
        Some(label)
    } else {
        None
    }
}

fn footer(line: &str) -> bool {
    let plain = plain_start(line);
    plain
        .get(.."authorised version ".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("authorised version "))
        || (plain.starts_with("AASB ")
            && (line.trim_start().starts_with('#')
                || ["STANDARD", "APPENDIX", "COMPILATION", "CONTENTS"]
                    .iter()
                    .any(|word| plain.contains(word))))
}

/// The section and standard number can be separate footer fields, in either order.
/// A section name alone can be a real heading.
fn running_section(lines: &[&str], index: usize, next: Option<&Page>) -> bool {
    let plain = plain_start(lines[index]).trim_end_matches('*');
    let (section, number) = plain.split_once("** **AASB ").unwrap_or((plain, ""));
    let appendix = section
        .strip_prefix("APPENDIX ")
        .is_some_and(|suffix| suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_uppercase());
    if !appendix
        && !matches!(section, "STANDARD" | "BASIS FOR CONCLUSIONS")
        && !(section.starts_with("DELETED ") && section.ends_with(" TEXT"))
    {
        return false;
    }
    let mut tail = lines[index + 1..]
        .iter()
        .filter(|line| !line.trim().is_empty())
        .peekable();
    // A note after the imprint belongs to this page. Never run through it into
    // the next page, or past a completed paragraph into a column of labels.
    let mut previous = lines[..index]
        .iter()
        .rev()
        .filter(|s| !s.trim().is_empty())
        .peekable();
    let paired =
        !number.is_empty() || tail.peek().is_some() || previous.peek().is_some_and(|s| footer(s));
    paired
        && tail.all(|line| footer(line))
        && previous
            .find(|line| !footer(line) && !valid_label(line.trim()))
            .is_some_and(|line| {
                !line
                    .trim_end_matches('*')
                    .ends_with(['.', '?', '!', ']', '…'])
                    || continues_list(line, next)
            })
}

/// A full stop can end a clause without ending its numbered paragraph.
fn continues_list(line: &str, next: Option<&Page>) -> bool {
    let clause = |text: &str| match plain_start(text).as_bytes() {
        [b'(', letter @ b'a'..=b'z', b')', b' ', ..] => Some(*letter),
        _ => None,
    };
    clause(line).is_some_and(|letter| {
        next.and_then(|page| page.text.trim().lines().next())
            .and_then(clause)
            == Some(letter + 1)
    })
}

fn reference_footnote(line: &str) -> bool {
    // In a layout-preserving extraction the full note can occupy one
    // Markdown definition line. Keep the text and location with the citation.
    if let Some((number, body)) = line
        .trim()
        .strip_prefix("[^")
        .and_then(|s| s.split_once("]: "))
        && !body.trim().is_empty()
    {
        // A note marker may be both inserted and struck out, in either order.
        let bare = unstrike(number);
        let number = bare
            .strip_prefix("<u>")
            .and_then(|s| s.strip_suffix("</u>"))
            .map_or(bare, unstrike);
        return matches!(number, "*" | "†" | "‡") || check_label(number).is_ok();
    }
    let Some((number, body)) = line.trim().split_once(char::is_whitespace) else {
        return false;
    };
    number.bytes().all(|b| b.is_ascii_digit())
        && !number.is_empty()
        && (body.starts_with("Corresponding AASB Standard:")
            || body.starts_with("Corresponding AASB Standards:"))
}

fn heading(line: &str) -> bool {
    let line = line.trim();
    // PDF typography can promote lettered clauses and nested Roman clauses
    // to headings. They still belong to the numbered parent paragraph.
    if plain_start(line)
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .is_some_and(|(label, _)| {
            (label.len() == 1 && label.as_bytes()[0].is_ascii_lowercase())
                || matches!(label, "ii" | "iii" | "iv" | "vi" | "vii" | "viii" | "ix")
        })
    {
        return false;
    }
    let plain = line.trim_matches('*');
    line.starts_with('#')
        || plain.starts_with("Appendix ")
        || (line.starts_with("**")
            && line.ends_with("**")
            && plain.split_whitespace().count() < 18
            && !plain.ends_with(['.', ':', ';', ')', ']']))
}

/// A label's letter prefix (without `Aus`) and its dotted numbers with any letter suffix.
type Parts<'a> = (&'a str, Vec<(u32, u16)>);

fn parts(value: &str) -> Option<Parts<'_>> {
    let (prefix, number) = label_prefix(value);
    let numbers: Option<Vec<_>> = number
        .split('.')
        .map(|part| {
            let digits = part.trim_end_matches(|c: char| c.is_ascii_uppercase());
            // The suffix sequence continues from 39Z to 39AA, then 39AB.
            let suffix = part[digits.len()..]
                .bytes()
                .try_fold(0u16, |rank, letter| {
                    rank.checked_mul(26)?
                        .checked_add(u16::from(letter - b'A' + 1))
                })?;
            Some((digits.parse::<u32>().ok()?, suffix))
        })
        .collect();
    Some((prefix, numbers?))
}

/// True when `later` can continue the series `earlier` belongs to: the same letter prefix
/// and a leading number that does not go back. A change or restart marks another part of
/// the PDF, such as an appendix or reproduced text.
pub(crate) fn same_series(earlier: &str, later: &str) -> bool {
    match (parts(earlier), parts(later)) {
        (Some((prefix, first)), Some((next_prefix, next))) => {
            prefix == next_prefix && next[0].0 >= first[0].0
        }
        _ => false,
    }
}

fn follows(label: &str, next: &str) -> bool {
    let Some((prefix, current)) = parts(label) else {
        return false;
    };
    let Some((next_prefix, following)) = parts(next) else {
        return false;
    };
    if prefix != next_prefix {
        return false;
    }
    if following.len() > current.len() {
        return following.len() == current.len() + 1
            && following[..current.len()] == current
            && following.last() == Some(&(1, 0));
    }
    let last = following.len() - 1;
    let (number, suffix) = current[last];
    let (next_number, next_suffix) = following[last];
    current[..last] == following[..last]
        && ((number.checked_add(1) == Some(next_number) && next_suffix == 0)
            || (number == next_number && suffix.checked_add(1) == Some(next_suffix)))
}

/// One extracted line, or the part of it from `start` (a byte offset) when a deleted
/// paragraph's marker and the next label share the line.
struct Line<'a> {
    page: &'a Page,
    number: usize,
    full: &'a str,
    start: usize,
    text: &'a str,
    skip: bool,
    /// The paragraph label this line starts, if it anchors one.
    anchor: Option<&'a str>,
    /// True when the second reader, not the extracted text, supplies `anchor`.
    recovered: bool,
    /// The source explicitly marks this passage as an amendment or deleted text.
    amendment: bool,
    /// A repeated inline number cannot confirm the preceding boundary on its own.
    repeated: bool,
}

const OMISSIONS: [&str; 4] = [
    "[Deleted]",
    "[Deleted by the AASB]",
    "[Not included]",
    "[Repealed]",
];

pub(crate) fn check_label(label: &str) -> Result<()> {
    if label.len() > 32 || !label.is_ascii() || !valid_label(label) {
        return Err("use an exact paragraph label such as 35, B19, Aus25.1 or BC1; request the parent paragraph for lettered subparagraphs".into());
    }
    Ok(())
}

/// One anchored paragraph: its label, the physical page of its anchor, its candidate and
/// its search text.
pub(crate) struct Anchored {
    pub label: String,
    pub pdf_page: u32,
    pub candidate: Value,
    pub text: String,
}

/// Every anchored paragraph of one PDF in reading order, delimited as `lookup` delimits it.
/// `readings` holds the second reader's text of each page, if the snapshot has it.
pub(crate) fn index(pages: &[Page], readings: Option<&[String]>) -> Vec<Anchored> {
    let lines = page_lines(pages, readings);
    let anchors: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| line.anchor.map(|label| (i, label)))
        .collect();
    anchors
        .iter()
        .enumerate()
        .map(|(position, (start, label))| {
            let (candidate, text) = candidate(&lines, label, *start, anchors.get(position + 1));
            Anchored {
                label: (*label).to_owned(),
                pdf_page: lines[*start].page.page,
                candidate,
                text,
            }
        })
        .collect()
}

/// The lookup result for `label` from every candidate in reading order.
pub(crate) fn resolve(label: &str, candidates: Vec<Value>) -> Value {
    let count = candidates.len();
    let status = match count {
        0 => "not_found",
        1 if candidates[0]["needs_review"] == false => "found",
        1 => "needs_review",
        _ => "ambiguous",
    };
    let candidates: Vec<_> = candidates.into_iter().take(20).collect();
    json!({"paragraph":label,"status":status,"candidate_count":count,"candidates":candidates,
    "candidates_truncated":count > 20,
    "boundary":"Lookup uses extracted line anchors in the selected PDF, not a substring search or applicability decision. Repeated labels remain ambiguous. Read physical PDF pages for missing labels, layout or uncertain boundaries."})
}

pub(crate) fn lookup(pages: &[Page], label: &str) -> Result<Value> {
    check_label(label)?;
    let candidates = index(pages, None)
        .into_iter()
        .filter(|anchored| anchored.label == label)
        .map(|anchored| anchored.candidate)
        .collect();
    Ok(resolve(label, candidates))
}

fn tokens(text: &str) -> Vec<String> {
    crate::literal(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// True when the fragment's words appear contiguously in `reading`, starting and ending on
/// reading word boundaries. Case is kept and markup and punctuation are ignored. The reader
/// may split one fragment word into adjacent pieces (for example at a kerning gap), but no
/// reading word may be skipped, joined across fragment words or matched in part.
fn contiguous(fragment: &str, reading: &str) -> bool {
    let (fragment, reading) = (tokens(fragment), tokens(reading));
    let matches_at = |mut next: usize| {
        fragment.iter().all(|word| {
            let mut rest = word.as_str();
            while !rest.is_empty() {
                match reading
                    .get(next)
                    .and_then(|piece| rest.strip_prefix(piece.as_str()))
                {
                    Some(remaining) => (rest, next) = (remaining, next + 1),
                    None => return false,
                }
            }
            true
        })
    };
    !fragment.is_empty() && (0..reading.len()).any(matches_at)
}

fn found_fragments(result: &Value) -> Result<Vec<(String, u64)>> {
    let mut fragments = Vec::new();
    for fragment in result["candidates"][0]["fragments"]
        .as_array()
        .into_iter()
        .flatten()
    {
        match (fragment["text"].as_str(), fragment["pdf_page"].as_u64()) {
            (Some(text), Some(page)) if page > 0 => fragments.push((text.to_owned(), page)),
            _ => return Err("found paragraph has a fragment without text or a page".into()),
        }
    }
    if fragments.is_empty() {
        return Err("found paragraph has no fragments".into());
    }
    Ok(fragments)
}

fn flag_for_review(result: &mut Value, reason: &str) {
    let candidate = &mut result["candidates"][0];
    candidate["needs_review"] = json!(true);
    if let Some(reasons) = candidate["review_reasons"].as_array_mut() {
        reasons.push(json!(reason));
    }
    result["status"] = json!("needs_review");
}

/// Confirms a `found` paragraph against an independent reading of the same PDF pages.
/// Without that reading the status becomes `found_unconfirmed`; a mismatch or a fragment
/// without words needs review.
/// A found result without fragments, fragment text or physical pages is an error.
pub(crate) fn confirm(result: &mut Value, reading: Option<&(String, Vec<String>)>) -> Result<()> {
    if result["status"] != "found" {
        result["second_reader"] = json!({"status":"not_checked"});
        return Ok(());
    }
    let fragments = found_fragments(result)?;
    if fragments.iter().any(|(text, _)| tokens(text).is_empty()) {
        flag_for_review(
            result,
            "A fragment has no words for a second reader to confirm.",
        );
        result["second_reader"] = json!({"status":"not_checked"});
        return Ok(());
    }
    let Some((reader, pages)) = reading else {
        result["status"] = json!("found_unconfirmed");
        result["second_reader"] = json!({"status":"unavailable"});
        return Ok(());
    };
    let mut unconfirmed: Vec<u64> = fragments
        .iter()
        .filter(|(text, page)| {
            !usize::try_from(*page - 1)
                .ok()
                .and_then(|index| pages.get(index))
                .is_some_and(|reading| contiguous(text, reading))
        })
        .map(|(_, page)| *page)
        .collect();
    unconfirmed.dedup();
    if unconfirmed.is_empty() {
        result["second_reader"] = json!({"status":"confirmed","reader":reader});
        return Ok(());
    }
    flag_for_review(
        result,
        "A second reader did not confirm the fragment's words in order on its page.",
    );
    result["second_reader"] =
        json!({"status":"mismatch","reader":reader,"unconfirmed_pages":unconfirmed});
    Ok(())
}

mod labels;
use labels::{
    Starts, after_deleted_marker, after_omission, deleted_range, footnote_at, front_matter,
    page_lines, plain_number, row_anchor, sentence_ends, sentence_labels, starts_omission,
    table_label,
};
mod notes;
use notes::{NOTE_DIGITS, note_mark, note_words, restore_table_tail, trim_final_notes};
mod headings;
use headings::{introduced_caption, marked_title, trim_confirmed_headings};
mod openings;
use openings::{
    RECOVERY_WORDS, can_precede_paragraph, column_opening, continuation, first_words,
    joined_column, page_labels, page_reading, paragraph_starts, recovery_series, unique_opening,
    wrapped_reference,
};
mod recovery;
use recovery::{
    not_text, numbered_instruction, omitted_before, recovered_labels, resumes_instruction,
};
mod sequence;
use sequence::{
    appears_later_in_series, at_page_foot, calendar_date, confirms_opening, confirms_start,
    date_start, deleted_heading, following,
};
mod page_tail;
use page_tail::lines_with;
mod candidates;
use candidates::{amendment_instruction, candidate};

#[cfg(test)]
mod tests;
