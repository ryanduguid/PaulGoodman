// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move openings logic into its own module.

use super::{
    HashSet, OMISSIONS, Page, UnicodeNormalization, before_underline, follows, footer, heading,
    label_at, marked_title, parts, plain_start, reference_footnote, sentence_ends, sentence_labels,
    starts_omission, table_label, valid_label,
};

/// How many of a paragraph's first words must match to place a recovered label.
pub(super) const RECOVERY_WORDS: usize = 6;

fn opening_chars<'a>(
    lines: &'a [&str],
    index: usize,
    at: usize,
) -> impl Iterator<Item = char> + 'a {
    let rest = std::iter::once(&lines[index][at..]).chain(lines[index + 1..].iter().copied());
    rest.flat_map(|line| {
        line.split("</u>")
            .flat_map(|part| part.split("<u>"))
            .flat_map(str::chars)
            .nfkc()
            .chain([' '])
    })
}

/// Compare the same number of normalised characters even if a word was split.
fn matches_opening(lines: &[&str], index: usize, at: usize, prefix: &str) -> bool {
    let mut chars = opening_chars(lines, index, at).filter(|c| c.is_alphanumeric());
    prefix.chars().all(|c| chars.next() == Some(c))
}

/// Read a bounded number of words from a byte offset, continuing across line breaks.
pub(super) fn first_words(lines: &[&str], index: usize, at: usize, count: usize) -> Vec<String> {
    let mut words = Vec::with_capacity(count);
    if count == 0 {
        return words;
    }
    let mut word = String::new();
    for c in opening_chars(lines, index, at) {
        if c.is_alphanumeric() {
            word.push(c);
        } else if !word.is_empty() {
            words.push(std::mem::take(&mut word));
            if words.len() == count {
                break;
            }
        }
    }
    words
}

/// A wrapped citation can leave a number at the start of a new line.
/// Keep 'paragraphs 5.2–' and '5.4 apply' in the same body.
pub(super) fn wrapped_reference(previous: &str, text: &str) -> bool {
    let Some((_, body)) = plain_start(text).split_once(char::is_whitespace) else {
        return false;
    };
    if !plain_start(body).starts_with(char::is_lowercase) && !body.starts_with("(see paragraph ") {
        return false;
    }
    let previous = previous
        .trim_end_matches("</u>")
        .trim_end_matches(['*', '_']);
    let mut words = previous.split_whitespace().rev();
    let Some(last) = words.next() else {
        return false;
    };
    let paragraph = |s: &str| {
        let term = plain_start(s);
        term.eq_ignore_ascii_case("paragraph") || term.eq_ignore_ascii_case("paragraphs")
    };
    if paragraph(last) || (last == "NZ" && words.next().is_some_and(paragraph)) {
        return true;
    }
    let number = if matches!(last, "and" | "or" | "to") {
        words.next().unwrap_or_default()
    } else if let Some(start) = last.strip_suffix(['–', ',']) {
        start.rsplit('–').next().unwrap_or_default()
    } else {
        return false;
    };
    (valid_label(number) && words.any(paragraph))
        || number.strip_prefix("paragraphs").is_some_and(valid_label)
}

pub(super) fn continuation(lines: &[&str], index: usize) -> bool {
    // A numbered title can be followed by its first subparagraph, with
    // an optional subtitle between them. Keep explicit omission markers.
    let text = lines[index];
    if text.starts_with("##")
        && before_underline(text).starts_with("<u>")
        && let Some((number, body)) = plain_start(text).split_once(char::is_whitespace)
        && valid_label(number)
        && !starts_omission(body.trim_start())
        && !body.trim_end_matches("</u>").ends_with(['.', ':'])
        && lines[index + 1..]
            .iter()
            .find(|s| !s.trim().is_empty() && !s.starts_with("### "))
            .and_then(|s| label_at(s))
            .is_some_and(|next| next.strip_prefix(number) == Some(".1"))
    {
        return true;
    }
    lines[..index]
        .iter()
        .rev()
        .find(|s| !s.trim().is_empty())
        .is_some_and(|prev| wrapped_reference(prev, lines[index]))
}

