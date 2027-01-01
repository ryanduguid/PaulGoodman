// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move labels logic into its own module.

use super::{
    HashMap, HashSet, Line, OMISSIONS, Page, follows, footer, heading, label_at, lines_with,
    numbered_instruction, page_reading, parts, plain_start, recovered_labels, restore_table_tail,
    same_series, trim_confirmed_headings, trim_final_notes, valid_label,
};

pub(super) fn after_omission(text: &str) -> Option<&str> {
    OMISSIONS
        .iter()
        .find_map(|marker| text.strip_prefix(marker))
}

pub(super) fn starts_omission(text: &str) -> bool {
    text.starts_with("[Deleted") || after_omission(text).is_some()
}

/// A deleted range ends the previous paragraph without creating an entry for
/// either endpoint. Only a numbered successor may share the line.
pub(super) fn deleted_range(line: &str) -> Option<(&str, &str)> {
    let (first, rest) = line.split_once('–')?;
    if !valid_label(first) {
        return None;
    }
    let (last, marker) = rest.trim_start().split_once(char::is_whitespace)?;
    if !valid_label(last) || !same_series(first, last) || parts(first)? >= parts(last)? {
        return None;
    }
    let tail = after_omission(marker)?.trim_start();
    (tail.is_empty() || label_at(tail).is_some_and(|label| follows(last, label)))
        .then_some((first, tail))
}

/// Splits `C1 [Deleted by the AASB] AusC1.1 ...` after the marker when a label follows.
pub(super) fn after_deleted_marker(line: &str) -> Option<usize> {
    if let Some((_, tail)) = deleted_range(line) {
        return (!tail.is_empty()).then_some(line.len() - tail.len());
    }
    let label = label_at(line)?;
    let after_label = line.find(label)? + label.len();
    let body = plain_start(&line[after_label..]);
    if !starts_omission(body) {
        return None;
    }
    let next = body.split_once(']')?.1.trim_start();
    (label_at(next).is_some()
        || deleted_range(next).is_some_and(|(first, _)| follows(label, first)))
    .then_some(line.len() - next.len())
}

/// Copyright notice pages number their clauses like paragraphs; contents pages list labels.
pub(super) fn front_matter(page: &Page) -> bool {
    page.text.lines().any(|line| {
        let plain = plain_start(line).trim_end_matches(['*', '_']).trim();
        plain == "CONTENTS"
            || (footer(line) && plain.contains("CONTENTS"))
            || (plain.trim_end_matches('|').ends_with("COMPILATION DETAILS")
                && footer(line.trim_matches('|')))
            || plain == "COPYRIGHT"
            || (plain.starts_with("AASB ") && plain.ends_with("COPYRIGHT"))
    })
}

/// The leading number of a label without a letter prefix, such as 13 for `13A` or `Aus13.1`.
pub(super) fn plain_number(label: &str) -> Option<u32> {
    parts(label)
        .filter(|(prefix, _)| prefix.is_empty())
        .map(|(_, numbers)| numbers[0].0)
}

/// A numbered footnote at the foot of a page: a bare number that follows neither of the last
/// two anchored labels and is below any plain number among them, after body text on the page
/// rather than a heading. After it the page holds only wrapped text, higher footnotes, footers
/// and running headers. Its line and any wrapped lines after it are not paragraph text.
pub(super) fn footnote_at(recent: [Option<&str>; 2], lines: &[&str], index: usize) -> bool {
    let (Some(label), [Some(_), _]) = (label_at(lines[index]), recent) else {
        return false;
    };
    if introduced_paragraph(lines, index, label) {
        return false;
    }
    if amendment_label(lines, index, label) {
        return false;
    }
    let footnote = |label: &str| {
        label.bytes().all(|b| b.is_ascii_digit())
            && recent.iter().flatten().all(|anchored| {
                !follows(anchored, label)
                    && plain_number(anchored)
                        .is_none_or(|number| plain_number(label) < Some(number))
            })
    };
    let running =
        |line: &str| footer(line) || (heading(line) && plain_start(line).starts_with("AASB "));
    footnote(label)
        && lines[..index]
            .iter()
            .rev()
            .find(|line| !line.trim().is_empty() && !running(line))
            .is_some_and(|line| !heading(line))
        && lines[index + 1..].iter().all(|line| {
            // An underlined label is a paragraph an amending standard inserts.
            running(line)
                || (!heading(line)
                    && label_at(line).is_none_or(|later| {
                        footnote(later) && plain_number(later) > plain_number(label)
                    }))
        })
}

fn amendment_label(lines: &[&str], index: usize, label: &str) -> bool {
    // Several quoted clauses can separate consecutive amending paragraphs.
    let instruction = plain_start(lines[index]);
    (instruction
        .strip_prefix(label)
        .is_some_and(|body| body.starts_with(" Appendix ") && body.contains(" is added"))
        || (numbered_instruction(instruction, label) && instruction.ends_with(':')))
        && lines[..index]
            .iter()
            .filter_map(|s| label_at(s))
            .any(|earlier| follows(earlier, label))
}

fn introduced_paragraph(lines: &[&str], index: usize, label: &str) -> bool {
    // A numbered instruction can introduce an extract whose numbering
    // restarts at a lower value, including at the foot of a page.
    lines[..index]
        .iter()
        .rev()
        .find(|s| !s.trim().is_empty())
        .filter(|intro| intro.ends_with("as follows:"))
        .and_then(|intro| intro.split_once(char::is_whitespace))
        .and_then(|(_, text)| {
            text.strip_prefix("Paragraphs ")
                .or_else(|| text.strip_prefix("Paragraph "))
        })
        .and_then(|labels| labels.strip_prefix(label))
        .is_some_and(|rest| rest.starts_with([' ', ',', '–']))
}

