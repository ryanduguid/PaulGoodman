// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Draft scanner for `search cite-check`.
//!
//! `Patterns::start` finds everything with the shape of a citation: a provision word before
//! a number, or an ATO ruling's prefix. Each is read with every number joined to it, and
//! each number ends in one [`Found`]: a citation, text that could not be read, or text
//! skipped because the words beside it show that it is something else. A rule here may
//! move a number from one to another. None may drop it.
mod source;

use std::sync::Arc;

use super::cite_patterns::Patterns;
use super::{FoundCitation, SUBDIVISION, hyphenated_label, section_key};
use crate::pyre::{self, Caps, Re};
use source::{Source, choose};

const UNKNOWN_ACT: &str = "Act abbreviation is not recognised";
const UNKNOWN_FORM: &str = "citation form could not be read";
const CUT_SHORT: &str = "a number in this list could not be read";
const NO_WORD: &str = "a number after a title, with no word such as `section` before it";
const PARAGRAPH: &str = "a paragraph number alone may be of a document about the Act";
const PART: &str = "a subsection or paragraph with no section number";
const CLAUSE: &str = "clause and item citations are not checked against section rows";
const REGULATION: &str = "regulation citation is not checked against section rows";
const RULING: &str = "ATO ruling or guidance citation is not checked against section rows";

const DOCUMENT: &str = "of a document that is not legislation";
const DATE: &str = "a date";
const COUNT: &str = "a count or an amount of time";
const LIST_NUMBER: &str = "numbers an item of the draft's own list";
const TITLE_YEAR: &str = "the year in a regulation's name";

/// How far a pattern looks past where it starts, in bytes, before it is given the whole
/// draft. It keeps the time a scan takes in line with the draft's length.
const WINDOW: usize = 2_000;
/// How far back a list is searched for provisions that share the title at its end.
const MAX_SHARED: usize = 20;
/// The longest list, in bytes, that each of its citations quotes whole.
const MAX_QUOTED: usize = 1_000;

type Span = (usize, usize);

/// Citation-like text from a draft.
pub(super) struct Scanned {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) found: Found,
}

