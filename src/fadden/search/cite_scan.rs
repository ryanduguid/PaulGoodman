// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Draft scanner for `search cite-check`.
//!
//! A draft is read 1 sentence at a time. In a sentence that cites anything, a number that
//! `patterns::number` reads is listed once: as a section, if it has 1 of the shapes
//! `Sentence::source` accepts; as `skipped`, if it has 1 of the shapes in `Sentence::shape`;
//! and otherwise as `unread`. Digits in an Act's name are not listed, and a citation in a
//! form that no pattern reads is missed.
mod acts;
mod shapes;

use std::collections::BTreeMap;

use super::cite_patterns as patterns;
use super::{LABEL, SUBDIVISION, section_key};
use crate::{pyre, static_re};
use acts::{Act, acts};
use shapes::{Class, Number, is_plural, provision};

pub(super) const NO_ACT: &str = "the text does not clearly give it an Act";
const OPEN_ACT: &str = "a negative, a contrast or another Act leaves its Act open";
const UNKNOWN_FORM: &str = "citation form could not be read";
pub(super) const NO_WORD: &str = "a number with no word such as `section` before it";
const PARAGRAPH: &str = "a paragraph number alone may be of a document about the Act";
const PART: &str = "a subsection or paragraph with no section number";
const CLAUSE: &str = "clause and item citations are not checked against section rows";
const REGULATION: &str = "regulation citation is not checked against section rows";
const RULING: &str = "ATO ruling or guidance citation is not checked against section rows";

const DOCUMENT: &str = "of a document that is not legislation";

/// How far a pattern looks before or after a number, in bytes. It keeps the time a scan
/// takes in line with the draft's length.
const WINDOW: usize = 400;
/// The longest list, in bytes, that each of its citations quotes whole.
const MAX_QUOTED: usize = 1_000;

pub(super) type Span = (usize, usize);

/// A number of a draft, with the words that its entry quotes.
pub(super) struct Scanned {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) found: Found,
    /// Whether no provision word or ruling prefix comes before it.
    pub(super) bare: bool,
}

pub(super) enum Found {
    Section(Section),
    /// It could not be checked.
    Unread(&'static str),
    /// It is no citation of legislation.
    Skipped(&'static str),
}

pub(super) struct Section {
    pub(super) kind: &'static str,
    pub(super) key: String,
    pub(super) part: Option<String>,
    pub(super) source: Cited,
    /// Whether it is the first number of a range.
    pub(super) in_range: bool,
    /// Its own word and number, without the Act and the rest of its list.
    pub(super) own: Span,
    /// Where its list, and any Act named after it, ends.
    pub(super) end: usize,
}

#[derive(Clone)]
pub(super) enum Cited {
    Named(String),
    /// No Act is beside it. The caller decides whether `--title` stands in.
    Unnamed,
    /// 2 Acts are named for it.
    Two,
}

/// A provision word and the numbers of its list. How closely an Act beside it is tied to it
/// is a rank: 3 for `of`, `in`, `under` or a bracket, 2 for a space and 1 for a comma.
struct Group {
    /// The place in the sentence's numbers of each number, and of the last one of its range.
    numbers: Vec<(usize, Option<usize>)>,
    end: usize,
    before: Option<(usize, u8)>,
    after: Option<(usize, u8)>,
}

struct GroupMeta {
    class: Class,
    document: Option<usize>,
    source: Result<Cited, &'static str>,
    part: Option<String>,
    container_end: Option<usize>,
    start: usize,
    end: usize,
}

struct Sentence<'a> {
    text: &'a str,
    names: &'a BTreeMap<String, String>,
    /// The item number that starts it, if it is an item of a list.
    marker: Option<Span>,
    acts: Vec<Act>,
    numbers: Vec<Number<'a>>,
    /// Years that the words before them show are dates.
    years: Vec<Span>,
    /// Where the first negative or contrast ends.
    contrast: usize,
    groups: Vec<Group>,
    /// Whether each Act is tied to a provision beside it.
    taken: Vec<bool>,
}

pub(super) fn single_spaced(text: &str) -> String {
    crate::py::split_whitespace(text).join(" ")
}

/// `draft` with `*` for each `_` that marks emphasis, as in `_s 8-1_`, and spaces for the
/// return of a Windows line break and for a byte-order mark. No pattern reads a `*` as part
/// of a word or number, and every byte keeps its place.
pub(super) fn marked(draft: &str) -> String {
    let emphasis = r"(?<![A-Za-z0-9])_+|_+(?![A-Za-z0-9_])";
    let read = pyre::re(emphasis, 0).sub_with(draft, |found| found[0].replace('_', "*"));
    let read = read.replace("\r\n", "\n ");
    match read.strip_prefix('\u{feff}') {
        Some(rest) => format!("   {rest}"),
        None => read,
    }
}

/// Where the last `count` characters of `text` that are not whitespace begin.
fn start_of_last(text: &str, count: usize) -> usize {
    text.char_indices()
        .rev()
        .filter(|(_, c)| !c.is_whitespace())
        .nth(count.saturating_sub(1))
        .map_or(0, |(at, _)| at)
}

/// The text up to `at`, as far back as a pattern looks.
fn before(text: &str, at: usize) -> &str {
    let mut from = at.saturating_sub(WINDOW);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    &text[from..at]
}

/// The text from `at`, as far on as a pattern looks.
fn after(text: &str, at: usize) -> &str {
    let mut to = text.len().min(at + WINDOW);
    while !text.is_char_boundary(to) {
        to -= 1;
    }
    &text[at..to]
}

/// Where `pattern` ends if it matches at the start of `text`.
fn matched(pattern: &pyre::Re, text: &str) -> Option<usize> {
    Some(pattern.match_at(text, 0)?.get(0)?.end())
}

/// `pattern`, which ends in `\Z`, on a `link` between 2 parts of a citation. A long one is
/// none, so that a scan reads the text between them once.
fn whole<'t>(pattern: &pyre::Re, link: &'t str) -> Option<pyre::Caps<'t>> {
    (link.len() <= WINDOW).then(|| pattern.match_at(link, 0))?
}

