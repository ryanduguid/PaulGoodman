// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! A provision word and the numbers that follow it.
use super::source::Source;
use super::{CLAUSE, MAY_BE_DOCUMENT, PARAGRAPH, PART, REGULATION, RULING, Span, UNKNOWN_ACT};
use crate::fadden::search::{SUBDIVISION, hyphenated_label, section_key};
use crate::pyre;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Class {
    Section,
    Paragraph,
    Division,
    Clause,
    Regulation,
    Ruling,
}

pub(super) struct Number {
    pub(super) at: Span,
    /// Where its label ends, if it is one a section or Division can have.
    pub(super) label_end: Option<usize>,
    pub(super) in_range: bool,
}

/// A provision word and the numbers that follow it, as `ss 8-1, 8-5 and 8-10`.
pub(super) struct Group {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) class: Class,
    /// `s`, `sections` or the like, with no full stop.
    pub(super) word: String,
    /// Whether only `and` or `or` stands between it and the group before it.
    pub(super) joined: bool,
    /// Whether its list needs no more numbers: `ss 8 and` needs one, and `s 8` and `ss 8
    /// and 10` do not.
    pub(super) whole: bool,
    pub(super) numbers: Vec<Number>,
}

impl Class {
    pub(super) fn of(word: &str) -> Class {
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
    pub(super) fn is_plural(word: &str) -> bool {
        let word = word.to_lowercase();
        matches!(&*word, "§§" | "rr")
            || word.ends_with("ll")
            || (word.ends_with('s') && !matches!(&*word, "s" | "subs" | "sub-s"))
    }

    /// How far the list is from needing no more numbers. `ss 97 and` needs one: 2. `ss 97,
    /// 98 and` seems to: 1.
    pub(super) fn lacks(&self) -> usize {
        match self.numbers.len() {
            _ if self.whole => 0,
            1 => 2,
            _ => 1,
        }
    }

    pub(super) fn push(&mut self, number: Number) {
        self.end = number.at.1;
        self.numbers.push(number);
    }

    /// Carry the last number on to `end`.
    pub(super) fn extend(&mut self, end: usize, in_range: bool) {
        self.end = end;
        let last = self.numbers.last_mut().expect("a group has a number");
        last.at.1 = end;
        last.in_range |= in_range;
    }

    /// The kind and key of `number`, if this group's provision can have it.
    pub(super) fn provision(&self, draft: &str, number: &Number) -> Option<(String, String)> {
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
    pub(super) fn numbered_like(&self, other: &Group, draft: &str) -> bool {
        let hyphens = |g: &Group| g.numbered_with_hyphen(draft);
        self.class == other.class && hyphens(self) == hyphens(other)
    }

    pub(super) fn numbered_with_hyphen(&self, draft: &str) -> bool {
        hyphenated_label(&draft[self.numbers[0].at.0..self.numbers[0].at.1])
    }

    /// Why the whole group is unread, if it is.
    pub(super) fn unread(&self, draft: &str, source: &Source) -> Option<&'static str> {
        let text = &draft[self.start..self.end];
        // `para 8` may be of any document, and `para 97(1)(a)` too unless an Act is named.
        let paragraph = match source {
            Source::After { act: Some(_), .. } => true,
            Source::Before { .. } => text.contains('('),
            _ => text.contains('(') && self.numbered_with_hyphen(draft),
        };
        match self.class {
            _ if matches!(source, Source::Initials(_)) => Some(UNKNOWN_ACT),
            _ if matches!(source, Source::Document { .. }) => Some(MAY_BE_DOCUMENT),
            Class::Ruling => Some(RULING),
            Class::Regulation => Some(REGULATION),
            Class::Clause => Some(CLAUSE),
            _ if draft[self.numbers[0].at.0..].starts_with('(') => Some(PART),
            Class::Paragraph if !paragraph => Some(PARAGRAPH),
            _ => None,
        }
    }
}
