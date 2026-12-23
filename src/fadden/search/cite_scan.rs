// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Draft scanner for `search cite-check`.
//!
//! Reads what `citations` reads, then the short forms (`s 8-1`, `ss 8-1 and 8-5`) and
//! the forms that name the Act first (`ITAA 1997 s 8-1`), each normalised by
//! `canonical_citation`. Text that looks like a citation and is none of these is
//! `unread`, so that it is reported rather than passed over.
use super::{
    CLAUSE_VERB, FoundCitation, KEYWORD, LABEL, LIST_SEPARATOR, SOURCE_WORDS, YEAR,
    canonical_citation, citations_with_spans, cited_in, hyphenated_label, in_title,
    list_rest_pattern,
};
use crate::pyre;

/// A provision word cut short, before a number. A capital `S` also starts names and
/// sizes, so it counts only before a number written as a section's or a title.
const SHORT: &str = r"(?<![A-Za-z0-9'’.])(?P<kw>(?:[Ss]ubparas?|[Ss]ubdivs?|[Ss]ubsecs?|[Ss]ubss?|[Pp]aras?|[Ss]ecs?|[Dd]ivs?)(?:\.\s*|\s+)|ss?(?:\.\s*|\s*)|Ss?\.?\s*(?=\d+[A-Z]{0,4}(?:[-‐‑]\d|\(|\s+[A-Z]*AA)|\d[^;:\n]{0,60}?\s(?:of|in)\s+(?:the\s+)?[A-Z]))(?=\d)";
/// What joins 2 short-form numbers of which only the first is read (`8-1 to s 8-5`).
const RANGE: &str = r"(?:\s+to\s+(?:(?:subpara|subsec|subs|para|sec|ss|s)\.?\s*)?|[–—])";
/// A run of capitalised words that ends as a source's name does.
const NAME: &str = r"[A-Z][\w'’]*(?:\s+(?:of|and|the|for|to|on|[A-Z(][\w'’()-]*))*?\s+(?:Act|Regulations?|Rules)\b(?:\s+(?:18|19|20)\d{2}\b)?";
/// An Act's initials: `ITAA36`, `TAA`, `SISA` or `ITAA 1936`.
const INITIALS: &str = r"(?:[A-Z]{2,}\d{2,4}|[A-Z]{2,}\s+(?:18|19|20)\d{2}|[A-Z]{2,}A)\b";
/// Between an Act named first and its provision.
const AFTER_ACT: &str = r"[*_]*(?:\s*\(Cth\)[*_]*)?(?:,?\s+Sch(?:edule|\.)?\s+\d+[A-Z]?)?,?\s+$";
/// Lower-case words that say `s 8 of the ...` is still about a statute.
const PROVISIONS: &str =
    "(?:sub)?(?:section|paragraph|division)|part|chapter|item|(?:sub)?clause|provisions?";

const UNKNOWN_ACT: &str = "Act abbreviation is not recognised";
const UNKNOWN_FORM: &str = "citation form could not be read";
const CUT_SHORT: &str = "a number in this list could not be read";
const MONTH: &str =
    r"(?:January|February|March|April|May|June|July|August|September|October|November|December)\b";

type Span = (usize, usize);

/// A citation read from a draft, or citation-like text that was not.
pub(super) struct Scanned {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) found: Found,
}

pub(super) enum Found {
    Citation {
        in_range: bool,
        /// Whether the title was named after the provision, so that `end` ends its name.
        act_trailing: bool,
        item: FoundCitation,
    },
    Unread {
        text: String,
        reason: &'static str,
    },
}

/// A title named after a short form's numbers or at the end of its list.
struct TitleAfter {
    /// Whether nothing stands between the numbers and the title.
    direct: bool,
    rest: String,
    rest_end: usize,
    end: usize,
    act: Option<String>,
}

/// Where a short form starts, how far its own numbers and title run, and that title.
#[derive(Clone)]
struct ShortTitle {
    from: usize,
    read_to: usize,
    end: usize,
    rest: String,
    act: Option<String>,
    act_trailing: bool,
}

struct Scanner<'a, F> {
    draft: &'a str,
    /// The longest held title or listed abbreviation that a text ends with.
    names: F,
    consumed: Vec<Span>,
    out: Vec<Scanned>,
}

fn single_spaced(text: &str) -> String {
    crate::py::split_whitespace(text).join(" ")
}

