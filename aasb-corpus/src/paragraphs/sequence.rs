// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move sequence logic into its own module.

use super::labels::SentenceLabel;
use super::{
    HashMap, Page, RECOVERY_WORDS, Starts, after_omission, can_precede_paragraph, continuation,
    deleted_range, first_words, follows, footer, footnote_at, front_matter, heading, label_at,
    parts, plain_start, recovery_series, reference_footnote, resumes_instruction, same_series,
    sentence_ends, sentence_labels,
};

/// The byte offset in `text` of the first sentence label that follows `current` and anchors.
pub(super) fn following(
    text: &str,
    current: &str,
    occurrences: &HashMap<&str, Starts>,
    reading: Option<&str>,
    lines: &[&str],
) -> Option<usize> {
    if text.trim_start().starts_with('|') || text.contains("<table") {
        return None;
    }
    let bracket = after_bracket(text, current, reading);
    let single = sentence_labels(text)
        .find(|candidate| {
            confirmed_following(text, current, occurrences, reading, lines, candidate)
        })
        .map(|(at, _, _)| at);
    let single = single.into_iter().chain(bracket).min();
    if !text.contains('–') {
        return single;
    }
    let range = sentence_ends(text).find_map(|(at, _)| {
        let (first, _) = deleted_range(&text[at..])?;
        follows(current, first).then_some(at)
    });
    single.into_iter().chain(range).min()
}

fn after_bracket(text: &str, current: &str, reading: Option<&str>) -> Option<usize> {
    // The reference after a sentence can share its line with the next
    // paragraph. Require the new label and opening words in the other reading.
    reading.and_then(|page| {
        text.match_indices("] ").find_map(|(at, _)| {
            let next = &text[at + 2..];
            let label = label_at(next)?;
            // After a reference allow one word split by the second reader.
            (follows(current, label) && confirms_opening(page, label, next, true)).then_some(at + 2)
        })
    })
}

fn confirmed_following(
    text: &str,
    current: &str,
    occurrences: &HashMap<&str, Starts>,
    reading: Option<&str>,
    lines: &[&str],
    candidate: &SentenceLabel<'_>,
) -> bool {
    let (at, inner, plain) = candidate;
    // An Australian framework paragraph can repeat the preceding
    // number. Require an independent start, even for a unique label.
    if inner.strip_prefix("AusCF") == Some(current) {
        return reading.is_some_and(|page| confirms_start(page, inner, &text[*at..]));
    }
    if !follows(current, inner) {
        if *plain && resumes_instruction(&text[*at..], inner, reading, lines) {
            return true;
        }
        // An amendment can skip a letter within the same number.
        // Require the printed opening, even for a unique inline label.
        let suffix = |c: char| c.is_ascii_uppercase();
        return inner.ends_with(suffix)
            && current.trim_end_matches(suffix) == inner.trim_end_matches(suffix)
            && recovery_series(Some(current), inner)
            && reading.is_some_and(|page| confirms_start(page, inner, &text[*at..]));
    }
    let deleted = plain_start(&text[*at..])
        .split_once(char::is_whitespace)
        .is_some_and(|(_, tail)| after_omission(tail).is_some());
    deleted
        || occurrences.get(inner).is_some_and(|starts| {
            if *plain {
                starts.0 == 1
            } else {
                *starts == (0, 0, 1)
            }
        })
        || reading.is_some_and(|page| confirms_start(page, inner, &text[*at..]))
}

/// True when `index` at byte `at` is a plain-number line at the foot of a page that already
/// anchored a paragraph, preceded by body text and followed only by wrapped lines or running text.
pub(super) fn at_page_foot(
    anchored_here: bool,
    texts: &[&str],
    index: usize,
    at: usize,
    label: &str,
) -> bool {
    let running =
        |line: &str| footer(line) || (heading(line) && plain_start(line).starts_with("AASB "));
    at == 0
        && anchored_here
        && label.bytes().all(|b| b.is_ascii_digit())
        && texts[..index]
            .iter()
            .rev()
            .find(|line| !line.trim().is_empty() && !running(line))
            .is_some_and(|line| !heading(line))
        && texts[index + 1..]
            .iter()
            .all(|line| running(line) || (!heading(line) && label_at(line).is_none()))
}

pub(super) fn deleted_heading(lower: &str) -> bool {
    lower.ends_with(" text")
        && (lower.starts_with("deleted ")
            || (lower.starts_with("aasb ") && lower.contains("deleted ")))
}

fn section_reset_line(prev: Option<&str>, line: &str) -> bool {
    let trimmed = line.trim();
    let plain = plain_start(trimmed).trim_end_matches(['*', '_']).trim();
    let lower = plain.to_ascii_lowercase();
    let marked = trimmed.starts_with('#')
        || (trimmed.starts_with("**") && trimmed.ends_with("**"))
        || (trimmed.starts_with('*') && trimmed.ends_with('*'));
    let is_heading = (marked || prev.is_none_or(can_precede_paragraph))
        && !plain.ends_with(['.', ',', ';', ':', ')', ']'])
        && plain.split_whitespace().count() < 12;
    let appendix = plain
        .get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case("appendix "))
        && (marked
            || plain[9..]
                .split_whitespace()
                .nth(1)
                .is_none_or(|w| !w.starts_with(char::is_lowercase)));
    is_heading && (deleted_heading(&lower) || appendix)
}