pub(super) enum Found {
    Citation {
        in_range: bool,
        /// Whether the title was named after the provision, so that the item's end is its
        /// name's.
        act_trailing: bool,
        item: FoundCitation,
    },
    /// It could not be checked.
    Unread(&'static str),
    /// It is no citation of legislation.
    Skipped(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Section,
    Paragraph,
    Division,
    Clause,
    Regulation,
    Ruling,
}

struct Number {
    at: Span,
    /// Where its label ends, if it is one a section or Division can have.
    label_end: Option<usize>,
    in_range: bool,
}

/// A provision word and the numbers that follow it, as `ss 8-1, 8-5 and 8-10`.
struct Group {
    start: usize,
    end: usize,
    class: Class,
    /// `s`, `sections` or the like, with no full stop.
    word: String,
    /// Whether only `and` or `or` stands between it and the group before it.
    joined: bool,
    numbers: Vec<Number>,
}

/// Groups that joiners such as `and` link, and what ended them if it is no citation.
struct Chain {
    groups: Vec<Group>,
    skipped: Option<(Span, &'static str)>,
}

/// What follows a joiner.
enum Next {
    Group(Group),
    Number(Number),
    /// A `(2)` that belongs to the number before it, up to where this ends.
    Part(usize),
    Skipped(usize, &'static str),
    Nothing,
}

/// A match and where the text it was found in starts.
struct Hit<'a> {
    caps: Caps<'a>,
    base: usize,
}

struct Scanner<'a, F> {
    draft: &'a str,
    re: Arc<Patterns>,
    /// The longest held title or listed abbreviation that a text ends with.
    names: F,
    /// Where the last citation, with its title, ends.
    taken: usize,
    out: Vec<Scanned>,
}

pub(super) fn single_spaced(text: &str) -> String {
    crate::py::split_whitespace(text).join(" ")
}

/// `draft` with `*` for each `_` that marks emphasis, as in `_s 8-1_`. No pattern reads a
/// `*` as part of a word or number, and every byte keeps its place.
pub(super) fn marked(draft: &str) -> String {
    let emphasis = r"(?<![A-Za-z0-9])_+|_+(?![A-Za-z0-9_])";
    pyre::re(emphasis, 0).sub_with(draft, |found| {
        found.get(0).expect("group 0").as_str().replace('_', "*")
    })
}

/// Where the last `count` characters of `text` that are not whitespace begin.
fn start_of_last(text: &str, count: usize) -> usize {
    text.char_indices()
        .rev()
        .filter(|(_, c)| !c.is_whitespace())
        .nth(count.saturating_sub(1))
        .map_or(0, |(at, _)| at)
}

fn boundary_before(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// How far past `at` a pattern first looks in `text`.
pub(super) fn window_end(text: &str, at: usize) -> usize {
    boundary_before(text, text.len().min(at + WINDOW))
}

impl Hit<'_> {
    fn end(&self) -> usize {
        self.base + self.caps.get(0).expect("group 0").end()
    }

    fn span(&self, name: &str) -> Option<Span> {
        let found = self.caps.name(name)?;
        Some((self.base + found.start(), self.base + found.end()))
    }

    fn text(&self, name: &str) -> &str {
        self.caps.name(name).map_or("", |found| found.as_str())
    }
}

impl Class {
    fn of(word: &str) -> Class {
        let word = word.to_lowercase();
        let word = word.strip_prefix("sub").unwrap_or(&word);
        match word.trim_start_matches('-').chars().next() {
            Some('p') => Class::Paragraph,
            Some('d') => Class::Division,
            Some('c' | 'i') => Class::Clause,
            Some('r') => Class::Regulation,
            _ => Class::Section,
        }
    }
}

impl Group {
    /// Whether the provision word is plural, as `ss` and `sections` are.
    fn is_plural(&self) -> bool {
        let word = self.word.to_lowercase();
        word == "§§" || (word.ends_with('s') && !matches!(&*word, "s" | "subs" | "sub-s"))
    }

    fn push(&mut self, number: Number) {
        self.end = number.at.1;
        self.numbers.push(number);
    }

    /// Carry the last number on to `end`.
    fn extend(&mut self, end: usize, in_range: bool) {
        self.end = end;
        let last = self.numbers.last_mut().expect("a group has a number");
        last.at.1 = end;
        last.in_range |= in_range;
    }

    /// The kind and key of `number`, if this group's provision can have it.
    fn provision(&self, draft: &str, number: &Number) -> Option<(String, String)> {
        let label = &draft[number.at.0..number.label_end?];
        let key = section_key(label.split('(').next().unwrap_or(label));
        let lettered = pyre::fullmatch(SUBDIVISION, 0, &key);
        let whole = !label.contains('(');
        let sub = self.word.to_lowercase().starts_with("sub");
        let (kind, fits) = match self.class {
            Class::Division if sub => ("subdivision", lettered && whole),
            Class::Division => ("division", whole && !key.contains('-')),
            _ => ("section", !lettered),
        };
        fits.then(|| (kind.to_string(), key))
    }

    /// Whether `other` numbers its sections as this group does.
    fn numbered_like(&self, other: &Group, draft: &str) -> bool {
        let first = |g: &Group| hyphenated_label(&draft[g.numbers[0].at.0..g.numbers[0].at.1]);
        self.class == other.class && first(self) == first(other)
    }

    /// Why the whole group is unread, if it is.
    fn unread(&self, draft: &str, source: &Source) -> Option<&'static str> {
        let text = &draft[self.start..self.end];
        let named_after = matches!(source, Source::After { act: Some(_), .. });
        match self.class {
            _ if matches!(source, Source::Initials(_)) => Some(UNKNOWN_ACT),
            Class::Ruling => Some(RULING),
            Class::Regulation => Some(REGULATION),
            Class::Clause => Some(CLAUSE),
            _ if draft[self.numbers[0].at.0..].starts_with('(') => Some(PART),
            Class::Paragraph if !named_after && !text.contains('(') => Some(PARAGRAPH),
            _ => None,
        }
    }
}

impl<'a, F: Fn(&str) -> Option<String>> Scanner<'a, F> {
    /// `pattern` matched at `at`. Only a match that reaches the end of the window is
    /// tried again on the whole draft.
    fn at(&self, pattern: &Re, at: usize) -> Option<Hit<'a>> {
        let base = boundary_before(self.draft, at.saturating_sub(32));
        let stop = window_end(self.draft, at);
        let hit = |stop: usize| {
            let caps = pattern.match_at(&self.draft[base..stop], at - base)?;
            Some(Hit { caps, base })
        };
        hit(stop).and_then(|found| match found.end() {
            end if end == stop && stop < self.draft.len() => hit(self.draft.len()),
            _ => Some(found),
        })
    }