/// What joins 2 numbers of a list, if `link` is all that stands between them.
fn joiner(link: &str) -> Option<pyre::Caps<'_>> {
    whole(static_re!(patterns::JOINER, 0), link)
}

/// `text` with `_` for each digit of an Act's own name, as those are no numbers of its.
fn masked(text: &str, acts: &[Act]) -> String {
    let mut masked = text.as_bytes().to_vec();
    for act in acts {
        let name = masked[act.start..act.end].iter_mut();
        name.filter(|byte| byte.is_ascii_digit())
            .for_each(|byte| *byte = b'_');
    }
    String::from_utf8(masked).expect("only digits changed")
}

/// Every number in `masked`, with its words from `text`.
fn numbers<'a>(text: &'a str, masked: &str) -> Vec<Number<'a>> {
    let pairs = [
        ("(", ")"),
        ("[", "]"),
        ("\"", "\""),
        ("“", "”"),
        ("‘", "’"),
        ("'", "'"),
    ];
    let read = |found: pyre::Caps<'_>| {
        let span = |name| found.name(name).map(|part| (part.start(), part.end()));
        let part = |name| span(name).map_or("", |(start, end)| &text[start..end]);
        let (word, gap) = (part("word"), part("gap"));
        let mut at = span("number")?;
        // An entry for `section (97)` quotes both brackets.
        let pair = pairs.iter().find(|(open, _)| gap.ends_with(open));
        let close = pair.filter(|(_, close)| text[at.1..].starts_with(close));
        at.1 += close.map_or(0, |(_, close)| close.len());
        let start = found.get(0)?.start();
        let ruling = found.name("ruling").is_some();
        Some(Number {
            at,
            start,
            word,
            gap,
            ruling,
        })
    };
    let found = static_re!(&patterns::number(), 0).captures_iter(masked);
    found.filter_map(read).collect()
}

impl<'a> Sentence<'a> {
    /// `text`, if it cites anything or `goes_on` with a list that did.
    fn read(
        text: &'a str,
        names: &'a BTreeMap<String, String>,
        marker: Option<Span>,
        goes_on: bool,
    ) -> Option<Self> {
        let acts = acts(text, names);
        let masked = masked(text, &acts);
        let numbers = numbers(text, &masked);
        let cites = goes_on
            || numbers.iter().any(|n| n.ruling || !n.word.is_empty())
            || acts.iter().any(|act| act.known);
        if !cites {
            return None;
        }
        let years = static_re!(&patterns::years(), 0).captures_iter(&masked);
        let years = years.filter_map(|found| found.name("years").map(|f| (f.start(), f.end())));
        let contrast = static_re!(patterns::CONTRAST, 0).search(text);
        let contrast = contrast.and_then(|found| found.get(0));
        let mut sentence = Sentence {
            text,
            names,
            marker,
            taken: vec![false; acts.len()],
            acts,
            numbers,
            years: years.collect(),
            contrast: contrast.map_or(usize::MAX, |found| found.end()),
            groups: Vec::new(),
        };
        let sections = (0..sentence.numbers.len()).filter(|&i| {
            !sentence.numbers[i].word.is_empty() && sentence.shape(i, false).is_none()
        });
        sentence.groups = sections.map(|i| sentence.group(i)).collect();
        for group in &sentence.groups {
            let before = group.before;
            let before = before.filter(|&(act, rank)| rank > 1 || sentence.opens(act));
            for (act, _) in [before, group.after].into_iter().flatten() {
                sentence.taken[act] = true;
            }
        }
        Some(sentence)
    }