/// Whether `tail`, the text after `s 8`, names something other than a statute, as `of
/// the lease` does.
fn names_no_statute(tail: &str) -> bool {
    let of = r"^\s+of\s+(?:the|an?|this|that|my|your|our|their|its|his|her)\s+";
    let source = format!(r"{of}(?:[a-z-]+\s+){{0,2}}?(?:{SOURCE_WORDS}|{PROVISIONS})\b");
    pyre::re(&format!("{of}[a-z]"), 0)
        .match_at(tail, 0)
        .is_some()
        && pyre::re(&source, 0).match_at(tail, 0).is_none()
}

/// Where the last `count` characters of `text` that are not whitespace begin.
fn start_of_last(text: &str, count: usize) -> usize {
    text.char_indices()
        .rev()
        .filter(|(_, c)| !c.is_whitespace())
        .nth(count.saturating_sub(1))
        .map_or(0, |(at, _)| at)
}

impl<'a, F: Fn(&str) -> Option<String>> Scanner<'a, F> {
    fn is_consumed(&self, (start, end): Span) -> bool {
        self.consumed.iter().any(|&(a, b)| start < b && a < end)
    }

    fn unread(&mut self, (start, end): Span, reason: &'static str) {
        self.consumed.push((start, end));
        let text = single_spaced(&self.draft[start..end]);
        self.out.push(Scanned {
            start,
            end,
            found: Found::Unread { text, reason },
        });
    }

