// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move notes logic into its own module.

use super::{
    Line, RECOVERY_WORDS, UnicodeNormalization, contiguous, date_start, first_words, footer,
    heading, label_at, plain_number, tokens,
};

/// The first cell of a final table row can hold the first line of the
/// paragraph below it. The rest of the row and displaced notes can appear
/// between that cell and the continuation. Require the complete printed
/// paragraph, earlier table text and every word and number in the notes.
pub(super) fn restore_table_tail(lines: &mut [Line<'_>], reading: &str) {
    let Some(i) = lines.iter().rposition(|l| l.text.starts_with('|')) else {
        return;
    };
    let (prior, row) = lines.split_at_mut(i);
    let (first, tail) = row.split_first_mut().unwrap();
    let Some((cell, others)) = first.text[1..].split_once('|') else {
        return;
    };
    let Some(label) = label_at(cell) else { return };
    if first.skip || first.anchor.is_some() || cell.split_whitespace().count() < RECOVERY_WORDS {
        return;
    }
    let Some(at) = table_continuation(prior, tail, reading, cell, label, others) else {
        return;
    };
    first.start += 1;
    first.text = cell;
    first.anchor = Some(label);
    for (j, line) in tail.iter_mut().enumerate() {
        line.skip = j != at;
        line.anchor = None;
    }
}

fn table_continuation(
    prior: &[Line<'_>],
    tail: &[Line<'_>],
    reading: &str,
    cell: &str,
    label: &str,
    others: &str,
) -> Option<usize> {
    let (before, after) = reading.split_once(&format!("\n{label} "))?;
    let mut rows = after.lines();
    if note_words(rows.next()?) != note_words(cell.strip_prefix(label)?)
        || others
            .split('|')
            .any(|s| !s.trim().is_empty() && !contiguous(s, before))
    {
        return None;
    }
    let body = note_words(
        &rows
            .by_ref()
            .take_while(|s| !s.trim().is_empty())
            .collect::<String>(),
    );
    let notes: Vec<_> = rows.take_while(|s| !footer(s)).collect();
    if notes.len() < 2
        || !notes.iter().all(|row| {
            label_at(row).and_then(plain_number).is_some_and(|number| {
                let mark = format!("<sup>{number}</sup>");
                prior.iter().any(|line| line.text.contains(&mark))
            })
        })
    {
        return None;
    }
    table_tail(tail, before, &body, &notes)
}

fn table_tail(tail: &[Line<'_>], before: &str, body: &str, notes: &[&str]) -> Option<usize> {
    let mut continuation = None;
    let mut displaced = Vec::new();
    for (at, line) in tail.iter().enumerate() {
        if line.skip || line.text.trim().is_empty() || heading(line.text) {
            continue;
        }
        if line.anchor.and_then(plain_number).is_some() {
            displaced.extend(tokens(line.text));
        } else if line.text.split_whitespace().count() >= RECOVERY_WORDS
            && note_words(line.text) == body
        {
            if continuation.replace(at).is_some() {
                return None;
            }
        } else if continuation.is_some() || !contiguous(line.text, before) {
            return None;
        }
    }
    let mut printed = tokens(&notes.join(" "));
    printed.sort_unstable();
    displaced.sort_unstable();
    continuation.filter(|_| displaced == printed)
}

pub(super) fn note_words(text: &str) -> String {
    // A Markdown link may repeat its printed URL as the destination.
    let mut cleaned = String::new();
    let mut rest = text;
    while let Some((front, after)) = rest.split_once("](")
        && let Some((target, tail)) = after.split_once(')')
        && target.starts_with("http")
        && front.ends_with(target)
    {
        cleaned.push_str(front);
        rest = tail;
    }
    cleaned.push_str(rest);
    cleaned.nfkc().filter(|c| c.is_alphanumeric()).collect()
}

/// When notes share an extracted line, only their consecutive printed
/// numbers can be absent. Retain dates and numbers within sentences.
fn printed_note<'a>(label: &str, body: &str, rows: impl Iterator<Item = &'a str>) -> String {
    let mut number = label.parse::<u32>().ok();
    let mut note = note_words(body);
    for line in rows {
        let mut text = line;
        if let Some((first, rest)) = line.split_once(' ')
            && let Some(next) = number.and_then(|n| n.checked_add(1))
            && first.parse::<u32>() == Ok(next)
            && !date_start(line)
        {
            number = Some(next);
            text = rest;
        }
        note.push_str(&note_words(text));
    }
    note
}

/// A detached column can carry a number and a few words from the footnote
/// below it. Remove both pieces only when they reproduce the entire note.
pub(super) fn trim_displaced_note(lines: &mut [Line<'_>], reading: &str) {
    let Some(first) = lines.iter().position(|line| line.anchor.is_some()) else {
        return;
    };
    let (marker, tail) = lines[first..].split_first_mut().unwrap();
    let Some((label, part)) = marker.text.split_once(' ') else {
        return;
    };
    if !displaced_marker(label, part, tail) {
        return;
    }
    let Some((_, note)) = reading.rsplit_once(&format!("\n{label} ")) else {
        return;
    };
    let Some(last) = tail
        .iter_mut()
        .rev()
        .find(|line| !line.skip && !line.text.trim().is_empty() && !heading(line.text))
    else {
        return;
    };
    let Some(printed) = long_note(note) else {
        return;
    };
    let part = note_words(part);
    if last.anchor.is_none() && note_words(last.text) + &part == printed {
        last.skip = true;
    } else if last.text.contains(&format!("<sup>{label}</sup>"))
        && let Some((at, _)) = last.text.match_indices(" *").find(|(at, _)| {
            printed
                .strip_prefix(&part)
                .is_some_and(|rest| note_words(&last.text[*at..]) == rest)
        })
    {
        last.text = &last.text[..at];
    } else {
        return;
    }
    marker.skip = true;
    marker.anchor = None;
}

fn displaced_marker(label: &str, part: &str, tail: &[Line<'_>]) -> bool {
    label.len() <= 2
        && label.bytes().all(|c| c.is_ascii_digit())
        && part.split_whitespace().count() <= 2
        && tail.iter().any(|line| line.recovered)
}

fn long_note(note: &str) -> Option<String> {
    let body = note
        .lines()
        .take_while(|line| !footer(line))
        .collect::<String>();
    if body.split_whitespace().count() < RECOVERY_WORDS {
        return None;
    }
    Some(note_words(&body))
}

pub(super) const NOTE_DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

pub(super) fn note_mark(number: &str) -> String {
    number
        .bytes()
        .map(|b| NOTE_DIGITS[usize::from(b - b'0')])
        .collect()
}

/// Without a visible rule, require a number attached to a wrapped sentence,
/// a joined or separately verified note, or a split title and link.
pub(super) fn trim_unruled_note(lines: &mut [Line<'_>], reading: &str) {
    let content =
        |line: &Line<'_>| !line.skip && !line.text.trim().is_empty() && !heading(line.text);
    let Some(index) = lines.iter().rposition(content) else {
        return;
    };
    let (prior, rest) = lines.split_at_mut(index);
    let last = &mut rest[0];
    let rows: Vec<_> = reading.lines().rev().take(6).map(str::trim).collect();
    for (i, row) in rows.iter().enumerate() {
        let Some((number, body)) = note_prefix(row) else {
            continue;
        };
        let tail = rows[..i].iter().rev().take_while(|s| !footer(s)).copied();
        let note = printed_note(number, body, tail);
        if let Some((prefix, text)) = last.text.rsplit_once(&format!(" {number} "))
            && prefix.ends_with(char::is_lowercase)
            && note_words(text) == note
        {
            last.text = prefix;
        } else if last.anchor.is_none()
            && (!body.starts_with(char::is_whitespace) || {
                let mark = note_mark(number);
                prior.iter().any(|line| line.text.contains(&mark))
            })
            && note_words(last.text) == note
        {
            last.skip = true;
        } else if !trim_publisher_note(prior, last, &note) {
            continue;
        }

        break;
    }
}

fn note_prefix(row: &str) -> Option<(&str, &str)> {
    let body = row.trim_start_matches(|c: char| c.is_ascii_digit());
    let number = &row[..row.len() - body.len()];
    if number.is_empty()
        || number.len() > 2
        || date_start(row)
        || !body.trim_start().starts_with(char::is_uppercase)
        || first_words(&[body], 0, 0, RECOVERY_WORDS).len() < RECOVERY_WORDS
    {
        return None;
    }
    Some((number, body))
}

fn trim_publisher_note(prior: &mut [Line<'_>], last: &mut Line<'_>, note: &str) -> bool {
    if last.anchor.is_none()
        && let Some((publisher, _)) = last.text.split_once(", [https://")
        && let Some(title) = prior
            .iter_mut()
            .rev()
            .find(|line| !line.skip && !line.text.trim().is_empty() && !heading(line.text))
        && title.anchor.is_none()
        && title.text.starts_with('*')
        && let Some(link) = note.strip_prefix(&(note_words(publisher) + &note_words(title.text)))
        && (link.is_empty() || link == note_words(&last.text[publisher.len()..]))
    {
        last.skip = true;
        title.skip = true;
        return true;
    }
    false
}

/// Some pages place the last line of a footnote above its opening. Match
/// both pieces against the complete printed note before removing either.
fn trim_reversed_note(lines: &mut [Line<'_>], rows: &[&str], preceding: &str) {
    let Some((label, text)) = rows.first().and_then(|s| s.split_once(' ')) else {
        return;
    };
    if !label.bytes().all(|b| b.is_ascii_digit())
        || text.split_whitespace().count() < RECOVERY_WORDS
    {
        return;
    }
    let Some(i) = lines
        .iter()
        .rposition(|l| !l.skip && !heading(l.text) && !l.text.trim().is_empty())
    else {
        return;
    };
    let (prior, last) = lines.split_at_mut(i);
    let last = &mut last[0];
    let prefix = note_words(last.text);
    let note = printed_note(label, text, rows[1..].iter().copied());
    let Some(rest) = note.strip_prefix(&prefix).filter(|rest| {
        rest.len() >= 12
            && prefix.len() >= 24
            && !preceding.contains(rest)
            && !preceding.contains(&prefix)
    }) else {
        return;
    };
    let mut parts = prior
        .iter_mut()
        .filter(|l| !l.skip && l.anchor.is_none() && note_words(l.text) == rest);
    if let Some(part) = parts.next()
        && parts.next().is_none()
    {
        part.skip = true;
        last.anchor = None;
        last.skip = true;
    }
}

/// The independent reader renders the footnote rule as a long row of spaces.
/// Match a numbered note only at the foot of the page. The other reader may
/// have lost the number or joined it to the paragraph above.
pub(super) fn trim_final_notes(lines: &mut [Line<'_>], reading: &str) {
    trim_displaced_note(lines, reading);
    let mut rows = reading.lines();
    let Some(index) = rows.position(|s| s.len() >= 32 && s.bytes().all(|b| b == b' ')) else {
        trim_unruled_note(lines, reading);
        return;
    };
    let rows: Vec<_> = rows
        .map(str::trim)
        .take_while(|line| !footer(line))
        .collect();
    let preceding = note_words(&reading.lines().take(index).collect::<String>());
    trim_reversed_note(lines, &rows, &preceding);
    trim_ruled_notes(lines, &rows, &preceding);
}

/// The next numbered note may already have been identified on its own line.
/// Compare either the complete first note or the full sequence of notes.
pub(super) fn ruled_note_matches(label: &str, body: &str, rest: &[&str], text: &str) -> bool {
    let complete = printed_note(label, body, rest.iter().copied());
    if text == complete {
        return true;
    }
    let Some(next) = label.parse::<u32>().ok().and_then(|n| n.checked_add(1)) else {
        return false;
    };
    let marker = format!("{next} ");
    let Some(i) = rest
        .iter()
        .position(|s| s.starts_with(&marker) && !date_start(s))
    else {
        return false;
    };
    text == printed_note(label, body, rest[..i].iter().copied())
}

fn trim_ruled_notes(lines: &mut [Line<'_>], rows: &[&str], preceding: &str) {
    let mut tail = lines
        .iter_mut()
        .rev()
        .filter(|line| !line.skip && !line.text.trim().is_empty())
        .skip_while(|line| line.anchor.is_none() && heading(line.text));
    let Some(mut last) = tail.next() else {
        return;
    };
    let mut end = rows.len();
    for (i, row) in rows.iter().enumerate().rev() {
        let Some((label, body)) = row.split_once(' ') else {
            continue;
        };
        if !label.bytes().all(|b| b.is_ascii_digit()) || date_start(row) {
            continue;
        }
        if first_words(&[body], 0, 0, RECOVERY_WORDS).len() != RECOVERY_WORDS {
            continue;
        }
        let same = |text: &str| {
            let raw = note_words(text);
            ruled_note_matches(label, body, &rows[i + 1..end], &raw) && !preceding.contains(&raw)
        };
        let marker = format!(" {label} ");
        if last.anchor.is_none_or(|anchor| anchor == label)
            && same(last.text.strip_prefix(&marker[1..]).unwrap_or(last.text))
        {
            last.anchor = None;
            last.skip = true;
            let Some(previous) = tail.next() else { break };
            last = previous;
        } else if let Some((at, _)) = last
            .text
            .rmatch_indices(&marker)
            .find(|(at, _)| same(&last.text[*at + marker.len()..]))
        {
            last.text = &last.text[..at];
        } else {
            continue;
        }
        end = i;
    }
}
