// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move candidates logic into its own module.

use super::{
    Line, OMISSIONS, Value, deleted_range, follows, footer, hash, heading, introduced_caption,
    json, label_at, parts, plain_start, reference_footnote, same_series, sentence_ends,
    table_label, valid_label, wrapped_reference,
};

/// True when a label that would follow `label` starts inside `text` after a sentence end.
fn label_inside(label: &str, text: &str) -> bool {
    sentence_ends(text)
        .filter_map(|(at, _)| label_at(&text[at..]))
        .any(|inner| follows(label, inner))
}

/// A complete omission has no continuation. The next page can put the
/// introduction to an appendix before its heading in extracted text.
fn complete_omission(label: &str, line: &str) -> bool {
    plain_start(line).strip_prefix(label).is_some_and(|body| {
        OMISSIONS.contains(
            &plain_start(body)
                .trim_end_matches("</u>")
                .trim_end_matches('*'),
        )
    })
}

/// Extraction can mark every row of an illustrative table as a heading. Keep
/// the rows only from repeated currency units through a printed total.
fn amount_table(
    previous: &[Line<'_>],
    rows: &[Line<'_>],
    reasons: &mut Vec<&'static str>,
) -> Option<usize> {
    let units = rows[0].text.strip_prefix("## CU ")?;
    if units.split(' ').any(|unit| unit != "CU") {
        return None;
    }
    let last = previous
        .iter()
        .rposition(|line| !line.skip && !line.text.trim().is_empty())?;
    let lead = previous[last].text;
    if !lead.trim_end_matches('*').ends_with(':') && !introduced_caption(&previous[..last], lead) {
        return None;
    }
    reasons.push("Currency columns follow the introduction. Check the rows and amounts in the printed table.");
    amount_rows(rows)
}

fn amount_rows(rows: &[Line<'_>]) -> Option<usize> {
    let mut has_data = false;
    for (i, line) in rows.iter().enumerate().skip(1) {
        if line.skip || line.page.page != rows[0].page.page {
            return None;
        }
        if line.text.is_empty() {
            continue;
        }
        let (label, amounts) = line.text.strip_prefix("## ")?.split_once(' ')?;
        let cells = amounts.trim_start_matches("<u>").trim_end_matches("</u>");
        if !cells.ends_with(|c: char| c.is_ascii_digit())
            || !cells
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b',' | b' '))
        {
            return None;
        }
        if label == "Total" {
            return has_data.then_some(i + 1);
        }
        has_data = true;
    }
    None
}

/// A deleted range can start above a table and finish in its first row.
fn starts_deleted_table(label: &str, lines: &[Line<'_>]) -> bool {
    let Some(first) = lines[0].text.strip_suffix('–') else {
        return false;
    };
    if !valid_label(first) || !follows(label, first) {
        return false;
    }
    let Some(row) = lines[1..].iter().find(|line| !line.text.trim().is_empty()) else {
        return false;
    };
    let Some((last, marker)) = row
        .text
        .strip_prefix('|')
        .and_then(|s| s.strip_suffix('|'))
        .and_then(|s| s.split_once('|'))
    else {
        return false;
    };
    row.page.page == lines[0].page.page
        && OMISSIONS.contains(&marker)
        && valid_label(last)
        && same_series(first, last)
        && parts(first) < parts(last)
}

fn candidate_end(
    lines: &[Line<'_>],
    label: &str,
    start: usize,
    next: Option<&(usize, &str)>,
    reasons: &mut Vec<&'static str>,
) -> usize {
    let mut end = next.map_or(lines.len(), |(index, _)| *index);
    if complete_omission(label, lines[start].text) {
        end = start + 1;
    }
    if !next.is_some_and(|(i, next_label)| !lines[*i].repeated && follows(label, next_label)) {
        reasons.push("No adjacent numbered paragraph confirms the ending.");
    }
    let section = |i: usize| {
        section_heading(&lines[start..i], &lines[i]) || starts_deleted_table(label, &lines[i..end])
    };
    let mut interior = start + 1..end;
    if let Some(index) = interior.find(|i| !lines[*i].skip && section(*i)) {
        if interior.any(|i| !lines[i].skip && !lines[i].text.trim().is_empty() && !section(i)) {
            reasons.push("A section heading interrupts text before the next paragraph anchor.");
        }
        end = index
            + amount_table(&lines[start..index], &lines[index..end], reasons).unwrap_or_default();
    }
    end
}

/// A complete sentence can introduce a diagram whose branches lose their layout.
fn introduction_warning(text: &str) -> Option<&'static str> {
    if text
        .trim_end_matches('*')
        .trim_end_matches("</u>")
        .ends_with(':')
    {
        return Some(
            "The passage ends with an introduction. Check the page for a list, table or diagram.",
        );
    }
    if !text.contains("flow") && !text.contains("diagram") {
        return None;
    }
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    [
        "following flowchart",
        "following flow chart",
        "following diagram",
        "diagram below",
    ]
    .iter()
    .any(|lead| words.contains(lead))
    .then_some(
        "This passage introduces a diagram. Check the printed layout before following a branch.",
    )
}

/// The candidate `lookup` reports and the text a paragraph search matches, which an
/// oversized candidate keeps although its output withholds it.
pub(super) fn candidate(
    lines: &[Line<'_>],
    label: &str,
    start: usize,
    next: Option<&(usize, &str)>,
) -> (Value, String) {
    let mut reasons = Vec::new();
    let end = candidate_end(lines, label, start, next, &mut reasons);
    let selected = &lines[start..end];
    reasons.extend(span_reasons(selected));
    if selected
        .iter()
        .any(|line| !line.skip && label_inside(label, line.text))
    {
        reasons.push(
            "A following paragraph label appears inside a line of this candidate; read the source page for where it ends.",
        );
    }
    let mut fragments = fragments(selected);
    let mut footnotes: Vec<_> = selected
        .iter()
        .filter(|line| reference_footnote(line.text))
        .map(|line| {
            json!({"pdf_page":line.page.page,"line":line.number,"text":line.text,
            "provenance":line.page.provenance,"needs_review":line.page.needs_review})
        })
        .collect();
    let bytes: usize = fragments
        .iter()
        .chain(&footnotes)
        .map(|f| f["text"].as_str().map_or(0, str::len))
        .sum();
    // Paragraph searches match the joined fragment text.
    let search = fragments
        .iter()
        .filter_map(|fragment| fragment["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    reasons.extend(introduction_warning(&search));
    if bytes > 65_536 {
        reasons.push("The candidate exceeds 64 KiB; read the cited pages for its text.");
        for fragment in fragments.iter_mut().chain(&mut footnotes) {
            fragment["text"] = Value::Null;
        }
    }
    let candidate = json!({"needs_review":!reasons.is_empty(),"review_reasons":reasons,
    "next_paragraph":next.map(|(_, label)| *label),"fragments":fragments,"reference_footnotes":footnotes});
    (candidate, search)
}

/// Amending standards print instructions between excerpts, sometimes on the
/// same page as the last clause of the preceding requirement.
pub(super) fn amendment_instruction(text: &str) -> bool {
    let Some(rest) = text
        .strip_prefix("Paragraph ")
        .or_else(|| text.strip_prefix("Paragraphs "))
    else {
        return false;
    };
    let first = rest
        .split([' ', '(', ',', '–', '-'])
        .next()
        .unwrap_or_default();
    let sentence = rest.split(". ").next().unwrap_or_default();
    valid_label(first)
        && [" is ", " are "].iter().any(|verb| {
            sentence.split_once(verb).is_some_and(|(_, change)| {
                matches!(
                    change.split([' ', '.', ',']).next(),
                    Some("added" | "amended" | "deleted" | "replaced" | "renumbered")
                )
            })
        })
}

/// PDF typography sometimes promotes a wrapped sentence to a heading.
pub(super) fn section_heading(previous: &[Line<'_>], line: &Line<'_>) -> bool {
    let text = line.text;
    let plain = plain_start(text)
        .trim_end_matches("</u>")
        .trim_end_matches('*');
    deleted_range(text).is_some()
        || (amendment_instruction(plain)
            && previous
                .iter()
                .rev()
                .find(|line| !line.skip && !line.text.trim().is_empty())
                .is_some_and(|line| {
                    line.text
                        .trim_end()
                        .ends_with(['.', '…', '>', '*', '|', ']'])
                }))
        || (previous[0].amendment && plain.starts_with("A footnote is added to "))
        || (line.anchor.is_none() && OMISSIONS.contains(&plain) && previous[0].recovered)
        || standalone_heading(previous, line, plain)
}

fn standalone_heading(previous: &[Line<'_>], line: &Line<'_>, plain: &str) -> bool {
    let text = line.text;
    heading(text)
        && !plain.starts_with("(See paragraph")
        && !(line.anchor.is_none()
            && label_at(text).is_some()
            && previous
                .iter()
                .rev()
                .find(|prev| !prev.text.trim().is_empty())
                .is_some_and(|prev| wrapped_reference(prev.text, text)))
        && !introduced_caption(previous, text)
        && !(text.starts_with("##")
            && (plain.starts_with(char::is_lowercase)
                || (plain.ends_with(['.', ',', ';'])
                    && (plain.starts_with("Paragraph ")
                        || plain.starts_with("Paragraphs ")
                        || previous
                            .iter()
                            .rev()
                            .take_while(|l| l.page.page == line.page.page)
                            .any(|l| !l.skip && !l.text.trim().is_empty())))))
}

fn span_reasons(selected: &[Line<'_>]) -> Vec<&'static str> {
    let mut reasons = Vec::new();
    if selected[0].amendment {
        reasons.push("This passage is marked as an extract, an amendment or deleted text. Check the source before relying on it.");
    }
    if selected.first().is_some_and(|line| line.recovered) {
        reasons.push(
            "Extraction lost this label; the second reader places it. Read the source page to confirm.",
        );
    }
    if selected.iter().skip(1).any(|line| {
        heading(line.text)
            && !footer(line.text)
            && (!line.skip
                || ["APPENDIX ", "STANDARD", "BASIS FOR CONCLUSIONS"]
                    .iter()
                    .any(|s| plain_start(line.text).starts_with(s)))
    }) {
        reasons
            .push("Check the continuation across a running caption or a line marked as a heading.");
    }
    if selected.windows(2).any(|pair| {
        pair[0].page.page != pair[1].page.page
            && pair[0].page.page.checked_add(1) != Some(pair[1].page.page)
    }) {
        reasons.push("A physical page is missing within the candidate span.");
    }
    if selected
        .iter()
        .any(|line| !line.skip && (line.page.needs_review || line.page.provenance != "native"))
    {
        reasons.push("The source span includes OCR or a page flagged for review.");
    }
    if includes_table(selected) {
        reasons.push("The candidate includes a table whose layout requires source review.");
    }
    reasons
}

fn includes_table(selected: &[Line<'_>]) -> bool {
    // A row holding only the candidate's own label and text is a paragraph, not a table.
    let own_row = |line: &Line<'_>| {
        table_label(line.text).is_some_and(|(label, alone)| alone && line.anchor == Some(label))
    };
    selected.iter().any(|line| {
        !line.skip
            && !own_row(line)
            && (line.full.trim_start().starts_with('|') || line.text.contains("<table"))
    })
}

pub(super) fn fragments(selected: &[Line<'_>]) -> Vec<Value> {
    let mut fragments = Vec::new();
    let mut chunk = Vec::<&Line<'_>>::new();
    let flush = |chunk: &mut Vec<&Line<'_>>, fragments: &mut Vec<Value>| {
        while chunk.last().is_some_and(|line| line.text.trim().is_empty()) {
            chunk.pop();
        }
        if let (Some(first), Some(last)) = (chunk.first(), chunk.last()) {
            let text = chunk
                .iter()
                .map(|line| line.text)
                .collect::<Vec<_>>()
                .join("\n");
            let mut fragment = json!({"pdf_page":first.page.page,"start_line":first.number,"end_line":last.number,
                "text":text,"page_text_sha256":hash(first.page.text.as_bytes()),
                "provenance":first.page.provenance,"needs_review":first.page.needs_review});
            // Columns are one-based characters, present only when a line is split.
            if first.start > 0 {
                fragment["start_column"] = json!(first.full[..first.start].chars().count() + 1);
            }
            let end = last.start + last.text.len();
            if end < last.full.len() {
                fragment["end_column"] = json!(last.full[..end].chars().count());
            }
            fragments.push(fragment);
        }
        chunk.clear();
    };
    for line in selected {
        if line.skip {
            flush(&mut chunk, &mut fragments);
            continue;
        }
        // A fragment must describe one contiguous slice of the physical page.
        if chunk.last().is_some_and(|previous| {
            previous.page.page != line.page.page
                || line.start != 0
                || previous.start + previous.text.len() != previous.full.len()
        }) {
            flush(&mut chunk, &mut fragments);
        }
        if !chunk.is_empty() || !line.text.trim().is_empty() {
            chunk.push(line);
        }
    }
    flush(&mut chunk, &mut fragments);
    fragments
}