    fn end_at(&self, pattern: &Re, at: usize) -> Option<usize> {
        self.at(pattern, at).map(|found| found.end())
    }

    fn push(&mut self, (start, end): Span, found: Found) {
        self.out.push(Scanned { start, end, found });
    }

    fn run(mut self) -> Vec<Scanned> {
        let patterns = self.re.clone();
        let mut from = 0;
        for found in patterns.start.captures_iter(self.draft) {
            let hit = Hit {
                caps: found,
                base: 0,
            };
            let start = hit.caps.get(0).expect("group 0").start();
            if start < from {
                continue;
            }
            let group = match hit.span("ruling") {
                Some(at) => self.ruling(start, at),
                None => self.group(hit, start),
            };
            let mut next = Some(self.chain(group));
            while let Some(chain) = next {
                (from, next) = self.resolve(chain);
            }
        }
        self.out
    }

    fn ruling(&self, start: usize, at: Span) -> Group {
        Group {
            start,
            end: at.1,
            class: Class::Ruling,
            word: String::new(),
            joined: false,
            numbers: vec![Number {
                at,
                label_end: None,
                in_range: false,
            }],
        }
    }

    /// Whether `head` introduces a bracketed part, as `subsection (2)` does.
    fn is_part(&self, head: &Hit<'_>) -> bool {
        let word = head.text("word");
        let sub = word.to_lowercase().starts_with("sub") || Class::of(word) == Class::Paragraph;
        let bracketed = sub && head.text("gap").ends_with('(');
        bracketed && self.end_at(&self.re.part, head.end() - 1).is_some()
    }

    /// The group whose word and gap `head` found, with its first number.
    fn group(&self, mut head: Hit<'a>, start: usize) -> Group {
        // `subsection (2) of section 8-1` cites section 8-1.
        while self.is_part(&head)
            && let Some(whole) = self.at(&self.re.part_of, head.end() - 1)
        {
            head = whole;
        }
        let word = head.text("word").to_string();
        let class = Class::of(&word);
        let at = head.end() - usize::from(self.is_part(&head));
        let plain = |c: char| c.is_whitespace() || matches!(c, '*' | '.');
        let number = self.number(at, class, head.text("gap").chars().all(plain));
        Group {
            start,
            end: number.at.1,
            class,
            word,
            joined: false,
            numbers: vec![number],
        }
    }

    fn number(&self, at: usize, class: Class, plain: bool) -> Number {
        let checked = matches!(class, Class::Section | Class::Paragraph | Class::Division);
        let label_end = self.end_at(&self.re.label, at).filter(|_| plain && checked);
        let end = label_end.or_else(|| self.end_at(&self.re.token, at));
        let mut end = end.expect("a number starts here");
        if !plain && !self.draft[at..].starts_with('(') {
            end = self.end_at(&self.re.closed, end).unwrap_or(end);
        }
        Number {
            at: (at, end),
            label_end,
            in_range: false,
        }
    }

    /// `group` and every number joined to it.
    fn chain(&self, group: Group) -> Chain {
        let mut groups = vec![group];
        loop {
            let last = groups.last_mut().expect("a chain has a group");
            if let Some(end) = self.end_at(&self.re.following, last.end) {
                last.extend(end, true);
                continue;
            }
            if let Some(end) = self.end_at(&self.re.spaced_part, last.end) {
                last.extend(end, false);
                continue;
            }
            let joiner = self.at(&self.re.joiner, last.end);
            let Some(joiner) = joiner.filter(|j| j.text("joiner").matches('\n').count() < 2) else {
                break;
            };
            let range = joiner.span("range").is_some();
            match self.next(&joiner, last) {
                Next::Group(group) if range => last.extend(group.end, true),
                Next::Number(number) if range => last.extend(number.at.1, true),
                Next::Group(group) => groups.push(group),
                Next::Number(number) => last.push(number),
                Next::Part(end) => last.extend(end, false),
                Next::Skipped(end, reason) => {
                    let skipped = Some(((joiner.end(), end), reason));
                    return Chain { groups, skipped };
                }
                Next::Nothing => break,
            }
        }
        Chain {
            groups,
            skipped: None,
        }
    }