/// Every label that starts a line, a sentence or a table row in `lines`.
pub(super) fn page_labels<'a>(lines: &[&'a str]) -> HashSet<&'a str> {
    lines
        .iter()
        .enumerate()
        .flat_map(|(index, line)| {
            label_at(line)
                .filter(|label| !paired_numbers(line, label) && !continuation(lines, index))
                .into_iter()
                .chain(sentence_labels(line).map(|(_, label, _)| label))
                .chain(table_label(line).map(|(label, _)| label))
        })
        .collect()
}

fn paired_numbers(line: &str, label: &str) -> bool {
    plain_start(line).split_once(' ').is_some_and(|(_, other)| {
        let other = plain_start(other).trim_end_matches('*');
        valid_label(other) && (follows(label, other) || other.strip_prefix("AusCF") == Some(label))
    })
}

/// True when `later` can continue a series during second-reader recovery: within two
/// leading numbers in `current`'s series, or the first paragraph of a new prefixed series
/// (such as `B1` after `105`, or `C1` after `B31`).
pub(super) fn recovery_series(current: Option<&str>, later: &str) -> bool {
    let Some(current) = current else {
        return true;
    };
    let (Some((p1, n1)), Some((p2, n2))) = (parts(current), parts(later)) else {
        return false;
    };
    if later.strip_prefix("AusCF") == Some(current)
        || current
            .strip_prefix("AusCF")
            .is_some_and(|parent| follows(parent, later))
    {
        return true;
    }
    if p1 == p2 {
        // An insertion can sit within a lettered sequence (C20B, C20BA
        // to C20BC, C20C) as well as after its end (39Z, 39AA).
        (n2 > n1 && n2[0].0.saturating_sub(n1[0].0) <= 2)
            || current
                .strip_suffix(|c: char| c.is_ascii_uppercase())
                .is_some_and(|parent| {
                    parent.ends_with(|c: char| c.is_ascii_uppercase()) && follows(parent, later)
                })
    } else {
        !p2.is_empty() && n2 == [(1, 0)]
    }
}

/// Where unlabelled paragraph text can start on a page: a line start after a block or sentence
/// end, after a sentence end inside a line, or after closing bold, with no label there.
pub(super) fn can_precede_paragraph(prev: &str) -> bool {
    let prev = prev.trim_end().trim_end_matches("</u>");
    let end =
        prev.trim_end_matches(|c: char| c.is_whitespace() || "*_\"”'’)]¹²³⁴⁵⁶⁷⁸⁹⁰".contains(c));
    prev.trim().is_empty()
        || footer(prev)
        || reference_footnote(prev)
        || heading(prev)
        || marked_title(prev)
        || valid_label(plain_start(prev).trim_end_matches(['*', '_']).trim())
        || label_at(prev).is_some_and(|label| paired_numbers(prev, label))
        || end.ends_with(['.', '!', '?', ':'])
}

pub(super) fn paragraph_starts(lines: &[&str]) -> Vec<(usize, usize, Vec<String>)> {
    let mut starts = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if footer(line) || reference_footnote(line) {
            continue;
        }
        let emphasis = line.match_indices("* ").map(|(at, _)| at + 2);
        let line_start = (index == 0 || can_precede_paragraph(lines[index - 1])).then_some(0);
        let offsets: std::collections::BTreeSet<usize> = line_start
            .into_iter()
            .chain(sentence_ends(line).map(|(at, _)| at))
            .chain(emphasis)
            .chain(
                line.match_indices(".” ")
                    .map(|(at, marker)| at + marker.len()),
            )
            .chain(line.match_indices("] ").filter_map(|(at, _)| {
                OMISSIONS
                    .iter()
                    .any(|marker| line[..=at].ends_with(marker))
                    .then_some(at + 2)
            }))
            .collect();
        for at in offsets {
            if !line[at..].trim().is_empty() && label_at(&line[at..]).is_none() {
                starts.push((index, at, first_words(lines, index, at, RECOVERY_WORDS)));
            }
        }
    }
    starts
}

