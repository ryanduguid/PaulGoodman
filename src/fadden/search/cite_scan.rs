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

/// A provision word cut short, before a number. `S` and `SS` also start names and sizes:
/// `Scanner::is_no_citation` tells them apart.
const SHORT: &str = r"(?<![A-Za-z0-9'’.])(?P<kw>(?i:subparas?|subdivs?|subsecs?|subss?|paras?|sects?|secs?|divs?)(?:\.\s*|\s+)|[Ss][Ss]?(?:\.\s*|\s*)|§§?\s*)(?=\d)";
/// Nouns that a number before them counts, so that it is no section's.
const COUNTED: &str = r"\s*%|\s+(?:per\s?cent|clients?|customers?|people|persons?|staff|employees|taxpayers|companies|trusts|entities|partners|members|directors|parties|years?|months?|weeks?|days?|hours?|minutes?|items?|shares|units|dollars|cents|times|cases|invoices|payments|returns|assets|pages|copies|others|points|steps)\b";
/// Documents other than legislation that have numbered sections.
const DOCUMENTS: &str = "(?:sub)?leases?|contracts?|agreements?|deeds?|polic(?:y|ies)|handbooks?|manuals?|guides?|memorand(?:um|a)|reports?|submissions?|judgments?";
/// A run of capitalised words that ends as a source's name does.
const NAME: &str = r"[A-Z][\w'’]*(?:\s+(?:of|and|the|for|to|on|[A-Z(][\w'’()-]*))*?\s+(?:Act|Regulations?|Rules)\b(?:\s+(?:18|19|20)\d{2}\b)?";
/// An Act's initials: `ITAA36`, `TAA`, `SISA` or `ITAA 1936`.
const INITIALS: &str = r"(?:[A-Z]{2,}\d{2,4}|[A-Z]{2,}\s+(?:18|19|20)\d{2}|[A-Z]{2,}A)\b";
/// Between an Act named first and its provision.
const AFTER_ACT: &str = r"[*_]*(?:\s*\(Cth\)[*_]*)?(?:,?\s+Sch(?:edule|\.)?\s+\d+[A-Z]?)?,?\s+";
/// What may stand before an Act that a comma parts from its provision (`Under the ITAA
/// 1997, s 8-1`). After other words (`Unlike the ITAA 1997, s 8`) the provision may be
/// another source's.
const LEADS_IN: &str = r#"(?:(?:\A|[.!?;:>*—–|-]|\n[ \t]*\n)\s*|["“‘'(\[]|(?<![a-z])\n[ \t]*|(?:\b(?i:see|under|per|cf|and|or|also|both|by|apply|applies|applying|(?:pursuant|according|refers?)\s+to|(?:purposes?|terms|requirements|meaning)\s+of|accordance\s+with)|(?<![Aa]s )\b[Ii]n)\s+)(?:[Tt]he\s+)?\Z"#;
/// Words that make an Act before a comma something other than the provision's source.
const CONTRASTS: &str = r"\b(?i:unlike|contrary|contrast|compared|despite|notwithstanding|amend(?:ed|s|ing)|repealed|replaced|inserted|commentary|handbook|manual|guide|memorandum)\b[^.;:!?]*\Z";
/// Lower-case words that say `s 8 of the ...` is still about a statute.
const PROVISIONS: &str =
    "(?:sub)?(?:section|paragraph|division)|part|chapter|item|(?:sub)?clause|provisions?";

const UNKNOWN_ACT: &str = "Act abbreviation is not recognised";
const UNKNOWN_FORM: &str = "citation form could not be read";
const CUT_SHORT: &str = "a number in this list could not be read";
const PARAGRAPH: &str = "a paragraph number alone may be of a document about the Act";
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
    /// Whether an Act named before the numbers may not be theirs.
    act_in_doubt: bool,
}

struct Scanner<'a, F> {
    draft: &'a str,
    /// `draft` with `*` for each `_` that marks emphasis.
    marked: &'a str,
    /// The longest held title or listed abbreviation that a text ends with.
    names: F,
    consumed: Vec<Span>,
    out: Vec<Scanned>,
}

pub(super) fn single_spaced(text: &str) -> String {
    crate::py::split_whitespace(text).join(" ")
}