    /// What stands after `joiner`, which follows `group`.
    fn next(&self, joiner: &Hit<'_>, group: &Group) -> Next {
        let at = joiner.end();
        if let Some(head) = self.at(&self.re.head, at) {
            if self.is_part(&head) && self.at(&self.re.part_of, head.end() - 1).is_none() {
                let parts = self.end_at(&self.re.token, head.end() - 1);
                return Next::Part(parts.expect("a part starts here"));
            }
            let mut next = self.group(head, at);
            next.joined = joiner.span("and").is_some();
            return Next::Group(next);
        }
        if let Some((end, reason)) = self.other_number(joiner, group) {
            return Next::Skipped(end, reason);
        }
        if let Some(end) = self.end_at(&self.re.part, at) {
            return Next::Part(end);
        }
        match self.at(&self.re.opened, at) {
            Some(open) => {
                let plain = open.text("open").is_empty();
                Next::Number(self.number(open.end(), group.class, plain))
            }
            None => Next::Nothing,
        }
    }

    /// Where the number after `joiner` ends and what it is, if the text beside it shows
    /// that it is no provision's: `s 8, 10 May 2026` and `s 8 and 5 clients`.
    fn other_number(&self, joiner: &Hit<'_>, group: &Group) -> Option<(usize, &'static str)> {
        let at = joiner.end();
        if let Some(end) = self.end_at(&self.re.date, at) {
            return Some((end, DATE));
        }
        if joiner.span("dash").is_some()
            && let Some(end) = self.end_at(&self.re.year, at)
        {
            return Some((end, DATE));
        }
        if !group.is_plural()
            && let Some(end) = self.end_at(&self.re.count, at)
        {
            return Some((end, COUNT));
        }
        let listed = joiner.text("joiner").contains('\n') && !joiner.text("stop").is_empty();
        let end = self.end_at(&self.re.list_number, at).filter(|_| listed)?;
        self.follows_list_number(group.start, &self.draft[at..end])
            .then_some((end, LIST_NUMBER))
    }

    /// Whether the line that `at` is on starts with the number before `marker`, as `1.`
    /// comes before `2.`.
    fn follows_list_number(&self, at: usize, marker: &str) -> bool {
        let line = self.draft[..at]
            .rfind('\n')
            .map_or(0, |newline| newline + 1);
        let number = |text: &str| -> Option<u32> {
            let digits = text.trim_start().split(['.', ')']).next()?;
            digits.parse().ok()
        };
        let first = number(&self.draft[line..at]);
        first.is_some_and(|n| Some(n + 1) == number(marker))
    }

    /// Report each group of `chain`. Returns where the scan goes on, and the chain of a
    /// ruling that the last group is a paragraph of.
    fn resolve(&mut self, chain: Chain) -> (usize, Option<Chain>) {
        let Chain { groups, skipped } = chain;
        let (start, end) = (groups[0].start, groups[groups.len() - 1].end);
        if let Some((mut end, reason)) = self.no_citation(&groups[0]) {
            self.push((start, end), Found::Skipped(reason));
            // The scan finds any later group again by its own word.
            if groups.len() == 1
                && let Some((span, reason)) = skipped
            {
                self.push(span, Found::Skipped(reason));
                end = span.1;
            }
            return (end, None);
        }
        let (mut before, comma) = self.source_before(start, end);
        let after = match groups[groups.len() - 1].class {
            Class::Ruling => Source::Unnamed,
            _ => self.source_after(end, &before, comma),
        };
        let shared = self.first_sharing(&groups, &after);
        if comma && shared > 0 && matches!(after, Source::After { .. }) {
            // `Under the X Act, s 5, and s 8 of the Y Act` may give the Y Act both.
            before = Source::Doubtful;
        }
        for (i, group) in groups.iter().enumerate() {
            if i == shared
                && let Source::Ruling(at) = after
            {
                let ruling = self.ruling(group.start, at);
                return (at.1, Some(self.chain(ruling)));
            }
            let first = if i == 0 { &before } else { &Source::Unnamed };
            let after = if i < shared { &Source::Unnamed } else { &after };
            let last = i + 1 == groups.len();
            let source = choose(first, after, last, group.numbers.len() > 1);
            self.report(group, source);
        }
        self.taken = match after {
            Source::After { end, .. } | Source::Document(end) | Source::Initials((_, end)) => end,
            _ => end,
        };
        let from = skipped.map_or(self.taken, |((_, end), _)| end);
        if let Some((span, reason)) = skipped {
            self.push(span, Found::Skipped(reason));
        }
        (self.strays(from), None)
    }

