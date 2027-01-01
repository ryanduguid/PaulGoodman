// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move page tail logic into its own module.

use super::{
    HashMap, Line, Page, Starts, after_deleted_marker, after_omission, amendment_instruction,
    appears_later_in_series, at_page_foot, before_underline, confirms_opening, confirms_start,
    continuation, deleted_heading, following, follows, footnote_at, front_matter, label_at,
    not_text, numbered_instruction, omitted_before, page_reading, plain_start, recovery_series,
    row_anchor, running_section, same_series, sentence_labels, wrapped_reference,
};

pub(super) struct PageTail<'a, 'b, 'c> {
    pub(super) reading: Option<&'a str>,
    pub(super) deleted: bool,
    pub(super) texts: &'b [&'a str],
    pub(super) recovered: &'b [(usize, usize, &'a str)],
    pub(super) pages_after: &'a [Page],
    pub(super) recovered_after: &'b [Vec<(usize, usize, &'a str)>],
    pub(super) occurrences: &'b HashMap<&'c str, Starts>,
}

impl<'a> PageTail<'a, '_, '_> {
    /// Require both margin numbers in reading order. One detached number
    /// alone could be a footnote, particularly after a gap in numbering.
    pub(super) fn in_column(&self, i: usize) -> bool {
        let (line, _, label) = self.recovered[i];
        let Some(&(_, _, next)) = self.recovered.get(i + 1) else {
            return false;
        };
        let mut margin = self.texts[..line].iter().map(|s| s.trim());
        recovery_series(Some(label), next)
            && margin.any(|s| s == label)
            && margin.any(|s| s == next)
    }

    /// Two independently placed openings may share a line with the
    /// preceding series. Match the same position when splitting and anchoring.
    pub(super) fn opening(
        &self,
        index: usize,
        start: usize,
        current: Option<&str>,
    ) -> Option<(usize, &'a str)> {
        self.recovered
            .iter()
            .enumerate()
            .find_map(|(i, &(line, at, label))| {
                (line == index
                    && at >= start
                    && (recovery_series(current, label)
                        || (at > 0
                            && !label.bytes().all(|b| b.is_ascii_digit())
                            && self.in_column(i))))
                .then_some((at, label))
            })
    }

    /// After a gap, require a numbered amendment, a deletion range or two
    /// independently placed openings with both numbers in the detached margin.
    pub(super) fn starts_series(&self, index: usize, current: Option<&str>) -> bool {
        if self.texts[index].starts_with("# Amendments to AASB ") {
            return true;
        }
        let prior = &self.texts[..index];
        self.recovered
            .iter()
            .enumerate()
            .any(|(i, &(line, at, label))| {
                if line != index || recovery_series(current, label) {
                    return false;
                }
                if prior.iter().any(|s| omitted_before(s, label)) {
                    return true;
                }
                if at != 0 {
                    return false;
                }
                if label.bytes().all(|b| b.is_ascii_digit()) {
                    return amendment_instruction(self.texts[index]);
                }
                self.in_column(i)
            })
    }

    pub(super) fn body_start(&self, index: usize) -> usize {
        let full = self.texts[index];
        if let Some(rest) = full
            .strip_prefix("... ")
            .or_else(|| full.strip_prefix("… "))
            && let Some(label) = label_at(rest)
            && self
                .reading
                .is_some_and(|page| confirms_start(page, label, rest))
        {
            return full.len() - rest.len();
        }
        if let [(first, _, _), .., (_, _, last)] = self.recovered
            && *first >= index
            && label_at(full) == Some(last)
            && let Some((_, body)) = plain_start(full).split_once(char::is_whitespace)
        {
            return full.len() - body.trim_start().len();
        }
        if let Some(tail) = after_omission(full)
            && let Some((_, at, label)) = self.recovered.iter().find(|(line, _, _)| *line == index)
            && *at == full.len() - tail.trim_start().len()
            && self.texts[..index].iter().any(|s| omitted_before(s, label))
        {
            return *at;
        }
        0
    }