/// A repeated citation may occupy the entire short prefix. Require a unique
/// longer opening in that case, never a first-match tie break.
pub(super) fn unique_opening(
    texts: &[&str],
    starts: &[(usize, usize, Vec<String>)],
    reading: &[&str],
    index: usize,
    after: usize,
) -> Option<(usize, usize)> {
    let words = first_words(reading, index, after, RECOVERY_WORDS);
    if words.len() < RECOVERY_WORDS {
        return None;
    }
    let detached = || {
        let label = reading[index][..after].trim();
        valid_label(label) && texts.contains(&label)
    };
    if let Some((line, at, _)) = starts.iter().find(|(_, _, start)| *start == words) {
        let prefix = words.concat();
        if !starts.iter().any(|(other, offset, _)| {
            (other, offset) != (line, at) && matches_opening(texts, *other, *offset, &prefix)
        }) {
            return Some((*line, *at));
        }
    } else if !detached() {
        return None;
    }
    let rest = &reading[index..];
    let limit = rest[1..]
        .iter()
        .position(|s| label_at(s).is_some())
        .map_or(rest.len(), |next| next + 1);
    for count in [2 * RECOVERY_WORDS, 4 * RECOVERY_WORDS, 8 * RECOVERY_WORDS] {
        let long = first_words(&rest[..limit], 0, after, count);
        if long.len() != count {
            return None;
        }
        // Compare the longer prefix without spaces. Require a unique match.
        let prefix = long.concat();
        let mut exact = starts
            .iter()
            .filter(|(line, at, _)| matches_opening(texts, *line, *at, &prefix));
        let (line, at, start) = exact.next()?;
        if exact.next().is_none() {
            // A split in the winning opening needs its own detached label.
            return (*start == words || detached()).then_some((*line, *at));
        }
    }
    None
}

pub(super) fn page_reading<'a>(page: &Page, readings: Option<&'a [String]>) -> Option<&'a str> {
    readings?
        .get((page.page as usize).checked_sub(1)?)
        .map(String::as_str)
}

/// A column of numbers may end on the same line as the first body. Headings
/// can interrupt the column and a local insertion can share a line with its parent.
pub(super) fn joined_column<'a>(texts: &[&'a str]) -> Option<(usize, usize, Vec<&'a str>)> {
    let mut labels = Vec::new();
    for (index, line) in texts.iter().enumerate() {
        let bare = plain_start(line).trim_end_matches(['*', '_']).trim();
        if valid_label(bare) {
            labels.push(bare);
        } else if let Some((parent, local)) = bare.split_once(' ')
            && valid_label(parent)
            && paired_numbers(bare, parent)
        {
            labels.extend([parent, plain_start(local).trim_end_matches('*')]);
        } else if !bare.is_empty() && !heading(line) && !bare.ends_with("</u>") {
            if let Some(last) = label_at(line)
                && let Some(previous) = labels.last()
                && follows(previous, last)
            {
                labels.push(last);
                let (_, body) = plain_start(line).split_once(char::is_whitespace)?;
                return Some((index, line.len() - body.trim_start().len(), labels));
            }
            labels.clear();
        }
    }
    None
}

/// The other reader sometimes inserts a space inside a word. For a complete
/// column only, accept a unique longer prefix ignoring these spaces.
pub(super) fn column_opening(
    texts: &[&str],
    starts: &[(usize, usize, Vec<String>)],
    body: &str,
) -> Option<(usize, usize)> {
    let words = first_words(&[body], 0, 0, 12);
    let prefix: String = words.concat().chars().take(48).collect();
    if words.len() < RECOVERY_WORDS || prefix.chars().count() < 32 {
        return None;
    }
    let mut matches = starts
        .iter()
        .filter(|(line, at, _)| matches_opening(texts, *line, *at, &prefix));
    let (line, at, _) = matches.next()?;
    matches.next().is_none().then_some((*line, *at))
}
