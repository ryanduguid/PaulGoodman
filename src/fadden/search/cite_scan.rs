// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Draft scanner for `search cite-check`.
//!
//! `Patterns::start` finds everything with the shape of a citation: a provision word before
//! a number, or an ATO ruling's prefix. Each is read with every number joined to it, and
//! each number ends in one [`Found`]: a citation, text that could not be read, or text
//! skipped because the words beside it show that it is something else. A rule here may
//! move a number from one to another. None may drop it.
mod group;
mod list;
mod source;

use std::sync::Arc;

use super::FoundCitation;
use super::cite_patterns::Patterns;
use crate::pyre::{self, Caps, Re};
use group::{Class, Group, Number};
use list::Chain;
use source::{Source, choose};

const UNKNOWN_ACT: &str = "Act abbreviation is not recognised";
const UNKNOWN_FORM: &str = "citation form could not be read";
const CUT_SHORT: &str = "a number in this list could not be read";
const NO_WORD: &str = "a number joined to a citation, with no word such as `section` before it";
const MAY_COUNT: &str = "a number that may be a section or may count the words after it";
const MAY_BE_DOCUMENT: &str = "may be of a document that is not legislation";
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
    /// Text passed over between the numbers of a list, such as a note in brackets. It may
    /// hold a citation of its own.
    notes: Vec<Span>,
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

    /// Whether this joiner is or ends with a word such as `and`, which comes before the last
    /// number of a list.
    fn ends_list(&self) -> bool {
        let joiner = self.text("joiner").trim();
        self.span("range").is_none() && !joiner.ends_with([',', ';', '('])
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
        // Where the scan goes on, and the same inside the notes before it.
        let (mut from, mut inner) = (0, 0);
        for found in patterns.start.captures_iter(self.draft) {
            let hit = Hit {
                caps: found,
                base: 0,
            };
            let names = ["ruling", "word", "rule"];
            let at = names.iter().find_map(|name| hit.span(name)).expect("word");
            if at.0 >= from {
                from = self.read(hit, at);
                continue;
            }
            self.notes.retain(|note| note.1 > at.0);
            let note = self.notes.iter().find(|note| note.0 <= at.0);
            let Some(&(start, end)) = note.filter(|_| at.0 >= inner) else {
                continue;
            };
            let (draft, taken) = (self.draft, self.taken);
            self.taken = start.max(inner);
            if hit.end() < end {
                self.draft = &draft[..end];
            }
            inner = self.read(hit, at);
            self.draft = draft;
            self.taken = self.taken.max(taken);
            from = from.max(inner);
        }
        self.out.sort_by_key(|entry| entry.start);
        self.out
    }

    /// Read what `hit` found, whose word or ruling is `at`, and the numbers joined to it.
    /// Returns where they end.
    fn read(&mut self, hit: Hit<'a>, at: Span) -> usize {
        let group = match hit.span("ruling") {
            Some(ruling) => self.ruling(at.0, ruling),
            None => self.group(hit, at),
        };
        if let Some((span, reason)) = self.no_citation(&group) {
            self.push(span, Found::Skipped(reason));
            return self.strays(span.1, 0);
        }
        let mut chain = self.chain(group);
        loop {
            match self.resolve(chain) {
                (_, Some(next)) => chain = next,
                (end, None) => return end,
            }
        }
    }

    fn ruling(&self, start: usize, at: Span) -> Group {
        Group {
            start,
            end: at.1,
            class: Class::Ruling,
            word: String::new(),
            joined: false,
            whole: true,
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
    fn group(&self, mut head: Hit<'a>, word: Span) -> Group {
        // `subsection (2) of section 8-1` cites section 8-1.
        while self.is_part(&head)
            && let Some(whole) = self.at(&self.re.part_of, head.end() - 1)
        {
            head = whole;
        }
        let start = word.0;
        let word = match head.span("rule") {
            Some(_) => head.text("rule"),
            None => head.text("word"),
        };
        let class = Class::of(word);
        let at = head.end() - usize::from(self.is_part(&head));
        let plain = |c: char| c.is_whitespace() || matches!(c, '*' | '.');
        // `the relevant section. 97` may start a sentence with its number.
        let stop = format!("{word}{}", head.text("gap"));
        let plain = stop[word.len()..].chars().all(plain)
            && self.re.others.long_stop.match_at(&stop, 0).is_none();
        let number = self.number(at, class, plain);
        Group {
            start,
            end: number.at.1,
            class,
            word: word.to_string(),
            joined: false,
            whole: !Group::is_plural(word),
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

    /// Report each group of `chain`. Returns where the scan goes on, and the chain of a
    /// ruling that the last group is a paragraph of.
    fn resolve(&mut self, chain: Chain) -> (usize, Option<Chain>) {
        let Chain { groups, notes } = chain;
        self.notes.extend(notes);
        let last = &groups[groups.len() - 1];
        let (start, end) = (groups[0].start, last.end);
        let (mut before, comma) = self.source_before(start, end);
        let after = match last.class {
            Class::Ruling => Source::Unnamed,
            _ => self.source_after(last, &before, comma),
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
            Source::After { end, .. }
            | Source::Document { end, .. }
            | Source::Initials((_, end)) => end,
            _ => end,
        };
        let named = match after {
            Source::Doubtful | Source::Unnamed => self.end_at(&self.re.any_source, end),
            _ => None,
        };
        self.notes.extend(named.map(|to| (end, to)));
        let from = named.unwrap_or(self.taken);
        let lacks = if from > end { 0 } else { last.lacks() };
        (self.strays(from, lacks), None)
    }

    /// Where the text of `group` is and what it is, if its first number is no provision's.
    fn no_citation(&self, group: &Group) -> Option<(Span, &'static str)> {
        let number = group.numbers[0].at;
        if let Some(end) = self.end_at(&self.re.others.own_count, group.start) {
            return Some(((group.start, end), COUNT));
        }
        if let Some(end) = self.numbers_a_list(number.0) {
            return Some(((number.0, end), LIST_NUMBER));
        }
        let lead = &self.draft[start_of_last(&self.draft[..group.start], 40)..group.start];
        if self.re.others.title_lead.search(lead).is_some()
            && let Some(end) = self.end_at(&self.re.others.title_year, group.start)
        {
            return Some(((group.start, end), TITLE_YEAR));
        }
        let agenda = group.class == Class::Clause && self.re.others.agenda.search(lead).is_some();
        let own = agenda
            && matches!(
                self.source_after(group, &Source::Unnamed, false),
                Source::Unnamed
            );
        own.then_some(((group.start, number.1), DOCUMENT))
    }

    /// The first of `groups` that the source `after` the last of them is also the source
    /// of. Only `and` or `or` may join them. In `It applies to s 6 and s 7 of the X Act
    /// applies`, s 7 starts a clause of its own.
    fn first_sharing(&self, groups: &[Group], after: &Source) -> usize {
        let last = groups.len() - 1;
        let end = match after {
            Source::After { end, .. } | Source::Ruling((_, end)) => *end,
            // A document is evidence of the number beside it only.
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
            Source::After { end: to, .. } | Source::Document { end: to, .. } => end = *to,
            Source::Before { from, .. } if group.class != Class::Regulation => start = *from,
            Source::Initials((from, to)) => (start, end) = (start.min(*from), end.max(*to)),
            _ => {}
        }
        if matches!(source, Source::Document { sure: true, .. }) {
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
        notes: Vec::new(),
        out: Vec::new(),
    };
    scanner.run()
}