    pub(super) fn restored(
        &self,
        index: usize,
        start: usize,
        anchored: bool,
        cur: Option<&str>,
    ) -> Option<&'a str> {
        let (at, label) = self.opening(index, start, cur)?;
        (at == start).then_some(label).filter(|label| {
            !(at_page_foot(anchored, self.texts, index, start, label)
                && appears_later_in_series(self.pages_after, self.recovered_after, cur, label))
        })
    }

    pub(super) fn split_at(
        &self,
        rest: &str,
        index: usize,
        start: usize,
        cur: Option<&str>,
    ) -> Option<usize> {
        // A quotation may jump to another label or return to the amendment.
        // A number immediately after a superscript can instead be a footnote.
        let quoted = self.deleted
            || self.texts[index].starts_with("… ")
            || self.texts[index].starts_with("... ");
        let excerpt = self
            .reading
            .filter(|_| quoted || rest.contains(".</u> "))
            .and_then(|page| {
                sentence_labels(rest).find_map(|(at, label, plain)| {
                    let next = &rest[at..];
                    let instruction = rest[..at].ends_with("</u> ")
                        && matches!(
                            next.split_whitespace().nth(1),
                            Some("Paragraph" | "Paragraphs" | "Footnote" | "Footnotes")
                        );
                    ((quoted && plain || instruction) && confirms_start(page, label, next))
                        .then_some(at)
                })
            });
        after_deleted_marker(rest)
            .or_else(|| {
                following(
                    rest,
                    cur?,
                    self.occurrences,
                    self.reading,
                    &self.texts[..=index],
                )
            })
            .into_iter()
            .chain(excerpt)
            .chain(
                self.opening(index, start + 1, cur)
                    .map(|(at, _)| at - start),
            )
            .min()
    }
}

/// Different amendments on a page can quote the same label. Use the
/// instruction number and the new opening together to distinguish them.
fn confirms_insertion(reading: &str, previous: &str, label: &str, text: &str) -> bool {
    if !previous.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let prefix = format!("{previous} Paragraph {label} is added ");
    let mut entries = reading
        .lines()
        .zip(reading.lines().skip(1))
        .filter(|(intro, _)| {
            intro.trim_start().starts_with(&prefix) && intro.trim_end().ends_with(" as follows:")
        });
    let Some((_, opening)) = entries.next() else {
        return false;
    };
    entries.next().is_none() && confirms_start(opening, label, text)
}

/// An underlined insertion may belong to an amendment instruction. Split it
/// out only in sequence or when the other reading confirms its opening.
pub(super) fn printed_label<'a>(
    text: &'a str,
    previous: Option<&str>,
    reading: Option<&str>,
) -> Option<&'a str> {
    let label = label_at(text)?;
    (!before_underline(text).starts_with("<u>")
        || previous.is_some_and(|prev| follows(prev, label))
        || reading.is_some_and(|page| {
            confirms_opening(page, label, text, true)
                || previous.is_some_and(|prev| confirms_insertion(page, prev, label, text))
        }))
    .then_some(label)
}

