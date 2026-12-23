// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The numbers joined to a citation, and what else a joined number may be.
use super::group::{Class, Group, Number};
use super::{
    COUNT, DATE, Found, Hit, LIST_NUMBER, MAY_COUNT, NO_WORD, Scanner, Span, WINDOW,
    boundary_before, window_end,
};

/// Groups that joiners such as `and` link, and the notes passed over between them.
pub(super) struct Chain {
    pub(super) groups: Vec<Group>,
    pub(super) notes: Vec<Span>,
}

/// What follows a joiner.
pub(super) enum Next {
    Group(Group),
    Number(Number),
    /// A `(2)` that belongs to the number before it, up to where this ends.
    Part(usize),
    Nothing,
}

impl<'a, F: Fn(&str) -> Option<String>> Scanner<'a, F> {
    /// `note` without the bracket that closes it.
    pub(super) fn inside(&self, (start, end): Span) -> Span {
        let note = &self.draft[start..end];
        (start, start + note.trim_end_matches([')', ']']).len())
    }

    /// What joins a number to the text before `at`.
    pub(super) fn joiner(&self, at: usize) -> Option<Hit<'a>> {
        let joiner = self.at(&self.re.joiner, at)?;
        let text = &self.draft[at..joiner.end()];
        (text.matches('\n').count() < 2).then_some(joiner)
    }

    /// `group` and every number joined to it.
    pub(super) fn chain(&self, group: Group) -> Chain {
        let (mut groups, mut notes) = (vec![group], Vec::new());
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
            if let Some(end) = self.end_at(&self.re.note, last.end) {
                notes.push(self.inside((last.end, end)));
                last.extend(end, false);
                continue;
            }
            let Some(joiner) = self.joiner(last.end) else {
                break;
            };
            let range = joiner.span("range").is_some();
            let next = self.next(&joiner, last);
            if !matches!(next, Next::Nothing) {
                notes.extend(joiner.span("note").map(|note| self.inside(note)));
            }
            match next {
                Next::Group(group) if range => last.extend(group.end, true),
                Next::Number(number) if range => last.extend(number.at.1, true),
                Next::Group(group) => groups.push(group),
                Next::Number(number) => {
                    last.whole |= joiner.ends_list();
                    last.push(number);
                }
                Next::Part(end) => last.extend(end, false),
                Next::Nothing => break,
            }
        }
        Chain { groups, notes }
    }

    /// What stands after `joiner`, which follows `group`.
    pub(super) fn next(&self, joiner: &Hit<'_>, group: &Group) -> Next {
        let at = joiner.end();
        if let Some(head) = self.at(&self.re.head, at) {
            if self.is_part(&head) && self.at(&self.re.part_of, head.end() - 1).is_none() {
                let parts = self.end_at(&self.re.token, head.end() - 1);
                return Next::Part(parts.expect("a part starts here"));
            }
            let word = head.span("word").expect("word");
            let mut next = self.group(head, word);
            next.joined = matches!(joiner.text("joiner").trim(), "and" | "or" | "&")
                && joiner.text("note").is_empty();
            return Next::Group(next);
        }
        let ruling =
            group.class == Class::Ruling && self.at(&self.re.others.ruling_number, at).is_some();
        if !ruling && self.other_number(joiner, group.lacks()).is_some() {
            // `strays` reads it, and what is joined to it.
            return Next::Nothing;
        }
        self.number_or_part(at, group.class)
    }

    pub(super) fn number_or_part(&self, at: usize, class: Class) -> Next {
        if let Some(end) = self.end_at(&self.re.part, at) {
            return Next::Part(end);
        }
        match self.at(&self.re.opened, at) {
            Some(open) => {
                let plain = open.text("open").is_empty();
                Next::Number(self.number(open.end(), class, plain))
            }
            None => Next::Nothing,
        }
    }

    /// Where the number after `joiner` ends and what it is, if the text beside it shows or
    /// suggests that it is no provision's: `s 8, 10 May 2026`, `s 8 and 5 clients` and `s 8
    /// and 5 red cars`. `lacks` is what `Group::lacks` gives for the list before it.
    pub(super) fn other_number(&self, joiner: &Hit<'_>, lacks: usize) -> Option<(usize, Found)> {
        let at = joiner.end();
        if let Some(end) = self.end_at(&self.re.others.measure, at) {
            return Some((end, Found::Skipped(COUNT)));
        }
        if let Some(end) = self.numbers_a_list(at) {
            return Some((end, Found::Skipped(LIST_NUMBER)));
        }
        let last = joiner.ends_list() || joiner.span("range").is_some();
        let date = self.end_at(&self.re.others.date, at).or_else(|| {
            joiner.span("dash")?;
            self.end_at(&self.re.others.year, at)
        });
        if let Some(end) = date {
            // `ss 97 and 30 June` is short of a section without the 30.
            let year = self.draft[..end].ends_with(|c: char| c.is_numeric());
            if year || lacks == 0 || !last {
                return Some((end, Found::Skipped(DATE)));
            }
        }
        let count = self.end_at(&self.re.others.count, at);
        if let Some(end) = count.filter(|_| lacks == 0) {
            return Some((end, Found::Skipped(COUNT)));
        }
        let unsure = match last && lacks > 0 {
            true => lacks == 1 && (date.is_some() || count.is_some()),
            false => self.at(&self.re.others.noun, at).is_some(),
        };
        let end = self.end_at(&self.re.token, at).filter(|_| unsure)?;
        Some((end, Found::Unread(MAY_COUNT)))
    }

    /// Where the number at `at` ends if it numbers an item of the draft's own list: it
    /// starts a line, and a line near it starts with the number before or after it.
    pub(super) fn numbers_a_list(&self, at: usize) -> Option<usize> {
        let marker = self.at(&self.re.others.list_number, at)?;
        let near = boundary_before(self.draft, at.saturating_sub(WINDOW));
        let (before, after) = (&self.draft[near..at], &self.draft[at..]);
        let starts_line = before.trim_end_matches([' ', '\t']).ends_with('\n');
        let after = &after[..window_end(after, 0)];
        let number: u32 = marker.text("number").parse().ok()?;
        let has = |lines: &str, number: u32| {
            lines.lines().any(|line| {
                let rest = line.trim_start().strip_prefix(&number.to_string());
                rest.is_some_and(|rest| rest.starts_with(['.', ')']))
            })
        };
        let listed = has(before, number.wrapping_sub(1)) || has(after, number + 1);
        (starts_line && listed).then_some(marker.end() - 1)
    }

    /// Report the numbers that a list goes on with after a title, a date or a count, up to
    /// a provision word. Returns where they end. `lacks` is what `Group::lacks` gives for
    /// the list up to `from`.
    pub(super) fn strays(&mut self, mut from: usize, mut lacks: usize) -> usize {
        while let Some(joiner) = self.joiner(from) {
            let at = joiner.end();
            if self.at(&self.re.head, at).is_some() {
                break;
            }
            let (end, number) = match self.other_number(&joiner, lacks) {
                Some((end, found)) => (end, Some(((at, end), found))),
                None => match self.number_or_part(at, Class::Section) {
                    Next::Number(number) => {
                        (number.at.1, Some((number.at, Found::Unread(NO_WORD))))
                    }
                    Next::Part(end) => (end, None),
                    _ => break,
                },
            };
            let note = joiner.span("note").map(|note| self.inside(note));
            self.notes.extend(note);
            if let Some((span, found)) = number {
                self.push(span, found);
            }
            (from, lacks) = (end, 0);
        }
        from
    }
}