/// A wrapped effective date, table caption or publication date is not a
/// numbered paragraph. Worked examples also use years such as 20X2.
pub(super) fn calendar_date(label: &str, body: &str) -> bool {
    if !matches!(label.parse::<u8>(), Ok(1..=31)) {
        return false;
    }
    let mut words = body.split_whitespace();
    words
        .next()
        .is_some_and(|month| crate::derived::MONTHS.contains(&month))
        && words.next().is_some_and(|word| {
            word.bytes().take_while(u8::is_ascii_digit).count() == 4
                || matches!(
                    word.trim_end_matches(['.', ',', ';', ':', ')']).as_bytes(),
                    [b'2', b'0', b'X', b'0'..=b'9']
                )
        })
}

pub(super) fn date_start(line: &str) -> bool {
    plain_start(line)
        .split_whitespace()
        .nth(1)
        .is_some_and(|month| crate::derived::MONTHS.contains(&month.trim_end_matches([',', '.'])))
}

fn series_moved_past(current: Option<&str>, label: &str, later: &str) -> bool {
    parts(label)
        .zip(parts(later))
        .is_some_and(|((_, n_label), (p_later, n_later))| {
            !p_later.is_empty()
                || current.is_some_and(|c| !same_series(c, later))
                || (!later.starts_with("Aus") && n_later > n_label)
        })
}

pub(super) fn later_line_labels<'a>(
    prev: Option<&str>,
    line: &'a str,
    idx: usize,
    recovered: &[(usize, usize, &'a str)],
) -> Vec<&'a str> {
    let line_label = label_at(line).filter(|l| {
        prev.is_none_or(can_precede_paragraph)
            && !(l.bytes().all(|b| b.is_ascii_digit()) && date_start(line))
    });
    let mut on_line: Vec<(usize, &str)> = line_label
        .map(|l| (0, l))
        .into_iter()
        .chain(
            sentence_labels(line)
                .filter(|(_, _, p)| *p)
                .map(|(at, l, _)| (at, l)),
        )
        .chain(
            recovered
                .iter()
                .filter(|(r, _, _)| *r == idx)
                .map(|(_, at, l)| (*at, *l)),
        )
        .collect();
    on_line.sort_unstable_by_key(|(at, _)| *at);
    on_line.into_iter().map(|(_, l)| l).collect()
}

fn scan_later_page<'a>(
    page: &'a Page,
    recovered: &[(usize, usize, &'a str)],
    current: Option<&str>,
    label: &str,
) -> Option<bool> {
    if front_matter(page) {
        return Some(false);
    }
    let texts: Vec<&str> = page.text.lines().collect();
    let (mut recent, mut anchored, mut in_footnote) = ([None, None], false, false);
    for (idx, line) in texts.iter().copied().enumerate() {
        let prev = idx.checked_sub(1).map(|i| texts[i]);
        if section_reset_line(prev, line) {
            return Some(false);
        }
        in_footnote = in_footnote || (anchored && footnote_at(recent, &texts, idx));
        if in_footnote || footer(line) || reference_footnote(line) {
            continue;
        }
        for later in later_line_labels(prev, line, idx, recovered) {
            recent = [Some(later), recent[0]];
            anchored = true;
            if later == label {
                return Some(true);
            }
            if series_moved_past(current, label, later) {
                return Some(false);
            }
        }
    }
    None
}

/// True when `label` appears on a later page in the same series (before front-matter reset,
/// a deleted-text or appendix heading, or a series change/restart/advance), either at a plain
/// start or recovered. Ignores footnotes, wrapped lines, table rows and bold-reproduced starts.
pub(super) fn appears_later_in_series(
    pages_after: &[Page],
    recovered_after: &[Vec<(usize, usize, &str)>],
    current: Option<&str>,
    label: &str,
) -> bool {
    pages_after
        .iter()
        .zip(recovered_after)
        .find_map(|(page, recovered)| scan_later_page(page, recovered, current, label))
        .unwrap_or(false)
}

/// A later appendix can reuse the number of an inline paragraph. Require one
/// start on this physical page with the same label and opening words.
pub(super) fn confirms_start(reading: &str, label: &str, text: &str) -> bool {
    confirms_opening(reading, label, text, false)
}

pub(super) fn confirms_opening(reading: &str, label: &str, text: &str, allow_split: bool) -> bool {
    let lines: Vec<_> = reading.lines().collect();
    let mut matches = lines
        .iter()
        .enumerate()
        .filter(|(i, line)| label_at(line) == Some(label) && !continuation(&lines, *i));
    let Some((index, line)) = matches.next() else {
        return false;
    };
    if matches.next().is_some() {
        return false;
    }
    // A list introduction can occupy a whole line of fewer than six words.
    // Require the complete labelled line in both readings.
    if label.starts_with("AusCF") && text.ends_with(':') && text == line.trim() {
        return true;
    }
    // Both label parsers have already isolated this exact prefix.
    let start = line.len() - plain_start(line).len() + label.len();
    let words = first_words(&[plain_start(text)], 0, label.len(), RECOVERY_WORDS);
    if words.len() != RECOVERY_WORDS {
        return false;
    }
    if first_words(&lines, index, start, RECOVERY_WORDS) == words {
        return true;
    }
    // Never consume the next line's label or join two numbers. Require the
    // entire opening, including the one split word, on this printed line.
    if !allow_split {
        return false;
    }
    let pieces = first_words(&[line], 0, start, RECOVERY_WORDS + 1);
    if pieces.len() != RECOVERY_WORDS + 1 {
        return false;
    }
    words
        .iter()
        .zip(&pieces)
        .position(|(a, b)| a != b)
        .is_some_and(|i| {
            words[i].chars().all(char::is_alphabetic)
                && words[i].strip_prefix(&pieces[i]) == Some(pieces[i + 1].as_str())
                && words[i + 1..] == pieces[i + 2..]
        })
}