/// Byte offsets after each sentence end in `text`, and whether it is a plain `. `. Otherwise a
/// footnote marker or closing bold sits between the full stop and the space, as extraction
/// gives `entity.¹** 2 This` and `risks.** 6 To`.
pub(super) fn sentence_ends(text: &str) -> impl Iterator<Item = (usize, bool)> {
    text.match_indices('.').filter_map(move |(at, _)| {
        let rest =
            text[at + 1..].trim_start_matches(['¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹', '⁰']);
        let rest = rest
            .strip_prefix("**")
            .or_else(|| rest.strip_prefix("</u>"))
            .unwrap_or(rest);
        let plain = text.len() - rest.len() == at + 1;
        rest.strip_prefix(' ')
            .map(|after| (text.len() - after.len(), plain))
    })
}

pub(super) type SentenceLabel<'a> = (usize, &'a str, bool);

/// Labels that start a sentence inside `text`, outside tables, with their byte offsets and
/// whether a plain `. ` ends the sentence before them. A label followed by lower case is a
/// cross-reference.
pub(super) fn sentence_labels(text: &str) -> impl Iterator<Item = SentenceLabel<'_>> {
    let table = text.trim_start().starts_with('|') || text.contains("<table");
    sentence_ends(text)
        .filter(move |_| !table)
        .filter_map(move |(at, plain)| {
            let label = label_at(&text[at..])?;
            let body = plain_start(&text[at..]);
            let after = plain_start(&body[body.find(char::is_whitespace)?..]);
            (!after.starts_with("Compilation date:")
                && (after.starts_with(char::is_uppercase) || starts_omission(after)))
            .then_some((at, label, plain))
        })
}

/// A label alone in the first cell of a table row with text in the next cell, as extraction
/// gives `|4|Climate-related ...|||` for a paragraph laid out beside a table. Also returns
/// whether every later cell is empty, so the row holds nothing but the paragraph.
pub(super) fn table_label(line: &str) -> Option<(&str, bool)> {
    let mut cells = line.trim().strip_prefix('|')?.split('|');
    let label = plain_start(cells.next()?)
        .trim_end()
        .trim_end_matches(['*', '_']);
    let body = plain_start(cells.next()?);
    (valid_label(label) && (body.starts_with(char::is_uppercase) || starts_omission(body)))
        .then(|| (label, cells.all(|cell| cell.trim().is_empty())))
}

/// A table row's label, which anchors only when it follows the current label and starts no
/// line, sentence or other row in the PDF.
pub(super) fn row_anchor<'a>(
    line: &'a str,
    current: Option<&str>,
    occurrences: &HashMap<&str, Starts>,
) -> Option<&'a str> {
    table_label(line).map(|(label, _)| label).filter(|label| {
        current.is_some_and(|current| follows(current, label))
            && occurrences.get(label) == Some(&(0, 1, 0))
    })
}

/// How often a label starts a line or a sentence after a plain `. `, how often a table row,
/// and how often a sentence after a footnote marker or closing bold.
pub(super) type Starts = (usize, usize, usize);

/// How often each label starts a line, a sentence or a table row in the PDF, outside front
/// matter and the `skipped` lines (page and line numbers).
fn label_starts<'a>(
    pages: &'a [Page],
    skipped: &HashSet<(u32, usize)>,
) -> HashMap<&'a str, Starts> {
    let mut occurrences = HashMap::new();
    for page in pages.iter().filter(|page| !front_matter(page)) {
        for (index, line) in page.text.lines().enumerate() {
            if skipped.contains(&(page.page, index + 1)) {
                continue;
            }
            // A row does not count against a label inside a line: a Basis for Conclusions
            // table can list paragraphs that the main text holds mid-line.
            for (label, plain) in label_at(line)
                .map(|label| (label, true))
                .into_iter()
                .chain(sentence_labels(line).map(|(_, label, plain)| (label, plain)))
            {
                let starts = occurrences.entry(label).or_insert((0, 0, 0));
                if plain {
                    starts.0 += 1;
                } else {
                    starts.2 += 1;
                }
            }
            if let Some((label, _)) = table_label(line) {
                occurrences.entry(label).or_insert((0, 0, 0)).1 += 1;
            }
        }
    }
    occurrences
}

/// An explicit deletion may also occur in a later reproduction. Other inline labels
/// must be unique at a line start or a sentence start in the PDF. Lines that a
/// first reading skips, such as page-foot footnotes, do not count. A label after a footnote
/// marker or closing bold also needs no other start or row, and does not count against a
/// label after a plain `. `: reproduced text can repeat a main-text label after bold.
pub(super) fn page_lines<'a>(pages: &'a [Page], readings: Option<&'a [String]>) -> Vec<Line<'a>> {
    // The two passes differ only in the occurrence counts.
    let recovered: Vec<_> = pages
        .iter()
        .map(|page| recovered_labels(page, readings))
        .collect();
    let first = lines_with(
        pages,
        &label_starts(pages, &HashSet::new()),
        &recovered,
        readings,
    );
    let skipped = first
        .iter()
        .filter(|line| line.skip)
        .map(|line| (line.page.page, line.number))
        .collect();
    let mut lines = lines_with(pages, &label_starts(pages, &skipped), &recovered, readings);
    for page in lines.chunk_by_mut(|a, b| a.page.page == b.page.page) {
        if let Some(reading) = page_reading(page[0].page, readings) {
            restore_table_tail(page, reading);
            trim_final_notes(page, reading);
        }
    }
    trim_confirmed_headings(&mut lines, readings);
    lines
}
