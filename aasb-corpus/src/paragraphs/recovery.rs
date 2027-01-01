// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move recovery logic into its own module.

use super::{
    NOTE_DIGITS, OMISSIONS, Page, RECOVERY_WORDS, amendment_instruction, column_opening,
    confirms_start, continuation, first_words, follows, footer, front_matter, heading,
    joined_column, label_at, note_mark, note_words, page_labels, page_reading, paragraph_starts,
    parts, plain_start, reference_footnote, same_series, starts_omission, unique_opening,
    valid_label,
};

/// Require every printed number exactly once in the other reading, in order,
/// with a unique opening in the same order. Never move just part of a column.
pub(super) fn displaced_column<'a>(
    texts: &[&'a str],
    reading: &[&str],
) -> Option<Vec<(usize, usize, &'a str)>> {
    let (line, at, labels) = joined_column(texts)?;
    let starts = column_starts(texts, line, at);
    let mut found = Vec::new();
    let mut previous = None;
    for label in labels {
        let mut matches = reading
            .iter()
            .enumerate()
            .filter(|(_, s)| label_at(s) == Some(label));
        let (index, text) = matches.next()?;
        let after = text.find(label)? + label.len();
        // A section number can sit in the same margin. It has an exact,
        // separate title in the extraction rather than a paragraph body.
        if label.bytes().all(|c| c.is_ascii_digit())
            && texts
                .iter()
                .any(|s| s.strip_prefix("# ") == Some(text[after..].trim()))
        {
            if matches.next().is_some() {
                return None;
            }
            continue;
        }
        let pos = unique_opening(texts, &starts, reading, index, after)
            .or_else(|| column_opening(texts, &starts, &text[after..]))?;
        if matches.next().is_some() || previous.is_some_and(|(i, p)| index <= i || pos <= p) {
            return None;
        }
        // The first words may continue the previous page before any new body.
        if previous.is_none() && !valid_first_position(pos, line, at, texts, &reading[..index]) {
            return None;
        }
        found.push((pos.0, pos.1, label));
        previous = Some((index, pos));
    }
    Some(found)
}

fn valid_first_position(
    pos: (usize, usize),
    line: usize,
    at: usize,
    texts: &[&str],
    reading: &[&str],
) -> bool {
    if pos != (line, at) {
        let opening = first_words(texts, line, at, RECOVERY_WORDS);
        if pos < (line, at)
            || !reading
                .iter()
                .any(|s| first_words(&[s], 0, 0, RECOVERY_WORDS) == opening)
        {
            return false;
        }
    }
    true
}

fn column_starts(texts: &[&str], line: usize, at: usize) -> Vec<(usize, usize, Vec<String>)> {
    let mut starts = paragraph_starts(texts);
    starts.push((line, at, first_words(texts, line, at, RECOVERY_WORDS)));
    for (i, text) in texts.iter().enumerate().skip(line) {
        let deleted = text
            .match_indices("] [")
            .filter_map(|(end, _)| starts_omission(&text[end + 2..]).then_some(end + 2));
        let citation = text.match_indices(".) ").map(|(end, _)| end + 3);
        for offset in deleted.chain(citation) {
            starts.push((i, offset, first_words(texts, i, offset, RECOVERY_WORDS)));
        }
    }
    starts
}

/// A detached range like '45– 48 49' supplies no text for either endpoint.
/// It can explain a jump to an independently placed successor.
pub(super) fn omitted_before(line: &str, label: &str) -> bool {
    let Some((first, rest)) = line.trim().split_once("– ") else {
        return false;
    };
    let (last, next) = rest.split_once(' ').unwrap_or((rest, label));
    next == label
        && valid_label(first)
        && same_series(first, last)
        && parts(first) < parts(last)
        && follows(last, label)
}