/// `draft` with each `_` that `pattern` finds as a `*`, which no pattern here reads as
/// part of a word or number. Every byte keeps its place.
fn with_asterisks(draft: &str, pattern: &str) -> String {
    pyre::re(pattern, 0).sub_with(draft, |found| {
        found.get(0).expect("group 0").as_str().replace('_', "*")
    })
}

/// `draft` with asterisks for the underscores that would hide a provision's number (`_s
/// 8-1_`) or stand around a citation (`_s 8-1 of the ITAA 1997_`).
pub(super) fn readable(draft: &str) -> String {
    let provision = format!(r"(?:(?<![A-Za-z0-9]){KEYWORD}s?\s+|{SHORT})\d");
    let around = format!(r"(?<![A-Za-z0-9_])_+(?=[^\s_])[^_\n]*?{provision}[^_\n]*(?<!\s)_+");
    let number = provision.replace("?P<kw>", "?:") + r"[^\s_]*_+";
    with_asterisks(draft, &format!("(?:{around}|{number})(?![A-Za-z0-9_])"))
}

/// Whether `tail`, the text after `s 8`, names something other than a statute, as `of
/// the lease` and `of Lease A` do.
fn names_no_statute(tail: &str) -> bool {
    let the = r"(?:the|an?|this|that|my|your|our|their|its|his|her)\s+";
    let of = format!(r"^\s+of\s+{the}");
    let source = format!(r"{of}(?:[a-z-]+\s+){{0,2}}?(?:{SOURCE_WORDS}|{PROVISIONS})\b");
    let document = format!(
        r"^\s+of\s+(?:{the})?(?:[\w'’-]+\s+){{0,2}}?(?i:{DOCUMENTS})\b(?![^.;:\n]{{0,80}}\b(?i:{SOURCE_WORDS})\b)"
    );
    pyre::re(&document, 0).match_at(tail, 0).is_some()
        || (pyre::re(&format!("{of}[a-z]"), 0)
            .match_at(tail, 0)
            .is_some()
            && pyre::re(&source, 0).match_at(tail, 0).is_none())
}

/// A provision word, long or short, of a later item in a list or range.
fn any_keyword() -> String {
    format!(
        r"(?:{KEYWORD}s?\s+|(?:subpara|subdiv|subsec|subs|para|sect|sec|div|ss|s)s?\.?\s*|§§?\s*)"
    )
}

/// Whether a provision word, such as `ss` or `sections`, is plural.
fn is_plural(keyword: &str) -> bool {
    let word = keyword.trim_end().trim_end_matches('.').to_lowercase();
    word == "§§" || (word.ends_with('s') && !matches!(&*word, "s" | "subs"))
}