    /// The provision word of number `first` and the numbers that belong to it. After a
    /// singular word, or after the `and` that a list ends with, a number belongs only if it
    /// has a letter or a hyphen or an Act follows it.
    fn group(&self, first: usize) -> Group {
        let word = self.numbers[first].word;
        let mut open = is_plural(word);
        let mut group = Group {
            numbers: vec![(first, None)],
            end: self.numbers[first].at.1,
            before: self.act_before(self.numbers[first].start),
            after: self.act_after(self.numbers[first].at.1),
        };
        let mut next = first + 1;
        while group.after.is_none() {
            let from = group.end + self.notes(group.end);
            while self.numbers.get(next).is_some_and(|n| n.at.0 < from) {
                next += 1;
            }
            let Some(number) = self.numbers.get(next) else {
                break;
            };
            // `s 97 (Taxation Ruling) 2022/1` has a ruling that starts inside the note.
            let link = self.text.get(from..number.start).and_then(joiner);
            let Some(link) = link.filter(|_| number.word.is_empty() && !number.ruling) else {
                break;
            };
            let (at, label) = (number.at, &self.text[number.at.0..number.at.1]);
            let act = self.act_after(at.1);
            let shaped = matched(static_re!(patterns::SHAPED, 0), label).is_some();
            let belongs = open || shaped || (act.is_some() && group.before.is_none());
            let range = link.name("range").or_else(|| link.name("to")).is_some();
            let last = group.numbers.last_mut().expect("a group has a number");
            // `5 to 8 to 10` is not 1 range.
            if !belongs || self.shape(next, true).is_some() || (range && last.1.is_some()) {
                break;
            }
            if range {
                last.1 = Some(next);
            } else {
                group.numbers.push((next, None));
            }
            open &= link.name("last").is_none();
            (group.end, group.after) = (at.1, act);
            next += 1;
        }
        group
    }

    /// How long the notes after a number are.
    fn notes(&self, at: usize) -> usize {
        matched(static_re!(patterns::NOTES, 0), after(self.text, at)).unwrap_or(0)
    }

    /// Every number's entry: the provisions first, then whatever they leave.
    fn entries(&self) -> Vec<Scanned> {
        let mut out = Vec::new();
        let mut listed = vec![false; self.numbers.len()];
        for g in 0..self.groups.len() {
            self.provisions(g, &mut out, &mut listed);
        }
        self.rest(&mut out, &listed);
        out
    }

    /// The `Part` stated after `group` (for a `Division` group), and the byte span of any
    /// container link whose bare numbers belong to that container rather than stand alone.
    fn group_container(&self, is_division: bool, group: &Group) -> (Option<String>, Option<Span>) {
        let stars =
            self.text[group.end..].len() - self.text[group.end..].trim_start_matches('*').len();
        let after_stars = group.end + stars;
        let from = after_stars + self.notes(after_stars);
        if let Some((act, _)) = group.after {
            let to = self.acts[act].start;
            let Some(link) = self.text.get(from..to) else {
                return (None, None);
            };
            let part = is_division.then(|| super::cited_part(link)).flatten();
            return (part, Some((from, to)));
        }
        if !is_division {
            return (None, None);
        }
        let tail = after(self.text, from);
        let Some(found) = static_re!(&patterns::trailing_containers(), 0).match_at(tail, 0) else {
            return (None, None);
        };
        let whole = found.get(0).expect("group 0").end();
        let Some(part) = super::cited_part(&tail[..whole]) else {
            return (None, None);
        };
        (Some(part), Some((from, from + whole)))
    }