/// A single omitted paragraph has a marker of its own. Require a paired
/// number in the margin, the next body and an explicit omission in the reading.
fn omitted_number<'a>(
    texts: &[&'a str],
    reading: &[&str],
    line: usize,
    at: usize,
    label: &str,
) -> Option<(usize, usize, &'a str)> {
    let ending = texts[line][..at].strip_suffix(' ')?;
    let marker = OMISSIONS.into_iter().find(|m| ending.ends_with(m))?;
    let (first, _) = texts
        .iter()
        .filter_map(|s| s.split_once(' '))
        .find(|(a, b)| *b == label && valid_label(a) && follows(a, b))?;
    reading
        .iter()
        .any(|s| s.trim().split_once(' ') == Some((first, marker)))
        .then_some((line, ending.len() - marker.len(), first))
}

/// A number in a wrapped reference does not count as a duplicate paragraph opening.
/// The second reading can join a lettered number to the first word.
/// Only split a unique number printed separately in the other margin.
pub(super) fn joined_opening<'a>(line: &str, texts: &[&'a str]) -> Option<&'a str> {
    if !line.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut matching = texts.iter().copied().filter(|s| {
        s.ends_with(|c: char| c.is_ascii_uppercase())
            && line
                .strip_prefix(s)
                .is_some_and(|rest| rest.starts_with(char::is_uppercase))
            && valid_label(s)
    });
    let label = matching.next()?;
    matching.next().is_none().then_some(label)
}

fn reading_labels<'a>(lines: &[&'a str], texts: &[&'a str]) -> Vec<(usize, &'a str)> {
    lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| {
            label_at(line)
                .or_else(|| joined_opening(line, texts))
                .filter(|_| !continuation(lines, i))
                .map(|label| (i, label))
        })
        .collect()
}

/// A table can lose part of its first row to a line above it. Keep that
/// line with the table in extraction order, marked for source review.
pub(super) fn table_start(texts: &[&str], line: usize, at: usize, opening: &str) -> usize {
    if at == 0
        && let Some(cell) = texts[line]
            .strip_prefix('|')
            .and_then(|s| s.split('|').next())
        && cell.split_whitespace().count() >= RECOVERY_WORDS
        && let Some(earlier) = texts[..line].iter().position(|s| !s.trim().is_empty())
        && texts[earlier + 1..line].iter().all(|s| s.trim().is_empty())
        && label_at(texts[earlier]).is_none()
        && !heading(texts[earlier])
        && texts[earlier].split_whitespace().count() >= 3
        && note_words(opening).starts_with(&(note_words(cell) + &note_words(texts[earlier])))
    {
        return earlier;
    }
    line
}

/// Recover a missing margin label or a detached column only where the second reader
/// identifies a unique opening. Each result gives the line index, byte offset and label.
pub(super) fn recovered_labels<'a>(
    page: &'a Page,
    readings: Option<&'a [String]>,
) -> Vec<(usize, usize, &'a str)> {
    let Some(reading) = page_reading(page, readings) else {
        return Vec::new();
    };
    if front_matter(page) {
        return Vec::new();
    }
    let texts: Vec<&str> = page.text.lines().collect();
    let reading_lines: Vec<&str> = reading.lines().collect();
    if let Some(column) = displaced_column(&texts, &reading_lines) {
        return column;
    }
    let present = page_labels(&texts);
    let mut starts = None;
    let labels = reading_labels(&reading_lines, &texts);
    let mut found = Vec::new();
    for &(index, label) in &labels {
        let line = reading_lines[index];
        let after = line.find(label).unwrap_or(0) + label.len();
        if present.contains(label)
            || labels
                .iter()
                .any(|&(i, other)| i != index && other == label)
            || !plain_start(&line[after..])
                .trim_start_matches(['‘', '“'])
                .starts_with(char::is_uppercase)
        {
            continue;
        }
        let starts = starts.get_or_insert_with(|| paragraph_starts(&texts));
        let position = unique_opening(&texts, starts, &reading_lines, index, after).or_else(|| {
            texts
                .iter()
                .any(|s| plain_start(s).trim_end_matches(['*', '_']) == label)
                .then(|| column_opening(&texts, starts, &line[after..]))
                .flatten()
        });
        if let Some((line, at)) = position {
            found.extend(omitted_number(&texts, &reading_lines, line, at, label));
            let line = table_start(&texts, line, at, &reading_lines[index][after..]);
            found.push((line, at, label));
        }
    }
    unambiguous_labels(found)
}

