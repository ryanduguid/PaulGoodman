// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move headings logic into its own module.

use super::{
    Line, RECOVERY_WORDS, first_words, follows, heading, label_at, note_words, page_reading,
    plain_start, table_label,
};

/// Walk backwards so a title can be checked against the next printed label.
pub(super) fn trim_confirmed_headings(lines: &mut [Line<'_>], readings: Option<&[String]>) {
    let mut next_heading = None;
    let mut next_anchor = None;
    for index in (0..lines.len()).rev() {
        let (previous, rest) = lines.split_at_mut(index);
        let line = &mut rest[0];
        if line.skip || line.text.trim().is_empty() {
            continue;
        }
        // A lower-case continuation across a page break can be marked as a heading.
        let before_anchor = next_anchor.is_some()
            || next_heading.is_some_and(|(page, standalone)| page == line.page.page || standalone);
        if before_anchor && let Some(reading) = page_reading(line.page, readings) {
            let next_label =
                next_anchor.and_then(|(page, next)| (page == line.page.page).then_some(next));
            trim_diagram_label(previous, line, reading, next_label);
            wrapped_heading(previous, line, reading);
            trim_heading(previous, line, reading, next_label);
            if line.skip {
                continue;
            }
        }
        next_anchor = line.anchor.map(|label| {
            let next = if label_at(line.text) == Some(label) {
                line.text
            } else {
                label
            };
            (line.page.page, next)
        });
        next_heading = heading(line.text).then(|| {
            (
                line.page.page,
                !plain_start(line.text).starts_with(char::is_lowercase),
            )
        });
    }
}

fn trim_heading(
    previous: &[Line<'_>],
    line: &mut Line<'_>,
    reading: &str,
    next_label: Option<&str>,
) {
    if let Some((body, title)) = split_inline_heading(line.text)
        && separate_title(reading, title, next_label)
    {
        line.text = body;
    } else if let Some(next) = next_label
        && let Some(body) = before_table_title(line.text, reading, next)
    {
        line.text = body;
    } else if line.anchor.is_none()
        && !heading(line.text)
        && (marked_title(line.text) || nested_title(line.text))
        && !introduced_caption(previous, line.text)
        && separate_title(reading, line.text, next_label)
    {
        line.skip = true;
    }
}

/// Diagrams in examples can leave a short label between the paragraph
/// and a caption. Check the complete paragraph up to its printed successor
/// and find every diagram label on short lines after the successor.
pub(super) fn trim_diagram_label(
    previous: &mut [Line<'_>],
    line: &Line<'_>,
    reading: &str,
    next: Option<&str>,
) {
    let (Some(title), Some(next)) = (line.text.strip_prefix("## "), next.and_then(label_at)) else {
        return;
    };
    let mut prior = previous
        .iter_mut()
        .rev()
        .filter(|l| !l.skip && !l.text.trim().is_empty());
    let (Some(label), Some(body)) = (prior.next(), prior.next()) else {
        return;
    };
    if label.anchor.is_some()
        || line.page.page != label.page.page
        || label.page.page != body.page.page
        || label.text.split_whitespace().count() > 2
        || !label.text.ends_with(|c: char| c.is_ascii_uppercase())
        || !body.text.ends_with('.')
        || !body.anchor.is_some_and(|a| follows(a, next))
    {
        return;
    }
    let Some((before, after)) = reading.split_once(&format!("\n{next} ")) else {
        return;
    };
    if !note_words(before).ends_with(&note_words(body.text)) {
        return;
    }
    if diagram_contains(after, title, label.text) {
        label.skip = true;
    }
}

fn diagram_contains(after: &str, title: &str, label: &str) -> bool {
    let diagram: Vec<_> = after
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let caption = diagram.contains(&title)
        || diagram.windows(2).any(|pair| {
            title
                .strip_prefix(pair[0])
                .and_then(|s| s.strip_prefix(' '))
                == Some(pair[1])
        });
    let named = diagram.contains(&label)
        || label
            .split_whitespace()
            .all(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase() && diagram.contains(&s));
    caption && named
}

/// A single paragraph in a table row can absorb the following heading.
/// Require a separate title immediately above the next printed number.
pub(super) fn before_table_title<'a>(text: &'a str, reading: &str, next: &str) -> Option<&'a str> {
    let (_, true) = table_label(text)? else {
        return None;
    };
    let (body, title) = text.trim_end_matches('|').rsplit_once(". ")?;
    if !title.starts_with(char::is_uppercase)
        || !matches!(title.split_whitespace().count(), 2..=12)
        || title.ends_with(['.', ';', ':', ']'])
    {
        return None;
    }
    let mut lines = reading
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    lines.find(|line| *line == title)?;
    (printed_successor(lines.next()?, next) && lines.all(|line| line != title))
        .then_some(&text[..body.len() + 1])
}

/// A colon can introduce a required caption on a separate, emphasised line.
pub(super) fn introduced_caption(previous: &[Line<'_>], text: &str) -> bool {
    // Page numbers and all-capital running headings also occur after a colon.
    (text.starts_with('*') || text.starts_with("<u>"))
        && text
            .split("<u>")
            .flat_map(|s| s.split("</u>"))
            .any(|s| s.chars().any(char::is_lowercase))
        && previous
            .iter()
            .rev()
            .find(|line| !line.skip && !line.text.trim().is_empty())
            .is_some_and(|line| line.text.trim_end_matches('*').ends_with(':'))
}

/// A title can share a line with the preceding sentence and the next paragraph.
/// Shorten only the preceding span so the next start retains its original column.
pub(super) fn split_inline_heading(text: &str) -> Option<(&str, &str)> {
    for (at, _) in text.rmatch_indices(" *").chain(text.rmatch_indices(" <u>")) {
        let title = &text[at + 1..];
        if text[..at]
            .trim_end_matches('*')
            .trim_end_matches("</u>")
            .ends_with(['.', ']'])
            && (marked_title(title) || nested_title(title))
        {
            return Some(text.split_at(at));
        }
    }
    None
}

/// A reader can mark only the last line of a long bold heading with '#'.
/// Require the whole title on separate lines in the independent reading.
pub(super) fn wrapped_heading(previous: &mut [Line<'_>], line: &Line<'_>, reading: &str) {
    let Some(tail) = line.text.strip_prefix("# ") else {
        return;
    };
    let mut parts = vec![tail];
    for i in (0..previous.len()).rev() {
        let earlier = &previous[i];
        if earlier.skip || earlier.page.page != line.page.page {
            return;
        }
        if earlier.text.trim().is_empty() {
            continue;
        }
        let (body, title) = split_inline_heading(earlier.text).unwrap_or(("", earlier.text));
        if body.is_empty() && earlier.anchor.is_some() {
            return;
        }
        let title = title.trim();
        if incomplete_bold_title(title) {
            return;
        }
        parts.push(title);
        if title
            .trim_start_matches('*')
            .starts_with(char::is_lowercase)
        {
            continue;
        }
        if breaks_title(title, parts.len() == 2, &previous[..i]) {
            return;
        }
        parts.reverse();
        if separate_title(reading, &parts.join(" ").replace('*', ""), None) {
            previous[i].text = body;
            for part in &mut previous[i + 1..] {
                part.skip = true;
            }
        }
        return;
    }
}

fn breaks_title(title: &str, first: bool, previous: &[Line<'_>]) -> bool {
    !nested_title(title) && (first || !marked_title(title)) || introduced_caption(previous, title)
}

fn incomplete_bold_title(title: &str) -> bool {
    !title.starts_with("**")
        || !title.ends_with("**")
        || title
            .trim_end_matches('*')
            .ends_with(['.', ';', ':', '!', '?'])
}

/// An emphasised phrase can be prescribed wording. Only treat it as a title if
/// the independent reading sets the whole phrase on its own line or lines.
pub(super) fn separate_title(reading: &str, marked: &str, next: Option<&str>) -> bool {
    let title = printed_title(marked);
    let mut rest = title.as_str();
    let mut lines = reading
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .peekable();
    while let Some(line) = lines.next() {
        let normalised;
        let line = if line.contains("  ") || line.contains(" -") {
            let spaced = line.split_whitespace().collect::<Vec<_>>().join(" ");
            normalised = spaced.replace(" -", "-");
            &normalised
        } else {
            line
        };
        let Some(after) = rest.strip_prefix(line) else {
            rest = &title;
            continue;
        };
        if after.is_empty() {
            // A title can recur in body text. A quoted caption elsewhere on
            // this page cannot establish a break before a different paragraph.
            let page = reading.split_whitespace().collect::<String>();
            let compact = title.split_whitespace().collect::<String>();
            if (!nested_title(marked.trim()) && page.matches(&compact).take(2).count() == 1)
                || next.is_some_and(|next| {
                    lines
                        .peek()
                        .is_some_and(|line| printed_successor(line, next))
                        && reading
                            .lines()
                            .filter(|s| printed_successor(s.trim(), next))
                            .take(2)
                            .count()
                            == 1
                })
            {
                return true;
            }
            rest = &title;
            continue;
        }
        rest = after
            .strip_prefix(' ')
            .unwrap_or(if line.ends_with('-') { after } else { &title });
    }
    false
}

fn printed_title(marked: &str) -> String {
    let title = marked
        .replace(['*', '_'], "")
        .replace("<u>", "")
        .replace("</u>", "");
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Some readers put a margin label at the end of the first line. In that
/// case require the same opening words to exclude a trailing reference.
pub(super) fn printed_successor(line: &str, next: &str) -> bool {
    let label = label_at(next).unwrap_or(next);
    if label_at(line) == Some(label) {
        return true;
    }
    let Some(body) = line.strip_suffix(label).and_then(|s| s.strip_suffix(' ')) else {
        return false;
    };
    let words = first_words(&[plain_start(next)], 0, label.len(), RECOVERY_WORDS);
    words.len() == RECOVERY_WORDS && words == first_words(&[body], 0, 0, RECOVERY_WORDS)
}

/// A bold heading can italicise a publication or begin with an underlined amendment.
/// Require a separately confirmed successor for this mixed typography.
pub(super) fn nested_title(text: &str) -> bool {
    if let Some((start, end)) = text
        .strip_prefix("<u>")
        .and_then(|s| s.split_once("</u> **"))
    {
        return start.starts_with(char::is_uppercase)
            && end.starts_with(char::is_lowercase)
            && end
                .strip_suffix("**")
                .is_some_and(|s| !s.ends_with(['.', ',', ':', ';', '!', '?']));
    }
    let Some((title, tail)) = text.strip_prefix("**").and_then(|s| s.rsplit_once("**")) else {
        return false;
    };
    let mut parts = title.split('*');
    parts
        .next()
        .is_some_and(|part| part.starts_with(char::is_uppercase))
        && parts.next().is_some_and(|part| !part.is_empty())
        && parts.next().is_some()
        && parts.next().is_none()
        && !title.ends_with(['.', ',', ':', ';', '!', '?'])
        && (tail.is_empty() || (tail.starts_with(" <u>") && tail.ends_with("</u>")))
}

/// Long marked headings may end with a paragraph reference in parentheses.
/// Keep a complete sentence or ordinary emphasis embedded in prose.
pub(super) fn marked_title(text: &str) -> bool {
    if let Some(title) = text.strip_prefix("<u>") {
        return title.starts_with(char::is_uppercase)
            && title.contains("(paragraph ")
            && title.ends_with(")</u>");
    }
    let Some(title) = text
        .strip_prefix('*')
        .and_then(|s| s.strip_suffix('*').or_else(|| s.strip_suffix("</u>")))
    else {
        return false;
    };
    let title = title.trim_matches('*');
    (title.starts_with(char::is_uppercase) || title.starts_with("(paragraph "))
        && !title.ends_with(['.', ',', ':', ';', '!', '?'])
        && !title.ends_with("; and")
        && !title.ends_with("; or")
        && title
            .split("** <u>")
            .flat_map(|part| part.split("** **"))
            .flat_map(|part| part.split("* *"))
            .all(|part| !part.contains('*'))
}