/// A reference can end one page with a range dash and resume on the next.
fn continues_range(lines: &[Line<'_>], page: u32, text: &str, label: &str) -> bool {
    lines
        .iter()
        .rev()
        .find(|line| !line.skip && !line.text.trim().is_empty())
        .is_some_and(|prev| {
            let preceding = prev.text.trim_end().trim_end_matches("</u>").trim_end();
            prev.page.page.checked_add(1) == Some(page)
                && preceding
                    .strip_suffix('–')
                    .and_then(|s| s.split_whitespace().next_back())
                    .is_some_and(|from| same_series(from, label))
                && wrapped_reference(preceding, text)
        })
}

fn append_line_parts<'a>(
    page: &'a Page,
    index: usize,
    skip: bool,
    tail: &PageTail<'a, '_, '_>,
    anchored_here: &mut bool,
    recent: &mut [Option<&'a str>; 2],
    lines: &mut Vec<Line<'a>>,
) {
    let full = tail.texts[index];
    let mut start = tail.body_start(index);
    loop {
        let rest = &full[start..];
        let restored = (!skip)
            .then(|| tail.restored(index, start, *anchored_here, recent[0]))
            .flatten();
        // Table rows can split on recovered labels, whilst a row's own label is at start == 0.
        let row = row_anchor(full, recent[0], tail.occurrences).filter(|_| !skip && start == 0);
        let printed = printed_label(rest, recent[0], tail.reading)
            .filter(|_| !skip && (start != 0 || !continuation(tail.texts, index)))
            .filter(|label| {
                *anchored_here || start != 0 || !continues_range(lines, page.page, rest, label)
            });
        if let Some(label) = printed.or(row).or(restored) {
            *recent = [Some(label), recent[0]];
            *anchored_here = true;
        }
        let split = (!skip)
            .then(|| tail.split_at(rest, index, start, recent[0]))
            .flatten();
        let end = split.map_or(full.len(), |split| full[..start + split].trim_end().len());
        let text = &full[start..end];
        let anchor = row.or_else(|| printed.and_then(|_| label_at(text)));
        lines.push(Line {
            page,
            number: index + 1,
            full,
            start,
            text,
            skip,
            anchor: anchor.or(restored),
            recovered: anchor.is_none() && restored.is_some(),
            amendment: is_amendment(full, start, text, anchor, tail.deleted),
            repeated: repeats_label(start, anchor, tail.occurrences),
        });
        let Some(split) = split else { break };
        start += split;
    }
}

fn is_amendment(full: &str, start: usize, text: &str, anchor: Option<&str>, deleted: bool) -> bool {
    deleted
        || text.starts_with("<s>")
        || (start > 0 && anchor.is_some_and(|label| numbered_instruction(text, label)))
        || matches!(&full[..start], "... " | "… ")
}

fn repeats_label(start: usize, anchor: Option<&str>, occurrences: &HashMap<&str, Starts>) -> bool {
    start > 0
        && anchor
            .and_then(|l| occurrences.get(l))
            .is_some_and(|(plain, rows, marked)| plain + rows + marked > 1)
}

fn append_page_lines<'a>(
    page_idx: usize,
    pages: &'a [Page],
    all_recovered: &[Vec<(usize, usize, &'a str)>],
    readings: Option<&'a [String]>,
    occurrences: &HashMap<&str, Starts>,
    recent: &mut [Option<&'a str>; 2],
    lines: &mut Vec<Line<'a>>,
) {
    let page = &pages[page_idx];
    let skip_page = front_matter(page);
    let texts: Vec<&str> = page.text.lines().collect();
    let tail = PageTail {
        reading: page_reading(page, readings),
        deleted: texts.iter().any(|s| {
            (s.contains("Deleted ") || s.contains("DELETED "))
                && deleted_heading(&plain_start(s).trim_end_matches('*').to_ascii_lowercase())
        }),
        texts: &texts,
        recovered: &all_recovered[page_idx],
        pages_after: &pages[page_idx + 1..],
        recovered_after: &all_recovered[page_idx + 1..],
        occurrences,
    };
    // Successive lettered examples restart their numbering. Require the two
    // leading labels in the second reading and a section heading above them.
    if let [(first, 0, "1"), (_, _, "2"), ..] = tail.recovered
        && texts[..*first].iter().any(|line| {
            line.strip_prefix("# ")
                .and_then(|s| s.split_once(' '))
                .is_some_and(|(letter, _)| {
                    letter.len() == 1 && letter.as_bytes()[0].is_ascii_uppercase()
                })
        })
    {
        *recent = [None, None];
    }
    let (mut anchored_here, mut in_footnote) = (false, false);
    for index in 0..texts.len() {
        in_footnote =
            in_footnote || (!skip_page && anchored_here && footnote_at(*recent, &texts, index));
        let skip = skip_page
            || in_footnote
            || not_text(&texts, index, tail.recovered)
            || running_section(&texts, index, pages.get(page_idx + 1));
        if !skip && tail.starts_series(index, recent[0]) {
            *recent = [None, None];
        }
        append_line_parts(page, index, skip, &tail, &mut anchored_here, recent, lines);
    }
}

pub(super) fn lines_with<'a>(
    pages: &'a [Page],
    occurrences: &HashMap<&str, Starts>,
    all_recovered: &[Vec<(usize, usize, &'a str)>],
    readings: Option<&'a [String]>,
) -> Vec<Line<'a>> {
    let mut lines = Vec::new();
    // The last two anchored labels, the current one first.
    let mut recent: [Option<&str>; 2] = [None, None];
    for page_idx in 0..pages.len() {
        append_page_lines(
            page_idx,
            pages,
            all_recovered,
            readings,
            occurrences,
            &mut recent,
            &mut lines,
        );
    }
    lines
}