fn unambiguous_labels(mut found: Vec<(usize, usize, &str)>) -> Vec<(usize, usize, &str)> {
    found.sort_unstable();
    found
        .chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
        .filter(|group| group.len() == 1)
        .map(|group| group[0])
        .collect()
}

/// A footer, a reference footnote or a label alone on a line, as in the column of labels
/// that a recovered label replaces.
pub(super) fn not_text(lines: &[&str], index: usize, recovered: &[(usize, usize, &str)]) -> bool {
    let line = lines[index];
    if footer(line) || reference_footnote(line) {
        return true;
    }
    if recovered.is_empty() {
        return false;
    }
    let bare = plain_start(line).trim_end_matches(['*', '_']).trim();
    let placed = |label: &str| recovered.iter().any(|(_, _, l)| *l == label);
    let section = |number: &str| {
        valid_label(number)
            && recovered
                .iter()
                .any(|(_, _, l)| l.strip_prefix(number) == Some(".1"))
    };
    if placed(bare.trim_end_matches("</u>"))
        || line.trim_start().starts_with("<u>") && bare.strip_suffix("</u>").is_some_and(section)
        || (bare.contains("– ") && recovered.iter().any(|(_, _, l)| omitted_before(bare, l)))
        || bare.split_once(' ').is_some_and(|(a, b)| {
            placed(a) && (placed(plain_start(b)) || b.strip_prefix("**").is_some_and(section))
        })
    {
        return true;
    }
    beside_recovered_label(lines, index, bare, recovered)
}

fn beside_recovered_label(
    lines: &[&str],
    index: usize,
    bare: &str,
    recovered: &[(usize, usize, &str)],
) -> bool {
    // When one number in a detached column cannot be placed, do not append
    // that number to the previous page's paragraph.
    let neighbour = |other: &&str| recovered.iter().any(|(_, _, l)| l == other);
    valid_label(bare)
        && (lines[..index]
            .iter()
            .rev()
            .find(|s| !s.trim().is_empty())
            .is_some_and(|s| neighbour(s) && follows(s, bare))
            || lines[index + 1..]
                .iter()
                .find(|s| !s.trim().is_empty())
                .is_some_and(|s| neighbour(s) && follows(bare, s)))
}

pub(super) fn numbered_instruction(next: &str, label: &str) -> bool {
    let Some((number, body)) = next.split_once(' ') else {
        return false;
    };
    number == label
        && number.bytes().all(|b| b.is_ascii_digit())
        && (amendment_instruction(body)
            || body.starts_with("A heading is added ")
            || (body.starts_with("The paragraph references ")
                && body
                    .split(". ")
                    .next()
                    .is_some_and(|s| s.contains(" are amended "))))
}

/// A printed instruction can resume a numbered series after a quotation.
/// Reject note markers and require an adjacent instruction, not just a number.
pub(super) fn resumes_instruction(
    next: &str,
    label: &str,
    reading: Option<&str>,
    lines: &[&str],
) -> bool {
    if !numbered_instruction(next, label) {
        return false;
    }
    let mark = note_mark(label);
    let html = format!("<sup>{label}</sup>");
    let marked = |line: &str| {
        line.contains(&html) || line.split(|c| !NOTE_DIGITS.contains(&c)).any(|n| n == mark)
    };
    lines.split_last().is_some_and(|(line, prior)| {
        line.strip_suffix(next)
            .is_some_and(|prefix| !marked(prefix))
            && !prior.iter().any(|line| marked(line))
    }) && reading.is_some_and(|page| {
        confirms_start(page, label, next)
            && page.lines().any(|line| {
                label_at(line).is_some_and(|other| {
                    numbered_instruction(line, other)
                        && (follows(label, other) || follows(other, label))
                })
            })
    })
}
