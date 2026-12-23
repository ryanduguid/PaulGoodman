// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Draft scanner for `search cite-check`.
//!
//! Collects existing long-form citations, short-form and Act-first statutory
//! citations resolved through `canonical_citation`, and citation-like text
//! that cannot be checked against section rows (`unread`).
use super::{
    ABBREVIATIONS, FoundCitation, LABEL, LIST_SEPARATOR, REFS_KW_BODY, SOURCE_WORDS,
    canonical_citation, citations_with_spans, cited, in_title, list_rest_pattern,
};
use crate::pyre;

const SHORT_ONLY_KW: &str = r"(?:(?:subpara|subdiv|subsec|subs|para|sec|div|ss|s|Subpara|Subdiv|Subsec|Subs|Para|Sec|Div)(?:\.\s*|\s+)|S\.\s*)";
const ACT_FIRST_KW: &str = r"(?:(?:subpara|subdiv|subsec|subs|para|sec|div|ss|s|Subpara|Subdiv|Subsec|Subs|Para|Sec|Div)(?:\.\s*|\s+)|S\.\s*|(?i:(?:sub)?(?:section|paragraph|subparagraph)|subdivision|division)s?\s+)";
const NON_ACT_HEADS: [&str; 24] = [
    "In", "On", "At", "As", "By", "To", "For", "From", "Since", "Until", "After", "Before",
    "During", "Under", "With", "Without", "January", "February", "March", "April", "May", "June",
    "July",
];
const NON_ACT_HEADS_EXTRA: [&str; 8] = [
    "August",
    "September",
    "October",
    "November",
    "December",
    "Budget",
    "Year",
    "Financial",
];
const PROVISION_NOUNS: [&str; 12] = [
    "section",
    "subsection",
    "paragraph",
    "subparagraph",
    "division",
    "subdivision",
    "part",
    "chapter",
    "schedule",
    "item",
    "clause",
    "subclause",
];

pub(super) struct ScannedCitation {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) in_range: bool,
    pub(super) act_trailing: bool,
    pub(super) item: FoundCitation,
}

pub(super) struct UnreadItem {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
    pub(super) reason: &'static str,
}

pub(super) enum ScanItem {
    Citation(ScannedCitation),
    Unread(UnreadItem),
}

impl ScanItem {
    pub(super) fn sort_key(&self) -> (usize, usize) {
        match self {
            Self::Citation(c) => (c.start, c.end),
            Self::Unread(u) => (u.start, u.end),
        }
    }
}

fn overlaps(consumed: &[(usize, usize)], start: usize, end: usize) -> bool {
    consumed.iter().any(|&(a, b)| start < b && a < end)
}

fn is_act_like(raw_act: &str) -> bool {
    let act = raw_act.trim().trim_start_matches("the ").trim_matches('*');
    if ABBREVIATIONS.iter().any(|(abbr, _)| *abbr == act) {
        return true;
    }
    if pyre::re(
        r"\b(?:Acts?|Regulations?|Rules|Code|Determination|Order|Ordinance|Instrument|Measure|Bill)\b",
        0,
    )
    .search(act)
    .is_some()
    {
        return true;
    }
    let Some(first) = act.split_whitespace().next() else {
        return false;
    };
    if NON_ACT_HEADS.contains(&first) || NON_ACT_HEADS_EXTRA.contains(&first) {
        return false;
    }
    pyre::re(
        r"^[A-Z]{2,}[A-Za-z]*(?:\s+[A-Z][A-Za-z]*){0,2}\s+(?:18|19|20)\d{2}$",
        0,
    )
    .match_at(act, 0)
    .is_some()
}

fn is_non_statute_of_phrase(tail: &str) -> bool {
    let pattern = r"^\s+of\s+(?:the|a|an|this|that|my|your|our|their|its|his|her)\s+([a-z][a-z-]*)";
    let Some(found) = pyre::re(pattern, 0).match_at(tail, 0) else {
        return false;
    };
    let word = found.get(1).expect("word").as_str();
    if PROVISION_NOUNS.contains(&word) {
        return false;
    }
    pyre::re(&format!(r"^(?:{SOURCE_WORDS})$"), pyre::I)
        .match_at(word, 0)
        .is_none()
}