    /// The text before a provision at `at` up to the end of an Act's name, if only what
    /// `AFTER_ACT` allows lies between and no blank line does.
    fn before(&self, at: usize) -> Option<&'a str> {
        let mut from = at.saturating_sub(300);
        while !self.draft.is_char_boundary(from) {
            from += 1;
        }
        let gap = pyre::re(AFTER_ACT, 0).search(&self.draft[from..at])?;
        let gap = gap.get(0).expect("group 0");
        (gap.as_str().matches('\n').count() < 2).then(|| &self.draft[..from + gap.start()])
    }

    /// The held title or listed abbreviation named straight before a provision at `at`,
    /// and where it starts. A capitalised word before it, other than one that starts a
    /// sentence, makes it the end of another title's name.
    fn known_act_before(&self, at: usize) -> Option<(usize, String)> {
        let before = self.before(at)?;
        let act = (self.names)(&single_spaced(&before[start_of_last(before, 200)..]))?;
        let start = start_of_last(before, act.chars().filter(|c| !c.is_whitespace()).count());
        let lead = &before[start_of_last(&before[..start], 100)..start];
        let longer = pyre::re(r"[A-Z][\w'’)]*\s+$", 0).search(lead).is_some()
            && pyre::re(r#"(?:\A|[.!?;:\n(>*_"“‘-])\s*[A-Z]\w*\s+$"#, 0)
                .search(lead)
                .is_none();
        (!longer && !self.is_consumed((start, before.len()))).then_some((start, act))
    }

    /// The last `pattern` before the provision at `at`, with what `AFTER_ACT` allows between.
    fn named_before(&self, at: usize, pattern: &str) -> Option<(usize, String)> {
        let before = self.before(at)?;
        let from = start_of_last(before, 200);
        let lead = r"\b(?:(?:See|Under|In|Unlike)\s+)?(?:[Tt]he\s+)?";
        let found = pyre::re(&format!("{lead}(?P<act>{pattern})$"), 0).search(&before[from..])?;
        let act = found.name("act").expect("act");
        let start = from + act.start();
        (!self.is_consumed((start, before.len()))).then(|| (start, single_spaced(act.as_str())))
    }

    /// An Act named before the provision at `at` that is not held.
    fn other_act_before(&self, at: usize) -> Option<(usize, String)> {
        self.named_before(at, &format!(r"{NAME}(?:\s+\([A-Za-z]+\))?"))
    }

    fn initials_before(&self, at: usize) -> Option<usize> {
        self.named_before(at, INITIALS).map(|(start, _)| start)
    }

    fn long_forms(&mut self) {
        let to = pyre::re(&format!(r"\s+to\s+{LABEL}"), 0);
        let dash = pyre::re(&format!("[–—]{LABEL}"), 0);
        for (start, mut item) in citations_with_spans(self.draft) {
            let end = item.4;
            let in_range = to.match_at(self.draft, end).is_some()
                || (item.2.is_none() && dash.match_at(self.draft, end).is_some());
            let mut act_trailing = true;
            if item.2.is_none()
                && let Some((_, act)) = self.known_act_before(start)
            {
                item.2 = Some(act);
                act_trailing = false;
            }
            self.consumed.push((start, end));
            self.out.push(Scanned {
                start,
                end,
                found: Found::Citation {
                    in_range,
                    act_trailing,
                    item,
                },
            });
        }
    }

    /// A list that mixes numbers written differently (`sections 8AAB and 284-75 of the
    /// TAA 1953`) is read only as far as the first that differs.
    fn long_lists_cut_short(&mut self) {
        let pattern = format!(
            r"\b{KEYWORD}s?\s+(?P<labels>{LABEL}(?:{LIST_SEPARATOR}{LABEL})+){}",
            in_title()
        );
        for found in pyre::re(&pattern, 0).captures_iter(self.draft) {
            let start = found.get(0).expect("group 0").start();
            let labels = found.name("labels").expect("labels");
            let read = self.out.iter().filter(|c| c.start == start).count();
            if label_count(labels.as_str()) > read {
                self.unread((start, labels.end()), CUT_SHORT);
            }
        }
    }

    fn short_forms(&mut self) {
        let list = format!(r"(?:{LIST_SEPARATOR}|\s*&\s*)");
        let pattern = pyre::re(&format!("{SHORT}(?P<labels>{LABEL}(?:{list}{LABEL})*)"), 0);
        for found in pattern.captures_iter(self.draft) {
            let whole = found.get(0).expect("group 0");
            let span = (whole.start(), whole.end());
            if !self.is_consumed(span) {
                let labels = found.name("labels").expect("labels").as_str();
                self.short_form(span, found.name("kw").expect("kw").as_str(), labels);
            }
        }
    }

    /// The rest of a list after `at` and the title named at its end, as
    /// `citations_with_spans` reads them after a long form.
    fn title_after(&self, at: usize, labels: &str) -> Option<TitleAfter> {
        let pattern = list_rest_pattern()
            .replace(
                &format!(r"{KEYWORD}s?\s+"),
                &format!(
                    r"(?:{KEYWORD}s?\s+|(?:subpara|subdiv|subsec|subs|para|sec|div|ss|s)\.?\s*)"
                ),
            )
            .replace("Schedule", r"Sch(?:edule|\.)?");
        let found = pyre::re(&pattern, 0).match_at(self.draft, at)?;
        let end = found.get(0).expect("group 0").end();
        let rest = found.name("rest").expect("rest");
        let more = found.name("more").expect("more").as_str();
        let act = cited_in(&found, [3, 4]);
        // `in June 2025` dates the sentence and names no title.
        if act
            .as_deref()
            .is_some_and(|name| pyre::re(MONTH, 0).match_at(name, 0).is_some())
        {
            return None;
        }
        let first = hyphenated_label(labels);
        let same = pyre::re(LABEL, 0)
            .find_iter(more)
            .all(|label| hyphenated_label(label) == first);
        let joined = same && pyre::re(CLAUSE_VERB, 0).match_at(self.draft, end).is_none();
        (more.is_empty() || joined).then(|| TitleAfter {
            direct: rest.as_str().is_empty() && more.is_empty(),
            rest: rest.as_str().to_string(),
            rest_end: if more.is_empty() { end } else { rest.end() },
            end,
            act,
        })
    }

    /// The title of a short form at `start` whose numbers end at `read_to`.
    fn short_title(&self, start: usize, read_to: usize, labels: &str) -> ShortTitle {
        let bare = ShortTitle {
            from: start,
            read_to,
            end: read_to,
            rest: String::new(),
            act: None,
            act_trailing: true,
        };
        let after = self.title_after(read_to, labels);
        let first = |(from, act)| ShortTitle {
            from,
            act: Some(act),
            act_trailing: false,
            ..bare.clone()
        };
        // Only a title straight after the numbers outranks one straight before them.
        if !after.as_ref().is_some_and(|title| title.direct)
            && let Some(before) = self.known_act_before(start)
        {
            return first(before);
        }
        if let Some(title) = after {
            return ShortTitle {
                read_to: title.rest_end,
                end: title.end,
                rest: title.rest,
                act: title.act,
                ..bare
            };
        }
        let beside = format!(r"[ \t]+\(?(?:the\s+)?[*_]*(?P<act>{NAME}|[A-Z]*TAA\s+{YEAR})");
        if let Some(found) = pyre::re(&beside, 0).match_at(self.draft, read_to) {
            let name = found.name("act").expect("act");
            return ShortTitle {
                read_to: name.end(),
                end: name.end(),
                act: Some(single_spaced(name.as_str())),
                ..bare
            };
        }
        self.other_act_before(start).map_or(bare.clone(), first)
    }

    fn short_form(&mut self, (start, labels_end): Span, keyword: &str, labels: &str) {
        let draft = self.draft;
        let range = pyre::re(&format!("{RANGE}{LABEL}"), 0).match_at(draft, labels_end);
        let read_to = range
            .as_ref()
            .map_or(labels_end, |found| found.get(0).expect("group 0").end());
        if names_no_statute(&draft[read_to..]) {
            return;
        }
        let title = self.short_title(start, read_to, labels);
        if title.act.is_none() && title.end == read_to {
            let after = format!(r"\s+(?:(?:of|in)\s+)?(?:the\s+)?\(?{INITIALS}");
            if let Some(found) = pyre::re(&after, 0).match_at(draft, read_to) {
                let end = found.get(0).expect("group 0").end();
                return self.unread((start, end), UNKNOWN_ACT);
            }
            if let Some(from) = self.initials_before(start) {
                return self.unread((from, read_to), UNKNOWN_ACT);
            }
        }
        self.consumed.push((title.from, title.read_to));
        // `canonical_citation` knows each keyword's singular, and `subs` and `ss`.
        let keyword = keyword.trim_end().trim_end_matches('.').to_lowercase();
        let keyword = match keyword.strip_suffix('s') {
            Some(singular) if singular.len() > 1 && singular != "sub" => singular,
            _ => &keyword,
        };
        // Any title makes the whole list readable; the one cited replaces it below.
        let numbers = format!("{}{}", labels.replace('&', " and "), title.rest);
        let read = canonical_citation(&format!("{keyword} {numbers} of ITAA 1997"))
            .map_or_else(Vec::new, |text| citations_with_spans(&text));
        let cut_short = label_count(&numbers) > read.len();
        let text = single_spaced(&draft[title.from..title.end]);
        for (_, (kind, key, ..)) in read {
            self.out.push(Scanned {
                start: title.from,
                end: title.end,
                found: Found::Citation {
                    in_range: range.is_some(),
                    act_trailing: title.act_trailing,
                    item: (kind, key, title.act.clone(), text.clone(), title.end),
                },
            });
        }
        if cut_short {
            self.unread((title.from, title.read_to), CUT_SHORT);
        }
    }

    fn unread_matches(&mut self, pattern: &str, reason: &'static str) {
        for found in pyre::re(pattern, 0).captures_iter(self.draft) {
            let whole = found.get(0).expect("group 0");
            let span = (whole.start(), whole.end());
            if !self.is_consumed(span) && !names_no_statute(&self.draft[span.1..]) {
                self.unread(span, reason);
            }
        }
    }
}

