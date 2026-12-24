// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! What 1 number of a sentence is: the closed list of shapes that are no citation, and the
//! kinds of provision.
use super::*;

pub(super) struct Number<'a> {
    pub(super) at: Span,
    /// Where the words that go with it start.
    pub(super) start: usize,
    pub(super) word: &'a str,
    pub(super) gap: &'a str,
    pub(super) ruling: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Class {
    Section,
    Paragraph,
    Division,
    Clause,
    Regulation,
}

/// Whether a provision word is plural, as `ss`, `cll` and `sections` are.
pub(super) fn is_plural(word: &str) -> bool {
    let word = word.to_lowercase();
    word == "§§"
        || word == "rr"
        || word.ends_with("ll")
        || (word.ends_with('s') && !matches!(&*word, "s" | "subs" | "sub-s"))
}

impl Class {
    pub(super) fn of(word: &str) -> Class {
        let word = word.to_lowercase();
        match word
            .replace("sub", "")
            .trim_start_matches('-')
            .chars()
            .next()
        {
            Some('p') => Class::Paragraph,
            Some('d') => Class::Division,
            Some('c' | 'i') => Class::Clause,
            Some('r') => Class::Regulation,
            _ => Class::Section,
        }
    }
}

/// The kind and key of a provision, if `label`, up to any part of it, is one that its word
/// can have.
pub(super) fn provision(class: Class, word: &str, label: &str) -> Option<(&'static str, String)> {
    let parts = |c: char| c.is_whitespace() || "(‒–—―".contains(c);
    let label = label.split(parts).next()?;
    if !pyre::fullmatch(LABEL, 0, label) {
        return None;
    }
    let key = section_key(label);
    let lettered = pyre::fullmatch(SUBDIVISION, 0, &key);
    let sub = word.to_lowercase().starts_with("sub");
    let (kind, fits) = match class {
        Class::Division if sub => ("subdivision", lettered),
        Class::Division => ("division", !key.contains('-')),
        _ => ("section", !lettered),
    };
    fits.then_some((kind, key))
}

impl Number<'_> {
    /// Whether only spaces and an abbreviation's stop part the word from its number. In
    /// `that section. 97` the stop may end a sentence.
    pub(super) fn is_plain(&self) -> bool {
        let word = self.word.to_lowercase();
        let word = word.trim_end_matches('s');
        let long = ["section", "paragraph", "division"]
            .iter()
            .any(|long| word.ends_with(long));
        let gap = self.gap.trim_start_matches('*');
        let gap = if long {
            gap
        } else {
            gap.strip_prefix('.').unwrap_or(gap)
        };
        gap.chars().all(|c| c.is_whitespace() || c == '*')
    }

    /// Why it is `unread` where it stands alone.
    pub(super) fn unread(&self) -> &'static str {
        if self.ruling {
            RULING
        } else if self.word.is_empty() {
            NO_WORD
        } else if self.gap.ends_with('(') {
            PART
        } else {
            UNKNOWN_FORM
        }
    }
}

impl Sentence<'_> {
    /// What the closed list of shapes says number `i` is, and where the words that show it
    /// start and end. Only a date is read straight after a provision word, and there, or
    /// `in_list` with a provision's numbers, not one that such a number may look like.
    pub(super) fn shape(&self, i: usize, in_list: bool) -> Option<(Span, &'static str)> {
        let number = &self.numbers[i];
        let (start, end) = number.at;
        let (lead, rest) = (before(self.text, start), after(self.text, start));
        let tail = after(self.text, end);
        if number.ruling {
            return None;
        }
        let short = static_re!(patterns::SHORT_DATE, 0);
        let short = matched(short, rest).filter(|_| number.word.is_empty() && !in_list);
        let short = short.map(|to| start + to);
        if let Some(to) = self.date(start, lead, rest).or(short) {
            return Some(((start, to.max(end)), "a date"));
        }
        if !number.word.is_empty() {
            return None;
        }
        if let Some(marker) = self.marker.filter(|marker| marker.0 == start) {
            return Some((marker, "numbers an item of the draft's own list"));
        }
        if let Some(sign) = static_re!(patterns::MONEY, 0).search(lead) {
            return Some(((start - sign[0].len(), end), "an amount of money"));
        }
        if let Some(to) = matched(static_re!(patterns::PERCENT, 0), tail) {
            return Some(((start, end + to), "a percentage"));
        }
        if let Some(to) = matched(static_re!(patterns::TIME, 0), rest) {
            return Some(((start, end.max(start + to)), "a time"));
        }
        let digits = self.text[start..end].bytes().all(|b| b.is_ascii_digit());
        if digits && lead.ends_with('[') && tail.starts_with(']') && !self.goes_on_from_list(i) {
            return Some(((start - 1, end + 1), "a pinpoint or the year of a case"));
        }
        let word = static_re!(patterns::ANY_WORD, 0).search(lead)?;
        let to = matched(static_re!(&patterns::of_document(), 0), tail)?;
        Some(((start - word[0].len(), end + to), DOCUMENT))
    }

    /// Where a date that holds the number at `start` ends.
    fn date(&self, start: usize, lead: &str, rest: &str) -> Option<usize> {
        let years = self
            .years
            .iter()
            .find(|years| years.0 <= start && start < years.1);
        if years.is_some() {
            return Some(start);
        }
        if let Some(found) = static_re!(patterns::INCOME_YEAR, 0).match_at(rest, 0) {
            let part = |name| found.name(name).map_or("", |part| part.as_str());
            let next = part("first")
                .parse()
                .map_or(0, |year: u32| year + 1)
                .to_string();
            // `TR 2022/1 and 2022/23` may be 2 rulings.
            let ruling = part("link") == "/" && self.numbers.iter().any(|n| n.ruling);
            if !ruling && next.ends_with(part("second")) {
                return Some(start + found[0].len());
            }
        }
        let month = static_re!(&patterns::month_before(), 0).is_match(lead);
        let after_month = static_re!(&patterns::after_month(), 0);
        let to = month.then(|| matched(after_month, rest)).flatten();
        let to = to.or_else(|| matched(static_re!(&patterns::date(), 0), rest))?;
        Some(start + to)
    }

    /// Whether only a joiner and a bracket stand between number `i` and a provision's, as
    /// in `ss 97 and [98]`.
    fn goes_on_from_list(&self, i: usize) -> bool {
        let Some(last) = i.checked_sub(1).map(|i| &self.numbers[i]) else {
            return false;
        };
        let link = &self.text[last.at.1..self.numbers[i].at.0 - 1];
        !last.ruling && joiner(link).is_some()
    }
}