fn display_text(raw: &str) -> String {
    crate::py::split_whitespace(raw.trim_end_matches('.')).join(" ")
}

fn push_canonical(
    canon_input: &str,
    display: &str,
    start: usize,
    end: usize,
    in_range: bool,
    act_trailing: bool,
    out: &mut Vec<ScanItem>,
) -> bool {
    let Some(canon) = canonical_citation(canon_input) else {
        return false;
    };
    let parsed = citations_with_spans(&canon);
    if parsed.is_empty() {
        return false;
    }
    for (_, (kind, key, act, _, _)) in parsed {
        out.push(ScanItem::Citation(ScannedCitation {
            start,
            end,
            in_range,
            act_trailing,
            item: (kind, key, act, display.to_string(), end),
        }));
    }
    true
}

fn scan_long_form(draft: &str, consumed: &mut Vec<(usize, usize)>, out: &mut Vec<ScanItem>) {
    let range = pyre::re(&format!(r"\s+to\s+(?:{LABEL})"), 0);
    for (start, item) in citations_with_spans(draft) {
        let end = item.4;
        consumed.push((start, end));
        let in_range = range.match_at(draft, end).is_some();
        out.push(ScanItem::Citation(ScannedCitation {
            start,
            end,
            in_range,
            act_trailing: true,
            item,
        }));
    }
}

fn scan_act_first(draft: &str, consumed: &mut Vec<(usize, usize)>, out: &mut Vec<ScanItem>) {
    let pattern = format!(
        r"(?<![A-Za-z0-9'’.])(?:the\s+)?(?P<act>{})(?:\s*\(Cth\))?(?:,\s*|\s+)(?P<sched>Schedule\s+\d+[A-Z]?(?:\s*\(Cth\))?\s+)?(?P<kw>{ACT_FIRST_KW})(?P<labels>{LABEL}(?:{LIST_SEPARATOR}{LABEL})*)(?P<range>\s+to\s+(?:{ACT_FIRST_KW})?{LABEL})?(?P<sched_after>\s+(?:in|of)\s+Schedule\s+\d+[A-Z]?)?",
        cited()
    );
    let trailing_of = pyre::re(r"^\s+(?:of|in)\s+(?:the\s+|this\s+|Schedule\s+|[A-Z])", 0);
    for found in pyre::re(&pattern, 0).captures_iter(draft) {
        let whole = found.get(0).expect("group 0");
        let (start, end) = (whole.start(), whole.end());
        if overlaps(consumed, start, end) {
            continue;
        }
        let act = found.name("act").expect("act").as_str();
        if !is_act_like(act) {
            continue;
        }
        // Leave `In 2026 s 8-1 of the ITAA 1997` for the provision-first pass.
        if found.name("sched_after").is_none() && trailing_of.match_at(&draft[end..], 0).is_some() {
            continue;
        }
        let range = found.name("range");
        let canon_input = match range {
            Some(r) => format!("{}{}", &draft[start..r.start()], &draft[r.end()..end]),
            None => draft[start..end].to_string(),
        };
        let canon_input = canon_input
            .strip_prefix("the ")
            .unwrap_or(&canon_input)
            .to_string();
        let display = display_text(&draft[start..end]);
        if push_canonical(
            &canon_input,
            &display,
            start,
            end,
            range.is_some(),
            false,
            out,
        ) {
            consumed.push((start, end));
        }
    }
}

