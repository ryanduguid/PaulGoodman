// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The Acts a sentence names, and which provision each belongs to.
use super::*;
use crate::fadden::search::{ABBREVIATIONS, ends_name};

/// An Act the draft names, with any `(Cth)` and Schedule beside the name.
pub(super) struct Act {
    pub(super) start: usize,
    pub(super) end: usize,
    /// The title's full name, if the draft gives the whole of it.
    pub(super) name: Option<String>,
    pub(super) known: bool,
}

/// The longest title in `names`, or listed abbreviation, that `text` ends with.
fn longest_name<'n>(names: &'n BTreeMap<String, String>, text: &str) -> Option<&'n str> {
    let abbreviations = ABBREVIATIONS.iter().map(|(short, _)| *short);
    let known = names.keys().map(String::as_str).chain(abbreviations);
    let ends = known.filter(|name| {
        let lead = text.strip_suffix(name);
        lead.is_some_and(|lead| !lead.ends_with(char::is_alphanumeric))
    });
    ends.max_by_key(|name| name.len())
}

/// The Act whose name ends at `end`.
fn act_at(text: &str, names: &BTreeMap<String, String>, end: usize) -> Option<Act> {
    let window = before(text, end);
    let lead = &window[start_of_last(window, 200)..];
    let spaced = single_spaced(lead);
    if let Some(name) = longest_name(names, &spaced) {
        let start = start_of_last(lead, name.chars().filter(|c| !c.is_whitespace()).count());
        // A capitalised word before it, other than one that starts the sentence, makes it
        // the end of another name, as in `the New Income Tax Assessment Act 1997`.
        let longer = static_re!(r"[\w,)]\s+[A-Z](?:[^\W\d]|['’)])*\s+\Z", 0);
        let longer = longer.is_match(&lead[..start]);
        return Some(Act {
            start: end - lead.len() + start,
            end,
            name: (!longer).then(|| name.to_string()),
            known: true,
        });
    }
    let Some(found) = static_re!(&patterns::act_name(), 0).search(lead) else {
        let found = static_re!(&patterns::short_name(), 0).search(lead)?;
        return Some(Act {
            start: end - found[0].len(),
            end,
            name: None,
            known: found.name("initials").is_some(),
        });
    };
    let name = &found[0];
    let the = static_re!(r"\A.*\b[Tt]he\s+(?=[A-Z(])", pyre::S);
    let start = found.get(0)?.start() + matched(the, name).unwrap_or(0);
    let name = &lead[start..];
    let year_only = static_re!(&patterns::no_name(), 0).match_at(name, 0);
    if year_only.is_some() {
        return None;
    }
    Some(Act {
        start: end - lead.len() + start,
        end,
        name: found.name("year").map(|_| single_spaced(name)),
        known: false,
    })
}

/// Every Act that `text` names, in order.
pub(super) fn acts(text: &str, names: &BTreeMap<String, String>) -> Vec<Act> {
    let mut acts: Vec<Act> = Vec::new();
    for found in static_re!(&patterns::act_end(), 0).captures_iter(text) {
        let whole = found.get(0).expect("group 0").end();
        let state = found.name("state");
        let with_state = state.and_then(|_| act_at(text, names, whole).filter(|act| act.known));
        let end = state.map_or(whole, |state| state.start());
        let Some(mut act) = with_state.or_else(|| act_at(text, names, end)) else {
            continue;
        };
        let tail = static_re!(patterns::ACT_TAIL, 0);
        act.end += matched(tail, after(text, act.end)).unwrap_or(0);
        let lead = before(text, act.start);
        if let Some(schedule) = static_re!(patterns::ACT_LEAD, 0).search(lead) {
            act.start -= schedule[0].len();
        }
        // `(1997 Act) Regulation 2021` ends a name that `1997 Act` is inside.
        acts.retain(|earlier| earlier.start < act.start);
        acts.push(act);
    }
    acts
}