    /// Report the numbers that a list goes on with after a title. Returns where they end.
    fn strays(&mut self, mut from: usize) -> usize {
        while let Some(stray) = self.at(&self.re.stray, from) {
            from = stray.end();
            let number = stray.span("number").expect("number");
            self.push(number, Found::Unread(NO_WORD));
        }
        from
    }

    /// Where `group` ends and what it is, if its only number is no provision's.
    fn no_citation(&self, group: &Group) -> Option<(usize, &'static str)> {
        let [number] = &group.numbers[..] else {
            return None;
        };
        if let Some(end) = self.end_at(&self.re.own_count, group.start) {
            return Some((end, COUNT));
        }
        let lead = &self.draft[start_of_last(&self.draft[..group.start], 40)..group.start];
        if self.re.title_lead.search(lead).is_some()
            && let Some(end) = self.end_at(&self.re.title_year, group.start)
        {
            return Some((end, TITLE_YEAR));
        }
        // `agenda item 3`
        let unchecked = matches!(group.class, Class::Clause | Class::Paragraph);
        (unchecked && self.re.document_lead.search(lead).is_some())
            .then_some((number.at.1, DOCUMENT))
    }

    /// The first of `groups` that the source `after` the last of them is also the source
    /// of. Only `and` or `or` may join them. In `It applies to s 6 and s 7 of the X Act
    /// applies`, s 7 starts a clause of its own.
    fn first_sharing(&self, groups: &[Group], after: &Source) -> usize {
        let last = groups.len() - 1;
        let end = match after {
            Source::After { end, .. } | Source::Document(end) | Source::Ruling((_, end)) => *end,
            _ => return last,
        };
        if self.at(&self.re.clause_verb, end).is_some() {
            return last;
        }
        let shares = |i: &usize| {
            groups[i + 1].joined && groups[*i].numbered_like(&groups[i + 1], self.draft)
        };
        let earlier = (last.saturating_sub(MAX_SHARED)..last).rev();
        last - earlier.take_while(shares).count()
    }

    fn report(&mut self, group: &Group, source: &Source) {
        let (mut start, mut end) = (group.start, group.end);
        match source {
            Source::After { end: to, .. } | Source::Document(to) => end = *to,
            Source::Before { from, .. } if group.class != Class::Regulation => start = *from,
            Source::Initials((from, to)) => (start, end) = (start.min(*from), end.max(*to)),
            _ => {}
        }
        if matches!(source, Source::Document(_)) {
            return self.push((start, end), Found::Skipped(DOCUMENT));
        }
        if let Some(reason) = group.unread(self.draft, source) {
            return self.push((start, end), Found::Unread(reason));
        }
        let alone = group.numbers.len() == 1;
        let act = match source {
            Source::After { act, .. } => act.clone(),
            Source::Before { act, .. } => Some(act.clone()),
            _ => None,
        };
        for number in &group.numbers {
            let quoted = alone || end - start <= MAX_QUOTED;
            let Some((kind, key)) = group.provision(self.draft, number) else {
                let reason = if alone { UNKNOWN_FORM } else { CUT_SHORT };
                let span = if alone { (start, end) } else { number.at };
                self.push(span, Found::Unread(reason));
                continue;
            };
            let found = Found::Citation {
                in_range: number.in_range,
                act_trailing: !matches!(source, Source::Before { .. }),
                item: (kind, key, act.clone(), String::new(), end),
            };
            self.push(if quoted { (start, end) } else { number.at }, found);
        }
    }
}

/// Everything in `draft`, as `marked` gives it, with the shape of a citation, in its order.
/// `names` gives the longest title or abbreviation a text ends with.
pub(super) fn scan(draft: &str, names: impl Fn(&str) -> Option<String>) -> Vec<Scanned> {
    let scanner = Scanner {
        draft,
        re: Patterns::get(),
        names,
        taken: 0,
        out: Vec::new(),
    };
    scanner.run()
}