fn scan_provision_first(draft: &str, consumed: &mut Vec<(usize, usize)>, out: &mut Vec<ScanItem>) {
    let pattern = format!(
        r"(?<![A-Za-z0-9'’.])(?P<kw>{SHORT_ONLY_KW})(?P<labels>{LABEL}(?:{LIST_SEPARATOR}{LABEL})*)"
    );
    let list_rest = pyre::re(&list_rest_pattern(), 0);
    let title_only = pyre::re(&in_title(), 0);
    let range_tail = pyre::re(&format!(r"^\s+to\s+(?:(?i:{REFS_KW_BODY}))?(?:{LABEL})"), 0);
    let unknown_abbr = pyre::re(r"^\s+[A-Z]{2,}[0-9]{2,4}\b", 0);
    for found in pyre::re(&pattern, 0).captures_iter(draft) {
        let whole = found.get(0).expect("group 0");
        let start = whole.start();
        let mut end = whole.end();
        if overlaps(consumed, start, end) {
            continue;
        }
        if is_non_statute_of_phrase(&draft[end..]) {
            continue;
        }
        let mut in_range = false;
        let mut has_title = false;
        let mut canon_input = draft[start..end].to_string();
        if let Some(rest) = list_rest.match_at(draft, end) {
            end = rest.get(0).expect("group 0").end();
            canon_input = draft[start..end].to_string();
            has_title = true;
        } else if let Some(r) = range_tail.match_at(&draft[end..], 0) {
            in_range = true;
            end += r.get(0).expect("group 0").end();
            if let Some(t) = title_only.match_at(&draft[end..], 0) {
                let t_len = t.get(0).expect("group 0").end();
                canon_input.push_str(&draft[end..end + t_len]);
                end += t_len;
                has_title = true;
            }
        } else if let Some(abbr) = unknown_abbr.match_at(&draft[end..], 0) {
            end += abbr.get(0).expect("group 0").end();
            consumed.push((start, end));
            out.push(ScanItem::Unread(UnreadItem {
                start,
                end,
                text: display_text(&draft[start..end]),
                reason: "Act abbreviation is not recognised",
            }));
            continue;
        }
        if overlaps(consumed, start, end) {
            continue;
        }
        let display = display_text(&draft[start..end]);
        consumed.push((start, end));
        if !push_canonical(&canon_input, &display, start, end, in_range, has_title, out) {
            out.push(ScanItem::Unread(UnreadItem {
                start,
                end,
                text: display,
                reason: "citation form could not be read",
            }));
        }
    }
}

fn scan_unread_patterns(
    draft: &str,
    consumed: &mut Vec<(usize, usize)>,
    pattern: &str,
    reason: &'static str,
    out: &mut Vec<ScanItem>,
) {
    for found in pyre::re(pattern, 0).captures_iter(draft) {
        let whole = found.get(0).expect("group 0");
        let (start, end) = (whole.start(), whole.end());
        if overlaps(consumed, start, end) {
            continue;
        }
        consumed.push((start, end));
        out.push(ScanItem::Unread(UnreadItem {
            start,
            end,
            text: display_text(&draft[start..end]),
            reason,
        }));
    }
}

/// All citations `cite-check` finds in `draft`, including unread citation-like text.
pub(super) fn scan(draft: &str) -> Vec<ScanItem> {
    let mut consumed = Vec::new();
    let mut out = Vec::new();
    scan_long_form(draft, &mut consumed, &mut out);
    scan_act_first(draft, &mut consumed, &mut out);
    scan_provision_first(draft, &mut consumed, &mut out);
    let reg_label = r"\d+[A-Z]?(?:\.\d+[A-Z]?)*(?:\([0-9A-Za-z]{1,6}\))*";
    let regs = format!(
        r"(?<![A-Za-z0-9'’.])(?:[Rr]egulations?|[Rr]egs?\.?)\s+{reg_label}(?:{LIST_SEPARATOR}{reg_label})*(?:\s+(?:of|in)\s+(?:the\s+)?[A-Z][^.;:,\n]{{0,120}}?\b(?:Regulations?|Rules|Act)\b(?:\s+\d{{4}})?)?"
    );
    scan_unread_patterns(
        draft,
        &mut consumed,
        &regs,
        "regulation citation is not checked against section rows",
        &mut out,
    );
    let rulings = r"(?<![A-Za-z0-9'’.])(?:PS\s+LA|PS\s+GA|GSTR|GSTD|PCG|LCR|SGR|SGD|FTR|TR|TD|MT|CR|PR|ER|TA|ID|IT)\s+\d{2,4}/\d+[A-Z0-9]*\b|(?<![A-Za-z0-9'’.])IT\s+\d{3,4}\b";
    scan_unread_patterns(
        draft,
        &mut consumed,
        rulings,
        "ATO ruling or guidance citation is not checked against section rows",
        &mut out,
    );
    out.sort_by_key(ScanItem::sort_key);
    out
}