    fn mark_container_numbers(&self, span: Option<Span>, listed: &mut [bool]) {
        let Some((span_start, span_end)) = span else {
            return;
        };
        for (idx, number) in self.numbers.iter().enumerate() {
            if number.word.is_empty()
                && !number.ruling
                && number.at.0 >= span_start
                && number.at.1 <= span_end
            {
                listed[idx] = true;
            }
        }
    }

    /// Build one `Scanned` entry for provision item `(n, last)` of `group`.
    fn scanned_provision(
        &self,
        group: &Group,
        meta: &GroupMeta,
        item: (usize, Option<usize>),
        listed: &mut [bool],
    ) -> Scanned {
        let (n, last) = item;
        let first = &self.numbers[group.numbers[0].0];
        let number = &self.numbers[n];
        let label = &self.text[number.at.0..number.at.1];
        let provision = provision(meta.class, first.word, label);
        // An entry that quotes only a range leaves out its last number if a note between
        // the 2 holds another, which has its own entry.
        let judged = matches!(meta.source, Ok(Cited::Named(_) | Cited::Two)) && provision.is_some();
        let quoted = last.filter(|&last| last == n + 1 || judged);
        listed[n] = true;
        quoted.into_iter().for_each(|last| listed[last] = true);
        let to = quoted.map_or(number.at.1, |last| self.numbers[last].at.1);
        let own_end = if group.after.is_none() && to == group.end {
            meta.container_end.unwrap_or(to)
        } else {
            to
        };
        let own = (number.start, own_end);
        let found = match (&meta.source, provision) {
            _ if meta.document.is_some() => Found::Skipped(DOCUMENT),
            (Err(reason), _) => Found::Unread(reason),
            (_, None) => Found::Unread(UNKNOWN_FORM),
            (Ok(source), Some((kind, key))) => Found::Section(Section {
                kind,
                key,
                part: (kind == "division").then(|| meta.part.clone()).flatten(),
                source: source.clone(),
                in_range: last.is_some(),
                end: meta.end,
                own,
            }),
        };
        let (start, end) = match (&found, meta.document) {
            (Found::Section(_), _) if meta.end - meta.start <= MAX_QUOTED => (meta.start, meta.end),
            (Found::Skipped(_), Some(to)) if own.1 == group.end => (own.0, own.1 + to),
            _ => own,
        };
        Scanned {
            start,
            end,
            found,
            bare: false,
        }
    }

    /// An entry for each number of group `g`, which marks as `listed` the numbers it is for.
    fn provisions(&self, g: usize, out: &mut Vec<Scanned>, listed: &mut [bool]) {
        let group = &self.groups[g];
        let first = &self.numbers[group.numbers[0].0];
        let class = Class::of(first.word);
        let is_division =
            class == Class::Division && !first.word.to_ascii_lowercase().starts_with("sub");
        let document = self.of_document(class, group);
        let source = self.source(g);
        let (part, container_span) = self.group_container(is_division, group);
        if source.is_ok() && document.is_none() {
            self.mark_container_numbers(container_span, listed);
        }
        let container_end = container_span.map(|(_, span_end)| span_end);
        let meta = GroupMeta {
            class,
            document,
            source,
            part,
            container_end,
            start: group
                .before
                .map_or(first.start, |(act, _)| self.acts[act].start),
            end: group.after.map_or_else(
                || container_end.unwrap_or(group.end),
                |(act, _)| self.acts[act].end,
            ),
        };
        for &item in &group.numbers {
            out.push(self.scanned_provision(group, &meta, item, listed));
        }
    }

    /// Where `of the lease` after group `group` ends. The Act may be named elsewhere if one
    /// stands before the group, if a number of it has a hyphen, or if words go on after a section,
    /// as in `the assignment under s 97 of the lease was taxed`.
    fn of_document(&self, class: Class, group: &Group) -> Option<usize> {
        let numbers = group.numbers.iter();
        let mut numbers = numbers.flat_map(|&(n, last)| [Some(n), last].into_iter().flatten());
        let hyphened = |n: usize| {
            let (start, end) = self.numbers[n].at;
            self.text[start..end].contains(['-', '‐', '‑'])
        };
        let rest = after(self.text, group.end);
        let to = matched(static_re!(&patterns::of_document(), 0), rest)?;
        let ends = matched(static_re!(patterns::CLAUSE_END, 0), &rest[to..]).is_some();
        let whole = ends || !matches!(class, Class::Section | Class::Division);
        let open = group.before.is_some() || numbers.any(hyphened);
        (whole && !open).then_some(to)
    }