/// Whether `provision` is a paragraph with no bracketed part, as `para 8` is. An Act's
/// paragraphs are `para 8-1(1)(a)`; a document about the Act has a `para 8`.
fn is_plain_paragraph(provision: &str) -> bool {
    let paragraph = pyre::re("(?i:sub)?(?i:para)", 0);
    paragraph.match_at(provision, 0).is_some() && !provision.contains('(')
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
        self.out.push(Scanned {
            start,
            end,
            found: Found::Unread { reason },
        });
    }

    /// The text before a provision at `at` up to the end of an Act's name, if only what
    /// `AFTER_ACT` allows lies between and no blank line does.
    fn before(&self, at: usize) -> Option<&'a str> {
        let mut from = at.saturating_sub(300);
        while !self.draft.is_char_boundary(from) {
            from += 1;
        }
        let gap = pyre::re(&format!("{AFTER_ACT}$"), 0).search(&self.draft[from..at])?;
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

    /// Whether the text at `end`, after a provision's numbers, names another source for it:
    /// `of` anything, a source or document it is `in` or `under`, or a name beside it that
    /// has no provision of its own after it. `comma` lets a comma stand before that name.
    fn has_source_after(&self, end: usize, comma: bool) -> bool {
        let name = format!(
            r"(?:{NAME}|{INITIALS}|(?!{MONTH}|(?:In|On|At|By|For|From|Since|During)\b)[A-Z][A-Za-z]*(?:\s+[A-Z][A-Za-z]*){{0,3}}\s+{YEAR}|(?:[A-Z][\w'’]*\s+){{0,4}}?(?=[A-Z])(?i:{SOURCE_WORDS}|{DOCUMENTS})\b)(?!/)"
        );
        let the = r"(?:(?:the|an?|this|that|those|these|my|your|our|their|its|his|her)\s+)?";
        let source = format!(
            r"[\s,(*]+(?:in|under|within|from|pursuant\s+to)\s+{the}[*_]*(?:{name}|(?:(?!(?:the|an?)\b)[\w'’-]+\s+){{0,3}}?(?i:{SOURCE_WORDS}|{DOCUMENTS})\b)"
        );
        let comma = if comma { ",?" } else { "" };
        let keyword = any_keyword();
        let beside = format!(
            r"(?!\s*\n\s*\n)[*_]*{comma}(?:\s+\(?|\s*[\[–—(]\s*|\s+-\s+)[*_]*(?:the\s+)?[*_]*{name}(?!(?:\s+{YEAR})?{AFTER_ACT}{keyword}\d)"
        );
        let of = r"[\s,(*]*\bof\b(?!\s+course\b)";
        [of, &source, &beside]
            .iter()
            .any(|pattern| pyre::re(pattern, 0).match_at(self.marked, end).is_some())
    }

    /// Whether the held Act named from `from` and straight before the provision at `start`
    /// is that provision's source. The provision's numbers, with any range, end at `end`.
    fn is_source(&self, from: usize, start: usize, end: usize) -> bool {
        let named = self.before(start).map_or(start, str::len);
        let comma = self.draft[named..start].contains(',');
        if is_plain_paragraph(&self.draft[start..end]) || self.has_source_after(end, comma) {
            return false;
        }
        if !comma {
            return true;
        }
        // `Under the X Act, s 5, and s 8 of the Y Act` may give the Y Act both.
        let part = r"\([0-9A-Za-z]{1,6}\)";
        let list = format!(
            "(?:{LIST_SEPARATOR}{}?(?:{LABEL}|{part}))+{}",
            any_keyword(),
            in_title()
        );
        let lead = &self.marked[start_of_last(&self.marked[..from], 100)..from];
        // A `*` that starts a list item stays.
        let lead = pyre::re(r"\*(?!\s)|(?<=\S)\*", 0).sub("", lead);
        pyre::re(&list, 0).match_at(self.draft, end).is_none()
            && pyre::re(LEADS_IN, 0).search(&lead).is_some()
            && pyre::re(CONTRASTS, 0).search(&lead).is_none()
    }

    /// Where a range that starts with the numbers from `start` to `at` ends. A dash, a
    /// slash or a minus sign may also stand for a hyphen, so a number after one is never
    /// passed over.
    fn range_after(&self, start: usize, at: usize) -> Option<usize> {
        let keyword = any_keyword();
        let range = format!(
            r"(?:(?:\s+(?:to|through|thru|until|till)\s+|\s*[‒–—―−/]\s*(?!{YEAR})|\s+-\s*(?!{YEAR})|\s*(?:~|…|\.\.+)\s*|:(?=\d)|\s+\.(?=\d)){keyword}?{LABEL}|\s*(?:ff\b|et\s+seq\b|onwards\b)|\s+and\s+following\b(?!\s+(?:the|this|that|an?)\b))"
        );
        let found = pyre::re(&range, 0).match_at(self.draft, at)?;
        let end = found.get(0).expect("group 0").end();
        (!self.is_count(start, end)).then_some(end)
    }

    /// Whether the number that ends at `end`, in a list or range from `start`, starts a
    /// date or counts something (`s 8, 10 May` and `s 8 and 5 clients`).
    fn is_count(&self, start: usize, end: usize) -> bool {
        let mut words = self.draft[start..end].split(|c: char| c.is_ascii_digit());
        let plural = words.next().is_some_and(is_plural);
        let follows = |pattern: &str| pyre::re(pattern, 0).match_at(self.draft, end).is_some();
        follows(&format!(r"\s+{MONTH}")) || (!plural && follows(COUNTED))
    }

    /// Where the list from `start` to `end` ends without a last number that is no
    /// section's.
    fn without_count(&self, start: usize, end: usize) -> Option<usize> {
        let last = pyre::re(&format!(r"{LIST_SEPARATOR}\d+\Z"), 0);
        let found = last.search(&self.draft[start..end])?;
        self.is_count(start, end)
            .then(|| start + found.get(0).expect("group 0").start())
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
        let rulings = self.consumed.clone();
        for (start, mut item) in citations_with_spans(self.draft) {
            // A paragraph of a ruling.
            if rulings.iter().any(|&(a, b)| (a..b).contains(&start)) {
                continue;
            }
            // `**section 8-1** of the ITAA 1997`
            if item.2.is_none()
                && self.draft[item.4..].starts_with('*')
                && let Some(title) = self.title_after(item.4, "").filter(|title| title.direct)
            {
                (item.2, item.4) = (title.act, title.end);
            }
            let end = item.4;
            let mut in_range = to.match_at(self.draft, end).is_some();
            let mut act_trailing = true;
            // `this Act` and a Schedule are titles too, though they give no name.
            let titled = pyre::re(r"\s(?:of|in)\s", 0).search(&self.draft[start..end]);
            if item.2.is_none() && titled.is_none() {
                let range = self.range_after(start, end);
                in_range |= range.is_some();
                if self.without_count(start, end).is_none()
                    && let Some((from, act)) = self.known_act_before(start)
                    && self.is_source(from, start, range.unwrap_or(end))
                {
                    item.2 = Some(act);
                    act_trailing = false;
                }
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
            let end = self
                .without_count(whole.start(), whole.end())
                .unwrap_or(whole.end());
            if !self.is_consumed((whole.start(), end)) {
                let labels = &self.draft[found.name("labels").expect("labels").start()..end];
                let keyword = found.name("kw").expect("kw").as_str();
                self.short_form((whole.start(), end), keyword, labels);
            }
        }
    }

    /// The rest of a list after `at` and the title named at its end, as
    /// `citations_with_spans` reads them after a long form.
    fn title_after(&self, at: usize, labels: &str) -> Option<TitleAfter> {
        let pattern = list_rest_pattern()
            .replace(&format!(r"{KEYWORD}s?\s+"), &any_keyword())
            .replace("Schedule", r"Sch(?:edule|\.)?");
        let marked = &self.draft[at..];
        let at = at + marked.len() - marked.trim_start_matches('*').len();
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
        // Nor does `in this case`.
        let this =
            format!(r"\bthis\s+(?!(?:{SOURCE_WORDS}|{PROVISIONS}|(?i:{DOCUMENTS}))\b)[a-z]+\Z");
        if act.is_none() && pyre::re(&this, 0).search(&self.draft[at..end]).is_some() {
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
            act_in_doubt: false,
        };
        let before = self.known_act_before(start);
        let after = self.title_after(read_to, labels);
        let first = |(from, act)| ShortTitle {
            from,
            act: Some(act),
            act_trailing: false,
            ..bare.clone()
        };
        // Only a title straight after the numbers outranks one straight before them.
        if !after.as_ref().is_some_and(|title| title.direct)
            && let Some((from, act)) = &before
            && self.is_source(*from, start, read_to)
        {
            return first((*from, act.clone()));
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
        let beside = format!(r"[*_]*[ \t]+\(?(?:the\s+)?[*_]*(?P<act>{NAME}|[A-Z]*TAA\s+{YEAR})");
        if let Some(found) = pyre::re(&beside, 0).match_at(self.draft, read_to) {
            let name = found.name("act").expect("act");
            return ShortTitle {
                read_to: name.end(),
                end: name.end(),
                act: Some(single_spaced(name.as_str())),
                ..bare
            };
        }
        if before.is_some() {
            return ShortTitle {
                act_in_doubt: true,
                ..bare
            };
        }
        self.other_act_before(start).map_or(bare.clone(), first)
    }

    /// Whether the short form from `start` to `end`, which names no Act, is ordinary text:
    /// `paras 5-7 below`, `Div 1 footballers`, `5 s 3 times`, `the SS 396`, `class S 4 shares`
    /// or `The lease says otherwise (s 8)`.
    fn is_no_citation(&self, (start, end): Span, keyword: &str, labels: &str) -> bool {
        let follows = |pattern: &str| pyre::re(pattern, 0).match_at(self.draft, end).is_some();
        if is_plain_paragraph(&self.draft[start..end]) {
            return true;
        }
        if labels.contains(|c: char| c == '(' || c.is_ascii_uppercase())
            || labels.contains(['-', '‐', '‑'])
        {
            return false;
        }
        let before = &self.draft[start_of_last(&self.draft[..start], 100)..start];
        let precedes = |pattern: &str| pyre::re(pattern, 0).search(before).is_some();
        if matches!(keyword, "S" | "SS") {
            let source = format!(
                r"\s+(?:of|in|under)\s+(?:the\s+|this\s+|that\s+)?(?:[\w'’()-]+\s+){{0,6}}?(?=[A-Z])(?i:{SOURCE_WORDS})\b"
            );
            let subject =
                keyword == "S" && precedes(r"(?:\A|[.!?:;]\s|\n)\s*\Z") && follows(CLAUSE_VERB);
            return !subject && !follows(&source);
        }
        let lower = keyword.to_lowercase();
        let seconds = precedes(r"(?<!\d)\d{1,3}\s+\Z")
            && !precedes(
                r"(?i:\b(?:sch(?:edule)?|p(?:ar)?t|ch(?:apter)?|(?:sub)?div(?:ision)?)\.?)\s+\d+\s+\Z",
            );
        let document = format!(
            r"\b(?i:{DOCUMENTS})(?:\s+(?:also\s+)?(?:says?|provides?|states?|requires?|allows?|permits?|gives?)\b(?:(?!\b(?:under|by|Act)\b)[^.;:!?\n()])*)?\s*\(\Z"
        );
        lower.contains("div") || seconds || (precedes(&document) && follows(r"\s*\)"))
    }

    fn short_form(&mut self, (start, labels_end): Span, keyword: &str, labels: &str) {
        let draft = self.draft;
        let range = self.range_after(start, labels_end);
        let read_to = range.unwrap_or(labels_end);
        let keyword = keyword.trim_end().trim_end_matches('.');
        if names_no_statute(&draft[read_to..]) {
            return;
        }
        let title = self.short_title(start, read_to, labels);
        if title.act.is_none() && title.end == read_to {
            let after = format!(r"[*_]*\s+(?:(?:of|in)\s+)?(?:the\s+)?\(?{INITIALS}");
            if let Some(found) = pyre::re(&after, 0).match_at(draft, read_to) {
                let end = found.get(0).expect("group 0").end();
                return self.unread((start, end), UNKNOWN_ACT);
            }
            if !title.act_in_doubt
                && let Some(from) = self.initials_before(start)
            {
                return self.unread((from, read_to), UNKNOWN_ACT);
            }
            if !title.act_in_doubt && self.is_no_citation((start, read_to), keyword, labels) {
                self.consumed.push((start, read_to));
                return;
            }
        }
        if is_plain_paragraph(&draft[start..read_to]) && (title.act_in_doubt || !title.act_trailing)
        {
            return self.unread((start, read_to), PARAGRAPH);
        }
        self.consumed.push((title.from, title.read_to));
        // `canonical_citation` knows each keyword's singular, and `subs` and `ss`.
        let keyword = keyword.to_lowercase();
        let keyword = match keyword.strip_suffix('s') {
            _ if keyword.starts_with("sect") || keyword.starts_with('§') => "s",
            Some(singular) if singular.len() > 1 && singular != "sub" => singular,
            _ => &keyword,
        };
        // Any title makes the whole list readable; the one cited replaces it below.
        let numbers = format!("{}{}", labels.replace('&', " and "), title.rest);
        let read = canonical_citation(&format!("{keyword} {numbers} of ITAA 1997"))
            .map_or_else(Vec::new, |text| citations_with_spans(&text));
        let cut_short = label_count(&numbers) > read.len();
        for (_, (kind, key, ..)) in read {
            self.out.push(Scanned {
                start: title.from,
                end: title.end,
                found: Found::Citation {
                    in_range: range.is_some(),
                    act_trailing: title.act_trailing,
                    item: (kind, key, title.act.clone(), String::new(), title.end),
                },
            });
        }
        if cut_short {
            self.unread((title.from, title.read_to), CUT_SHORT);
        }
    }

    /// A provision word and a number no other pattern reads (`s 4.2`, `ss 8-1-8-5` or `s
    /// 999a`), if an Act is named beside it or it ends as only a section's number does.
    fn unknown_forms(&mut self) {
        let pattern =
            format!(r"(?:\b{KEYWORD}s?\s+|{SHORT})\d(?:[\w.‐‑−/-]*\w)?(?:\([^()\s]{{1,6}}\))*");
        let title = format!(r"[*_]*\s+(?:of|in)\s+(?:the\s+)?[*_]*(?:{NAME}|{INITIALS})");
        for found in pyre::re(&pattern, 0).captures_iter(self.draft) {
            let whole = found.get(0).expect("group 0");
            let (start, end) = (whole.start(), whole.end());
            if self.is_consumed((start, end)) || names_no_statute(&self.draft[end..]) {
                continue;
            }
            let before = self
                .known_act_before(start)
                .or_else(|| self.other_act_before(start))
                .map(|(from, _)| from)
                .or_else(|| self.initials_before(start));
            let after = pyre::re(&title, 0).match_at(self.draft, end);
            let hyphen = "[-‐‑]";
            let section = format!(
                r"(?:ss?|(?i:sect?s?|(?:sub)?sections?|subs|subsecs?|§§?))\.?\s+\d+[A-Z]*(?:(?:{hyphen}\d+[A-Z]*)?[a-z]|(?:{hyphen}\d+[A-Z]*){{2,}})(?:\([^()\s]{{1,6}}\))*"
            );
            if let Some(after) = after {
                self.unread((start, after.get(0).expect("group 0").end()), UNKNOWN_FORM);
            } else if let Some(from) = before {
                self.unread((from, end), UNKNOWN_FORM);
            } else if pyre::fullmatch(&section, 0, whole.as_str()) {
                self.unread((start, end), UNKNOWN_FORM);
            }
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
    let marked = with_asterisks(draft, r"(?<![A-Za-z0-9])_+|_+(?![A-Za-z0-9_])");
    let mut scanner = Scanner {
        draft,
        marked: &marked,
        names,
        consumed: Vec::new(),
        out: Vec::new(),
    };
    // A year after `IT` is a ruling's number unless a noun follows (`IT 2000 staff`).
    let year = r"(?:19|20)\d{2}";
    let ruling = format!(
        r"(?<![A-Za-z0-9'’.])(?:(?:(?:PS\s+LA|PS\s+GA|GSTR|GSTD|SMSFRB?|SMSFD|PCG|LCR|SGR|SGD|FTR|TR|TD)\s+\d{{2,4}}|(?:MT|CR|PR|ER|TA|ID|IT)\s+(?:9\d|{year}))/D?\d+[A-Z0-9]*|IT\s+(?:(?!{year}\s+[a-z])|(?=\d{{4}}(?:{CLAUSE_VERB}|\s+(?:and|or|of|in|at|on|to|for|as|which|that|says|states|deals|the|this|it|we|you|an?|if|when|where|but|so)\b)))\d{{3,4}})\b"
    );
    let paragraph = r"\d+[A-Z]?(?:\([0-9A-Za-z]{1,6}\))*";
    scanner.unread_matches(
        &format!(
            r"(?:(?:\b{KEYWORD}s?\s+|{SHORT}){paragraph}(?:(?:{LIST_SEPARATOR}|\s+to\s+|\s*[-–—]\s*){paragraph})*\s+(?:of|in)\s+(?:the\s+)?(?:(?:[A-Z][a-z]+\s+){{0,3}}(?:Ruling|Determination|Guideline)\s+)?)?{ruling}"
        ),
        "ATO ruling or guidance citation is not checked against section rows",
    );
    scanner.long_forms();
    scanner.long_lists_cut_short();
    scanner.short_forms();
    scanner.unknown_forms();
    let number = r"\d+[A-Z]?(?:[.-]\d+[A-Z]?)*(?:\([0-9A-Za-z]{1,6}\))*";
    scanner.unread_matches(
        &format!(
            r"(?<![A-Za-z0-9'’.])[Rr]eg(?:ulation)?s?\.?\s+(?!{YEAR}){number}(?:{LIST_SEPARATOR}{number})*(?:\s+(?:of|in)\s+(?:the\s+)?{NAME})?"
        ),
        "regulation citation is not checked against section rows",
    );
    let mut out = scanner.out;
    out.sort_by_key(|c| (c.start, c.end));
    out
}