/// How many numbers a list holds, leaving out a `(4)` that continues the one before it.
fn label_count(labels: &str) -> usize {
    pyre::re(LIST_SEPARATOR, 0)
        .split(labels)
        .into_iter()
        .filter(|label| !label.is_empty() && !label.starts_with('('))
        .count()
}

/// Every citation `cite-check` finds in `draft`, in its order, and the citation-like text
/// it could not read. `names` gives the longest title or abbreviation a text ends with.
pub(super) fn scan(draft: &str, names: impl Fn(&str) -> Option<String>) -> Vec<Scanned> {
    let mut scanner = Scanner {
        draft,
        names,
        consumed: Vec::new(),
        out: Vec::new(),
    };
    scanner.long_forms();
    scanner.long_lists_cut_short();
    scanner.short_forms();
    scanner.unread_matches(
        &format!(
            r"(?:\b{KEYWORD}s?\s+|{SHORT})\d[\w.‐‑-]*(?:\([^()\s]{{1,6}}\))*\s+(?:of|in)\s+(?:the\s+)?\*?(?:{NAME}|{INITIALS})"
        ),
        UNKNOWN_FORM,
    );
    let number = r"\d+[A-Z]?(?:[.-]\d+[A-Z]?)*(?:\([0-9A-Za-z]{1,6}\))*";
    scanner.unread_matches(
        &format!(
            r"(?<![A-Za-z0-9'’.])[Rr]eg(?:ulation)?s?\.?\s+(?!{YEAR}){number}(?:{LIST_SEPARATOR}{number})*(?:\s+(?:of|in)\s+(?:the\s+)?{NAME})?"
        ),
        "regulation citation is not checked against section rows",
    );
    scanner.unread_matches(
        r"(?<![A-Za-z0-9'’.])(?:(?:PS\s+LA|PS\s+GA|GSTR|GSTD|SMSFRB?|SMSFD|PCG|LCR|SGR|SGD|FTR|TR|TD|MT|CR|PR|ER|TA|ID|IT)\s+\d{2,4}/D?\d+[A-Z0-9]*|IT\s+\d{3,4})\b",
        "ATO ruling or guidance citation is not checked against section rows",
    );
    let mut out = scanner.out;
    out.sort_by_key(|c| (c.start, c.end));
    out
}