    /// An entry for each number that is not `listed` yet.
    fn rest(&self, out: &mut Vec<Scanned>, listed: &[bool]) {
        // Where the last entry here ends: `10 May 2026` is 1 entry.
        let mut covered = 0;
        for (i, number) in self.numbers.iter().enumerate() {
            if listed[i] || number.at.1 <= covered {
                continue;
            }
            let ((start, end), found) = match self.shape(i, false) {
                Some((span, reason)) => (span, Found::Skipped(reason)),
                None => ((number.start, number.at.1), Found::Unread(number.unread())),
            };
            covered = end;
            let bare = number.word.is_empty() && !number.ruling;
            out.push(Scanned {
                start,
                end,
                found,
                bare,
            });
        }
    }
}

/// The ends of `draft`'s sentences and the item number that starts the next one, if any. A
/// number that starts a line is an item's only if the line before it is blank or ends a
/// sentence, or if a line near it has the number before or after it. In a wrapped list,
/// `ss 97,\n999. Next`, it is a section.
fn sentence_ends(draft: &str) -> Vec<(Span, Option<Span>)> {
    let found = static_re!(&patterns::sentence_end(), 0).captures_iter(draft);
    let ends = found.map(|found| {
        let whole = found.get(0).expect("group 0");
        let marker = found.name("marker").map(|m| (m.start(), m.end()));
        ((whole.start(), whole.end()), marker)
    });
    let ends: Vec<_> = ends.collect();
    let value = |&(_, marker): &(Span, Option<Span>)| -> Option<u32> {
        let (start, end) = marker?;
        draft[start..end]
            .trim_end_matches(['.', ')'])
            .rsplit('.')
            .next()?
            .parse()
            .ok()
    };
    let values: Vec<u32> = ends.iter().filter_map(value).collect();
    let mut nth = 0;
    let is_item = |end: &(Span, Option<Span>)| {
        let Some(number) = value(end) else {
            return true;
        };
        nth += 1;
        let earlier = nth > 1 && values[nth - 2] + 1 == number;
        let later = values.get(nth).is_some_and(|&later| later == number + 1);
        let line = draft[..end.0.1].trim_end_matches([' ', '\t', '>']);
        let above = line
            .strip_suffix('\n')
            .unwrap_or(line)
            .trim_end_matches(|c: char| c.is_whitespace() && c != '\n');
        earlier || later || above.is_empty() || above.ends_with(['\n', '.', '!', '?', ':'])
    };
    ends.into_iter().filter(is_item).collect()
}

/// Every number in `draft`, as `marked` gives it, that a citing sentence holds, in order.
/// `names` holds the title of each Act in the index.
pub(super) fn scan(draft: &str, names: &BTreeMap<String, String>) -> Vec<Scanned> {
    let mut out: Vec<Scanned> = Vec::new();
    let (mut from, mut marker, mut goes_on) = (0, None, false);
    let last = ((draft.len(), draft.len()), None);
    for ((end, next), next_marker) in sentence_ends(draft).into_iter().chain([last]) {
        // The stop of `1.` ends no sentence.
        if marker.is_some_and(|marker: Span| end < marker.1) {
            continue;
        }
        let text = &draft[from..end.max(from)];
        if !text.trim().is_empty() {
            let own = marker.map(|(start, end): Span| (start - from, end - from));
            let sentence = Sentence::read(text, names, own, goes_on);
            // `ss 97,` at the end of a line goes on in the items below it.
            let open = static_re!(r"(?:[,:]|\b(?:and|or))\s*\Z", 0);
            let item = goes_on && draft[end..next].matches('\n').count() == 1;
            goes_on = sentence.is_some() && (item || open.is_match(before(text, text.len())));
            let entries = sentence.map_or(Vec::new(), |sentence| sentence.entries());
            out.extend(entries.into_iter().map(|entry| entry.moved(from)));
        }
        (from, marker) = (next, next_marker);
    }
    out.sort_by_key(|entry| entry.start);
    out
}

impl Scanned {
    /// The entry of a sentence that starts at `by` in the draft.
    fn moved(mut self, by: usize) -> Scanned {
        self.start += by;
        self.end += by;
        if let Found::Section(section) = &mut self.found {
            section.end += by;
            section.own = (section.own.0 + by, section.own.1 + by);
        }
        self
    }
}