impl Sentence<'_> {
    /// The Act named straight before a provision that starts at `start`.
    pub(super) fn act_before(&self, start: usize) -> Option<(usize, u8)> {
        let i = self
            .acts
            .partition_point(|act| act.end <= start)
            .checked_sub(1)?;
        let link = &self.text[self.acts[i].end..start];
        let link = whole(static_re!(patterns::ACT_BEFORE, 0), link)?;
        Some((i, if link.name("comma").is_some() { 1 } else { 2 }))
    }

    /// The Act named straight after a list that ends at `end`, or after its notes.
    pub(super) fn act_after(&self, end: usize) -> Option<(usize, u8)> {
        let beside = |from: usize| {
            let i = self.acts.partition_point(|act| act.start < from);
            let act = self.acts.get(i)?;
            let link = whole(
                static_re!(&patterns::act_after(), 0),
                &self.text[from..act.start],
            )?;
            // `(ITAA 1936 s 8)` is a note, and `(ITAA 1936)` names the Act.
            let closes = static_re!(r"[*]*\s*\)", 0);
            if link.name("bracket").is_some() {
                matched(closes, after(self.text, act.end))?;
            }
            let rank = match (link.name("word"), link.name("space")) {
                (Some(_), _) => 3,
                (_, Some(_)) => 2,
                _ => 1,
            };
            Some((i, rank))
        };
        beside(end).or_else(|| beside(end + self.notes(end)))
    }

    /// The Act of group `g`, or why it is open. An Act between 2 provisions belongs to the
    /// one it is tied to more closely.
    pub(super) fn source(&self, g: usize) -> Result<Cited, &'static str> {
        let (groups, group) = (&self.groups, &self.groups[g]);
        let first = &self.numbers[group.numbers[0].0];
        let class = Class::of(first.word);
        match class {
            Class::Clause => return Err(CLAUSE),
            Class::Regulation => return Err(REGULATION),
            _ if !first.is_plain() => return Err(first.unread()),
            _ => {}
        }
        let rank =
            |link: Option<(usize, u8)>, i: usize| link.filter(|l| l.0 == i).map_or(0, |l| l.1);
        let earlier = |i: usize| g.checked_sub(1).map_or(0, |g| rank(groups[g].after, i));
        let later = |i: usize| groups.get(g + 1).map_or(0, |next| rank(next.before, i));
        let rival = |link: Option<(usize, u8)>, other: &dyn Fn(usize) -> u8| {
            link.map(|(i, rank)| (i, rank, other(i)))
        };
        let (named, trailing) = (rival(group.before, &earlier), rival(group.after, &later));
        if [named, trailing]
            .iter()
            .flatten()
            .any(|(_, own, other)| own == other)
        {
            return Err(OPEN_ACT);
        }
        let own = |link: Option<(usize, u8, u8)>| link.filter(|(_, own, other)| own > other);
        match (own(named), own(trailing)) {
            (None, None) if class == Class::Paragraph => Err(PARAGRAPH),
            (None, None) => Ok(Cited::Unnamed),
            (Some((i, own, _)), None) => self.act_first(g, i, own),
            (Some((i, own, _)), Some((_, other, _))) if own > other => self.act_first(g, i, own),
            (Some((i, own, _)), Some((j, other, _)))
                if own == other.min(2) && (own == 2 || self.opens(i)) =>
            {
                if self.is_same(j, i) {
                    self.act_last(j)
                } else if self.contrast <= self.acts[i].start
                    || (other == 1 && self.may_start_clause(j, first.start))
                {
                    Err(OPEN_ACT)
                } else {
                    Ok(Cited::Two)
                }
            }
            (_, Some((j, 1, _))) if self.may_start_clause(j, first.start) => Err(OPEN_ACT),
            (_, Some((j, ..))) => self.act_last(j),
        }
    }

    /// Whether Act `i`, after a comma, may start a clause of its own and not belong to the
    /// provision at `start`, as in `Despite s 8-1, ITAA 1936 applies`. It does belong if it
    /// ends its clause or if the provision opens one. A comma after it ends the clause only
    /// if the provision opens it or follows `under`, `in` or `see` there: `Despite s 8-1,
    /// ITAA 1936, as amended, applies` goes on.
    fn may_start_clause(&self, i: usize, start: usize) -> bool {
        let rest = after(self.text, self.acts[i].end);
        if matched(static_re!(patterns::ACT_COMMA, 0), rest).is_some() {
            return !self.opens_clause(start, static_re!(patterns::ACT_OPENS, 0));
        }
        matched(static_re!(patterns::CLAUSE_END, 0), rest).is_none()
            && !self.opens_clause(start, static_re!(patterns::PROVISION_OPENS, 0))
    }

    /// Act `i` as the source of a section before it. Words that may go on with its name
    /// leave it open.
    fn act_last(&self, i: usize) -> Result<Cited, &'static str> {
        let act = &self.acts[i];
        if self.another_after(i) {
            return Err(OPEN_ACT);
        }
        let rest = after(self.text, act.end);
        let ends = ends_name(rest, 0, |name| self.names.get(name).cloned())
            || matched(static_re!(&patterns::name_end(), 0), rest).is_some();
        let name = act.name.clone().filter(|_| ends);
        name.map(Cited::Named)
            .ok_or("the name of its Act could not be read")
    }

    /// Act `i` as the source of group `g` after it, which a negative, a contrast or
    /// another Act or document leaves open.
    fn act_first(&self, g: usize, i: usize, rank: u8) -> Result<Cited, &'static str> {
        let (group, act) = (&self.groups[g], &self.acts[i]);
        let comma = rank == 1;
        let second = i.checked_sub(1).is_some_and(|j| self.is_stray(j, i)) || self.another_after(i);
        let next = comma
            && self
                .groups
                .get(g + 1)
                .is_some_and(|next| next.before.is_none() && next.after.is_some());
        let other = static_re!(&patterns::other_source(), 0);
        let other = matched(other, after(self.text, group.end));
        // The ITAA 1936 in `ITAA 1997 s 8-1 (ITAA 1936 s 8)` is the source of s 8 alone.
        let cited = |to: usize| {
            let next = self.acts.get(i + 1);
            next.is_some_and(|next| next.start < group.end + to) && self.taken[i + 1]
        };
        if second
            || self.another_joined(group.end)
            || next
            || self.contrast <= act.start
            || (comma && !self.opens(i))
            || other.is_some_and(|to| !cited(to))
        {
            return Err(OPEN_ACT);
        }
        let first = &self.numbers[group.numbers[0].0];
        let label = &self.text[first.at.0..group.end];
        if Class::of(first.word) == Class::Paragraph && !label.contains('(') {
            return Err(PARAGRAPH);
        }
        act.name.clone().map(Cited::Named).ok_or(NO_ACT)
    }

    /// Whether Act `i` opens its sentence, its bracket or the clause after a semicolon or a
    /// colon, or follows `under`, `in` or `see` there. A comma after it ties it to the
    /// section that follows only then: `Subject to the ITAA 1936, s 8 applies` does not say
    /// whose section it is.
    pub(super) fn opens(&self, i: usize) -> bool {
        self.opens_clause(self.acts[i].start, static_re!(patterns::ACT_OPENS, 0))
    }

    /// Whether `opening` is all that stands between the start of a clause and `start`.
    fn opens_clause(&self, start: usize, opening: &pyre::Re) -> bool {
        let lead = before(self.text, start);
        let clause = lead.rfind([';', ':', '(', '[']);
        let marker = self.marker.map_or(0, |marker| marker.1);
        let from = clause.map_or(marker, |at| start - lead.len() + at + 1);
        whole(opening, &self.text[from..start]).is_some()
    }

    /// Whether the next Act after `i` that is not the same one has no provision beside it and
    /// is in the same clause, which a semicolon ends. `s 5 of the ITAA 1936 or the ITAA 1997`
    /// may be of either.
    fn another_after(&self, i: usize) -> bool {
        if self.another_joined(self.acts[i].end) {
            return true;
        }
        let same = |j: &usize| !self.taken[*j] && !self.is_stray(*j, i);
        let next = (i + 1..self.acts.len()).find(|j| !same(j));
        next.is_some_and(|j| {
            let between = self.text.get(self.acts[i].end..self.acts[j].start);
            self.is_stray(j, i) && !between.is_some_and(|text| text.contains(';'))
        })
    }

    /// Whether a year, initials or words that may name another Act are joined to the text
    /// that ends at `end`, as in `the ITAA 1936 or 1997`.
    fn another_joined(&self, end: usize) -> bool {
        let another = static_re!(&patterns::another_act(), 0);
        matched(another, after(self.text, end)).is_some()
    }

    /// Whether Act `j` is another Act than `i` and beside no provision.
    fn is_stray(&self, j: usize, i: usize) -> bool {
        self.taken.get(j) == Some(&false) && !self.is_same(j, i)
    }

    /// Whether Acts `j` and `i` have 1 name, or the year of `i` is all that names `j`, as in
    /// `the ITAA 1936 (the 1936 Act)`.
    fn is_same(&self, j: usize, i: usize) -> bool {
        if let Some(name) = self.full_name(j) {
            return self.full_name(i) == Some(name);
        }
        let text = &self.text[self.acts[j].start..self.acts[j].end];
        let found = static_re!(patterns::YEAR_OF_ACT, 0).search(text);
        let year = found.as_ref().and_then(|found| found.name("year"));
        year.zip(self.full_name(i))
            .is_some_and(|(year, name)| name.ends_with(year.as_str()))
    }

    /// The name of Act `i`, with a listed abbreviation written out, `ITAA36` included.
    fn full_name(&self, i: usize) -> Option<&str> {
        let act = &self.acts[i];
        let short = static_re!(patterns::SHORT_FORM, 0).search(&self.text[act.start..act.end]);
        let short = short.map(|found| format!("{} 19{}", &found[1], &found[2]));
        let name = act.name.as_deref().or(short.as_deref())?;
        let listed = ABBREVIATIONS.iter().find(|(short, _)| *short == name);
        listed.map(|(_, full)| *full).or(act.name.as_deref())
    }
}
