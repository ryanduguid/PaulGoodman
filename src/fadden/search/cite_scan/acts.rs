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
        let longer = static_re!(r"[\w,)]\s+[A-Z][\w'’)]*\s+\Z", 0).is_match(&lead[..start]);
        return Some(Act {
            start: end - lead.len() + start,
            end,
            name: (!longer).then(|| name.to_string()),
            known: true,
        });
    }
    let found = static_re!(&patterns::act_name(), 0).search(lead)?;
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
        let i = self.acts.partition_point(|act| act.start < end);
        let act = self.acts.get(i)?;
        let link = |from: usize| {
            let link = self.text.get(from..act.start)?;
            whole(static_re!(patterns::ACT_AFTER, 0), link)
        };
        let link = link(end).or_else(|| link(end + self.notes(end)))?;
        let rank = match (link.name("word"), link.name("space")) {
            (Some(_), _) => 3,
            (_, Some(_)) => 2,
            _ => 1,
        };
        Some((i, rank))
    }

    /// The Act of group `g`, or why it is open. An Act between 2 provisions belongs to the
    /// one it is tied to more closely.
    pub(super) fn source(&self, g: usize) -> Result<Cited, &'static str> {
        let (groups, group) = (&self.groups, &self.groups[g]);
        let first = &self.numbers[group.first];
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
            (Some((i, own, _)), Some((j, other, _))) if own == other.min(2) => {
                let same = self
                    .full_name(i)
                    .is_some_and(|name| self.full_name(j) == Some(name));
                if same {
                    self.act_last(j)
                } else {
                    Ok(Cited::Two)
                }
            }
            (_, Some((j, ..))) => self.act_last(j),
        }
    }

    /// Act `i` as the source of a section before it. Words that may go on with its name
    /// leave it open.
    fn act_last(&self, i: usize) -> Result<Cited, &'static str> {
        let act = &self.acts[i];
        // `s 5 of the ITAA 1936 or the ITAA 1997` may be of either.
        if self.is_stray(i + 1, i) {
            let link = &self.text[act.end..self.acts[i + 1].start];
            if whole(static_re!(patterns::ACT_BESIDE, 0), link).is_some() {
                return Err(OPEN_ACT);
            }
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
        // `s 8 – Corporations Act 2001 –` after an Act may be of either.
        let beside = |j: usize| {
            let link = self.text.get(group.end..self.acts[j].start);
            link.is_some_and(|link| !link.contains(char::is_alphanumeric))
        };
        let second = i.checked_sub(1).is_some_and(|j| self.is_stray(j, i))
            || (self.is_stray(i + 1, i) && beside(i + 1));
        let next = comma
            && self
                .groups
                .get(g + 1)
                .is_some_and(|next| next.before.is_none() && next.after.is_some());
        let other = static_re!(&patterns::other_source(), 0);
        if second
            || next
            || self.contrast <= act.start
            || (comma && self.condition <= act.start)
            || matched(other, after(self.text, group.end)).is_some()
        {
            return Err(OPEN_ACT);
        }
        let label = &self.text[group.numbers[0].0.0..group.end];
        if Class::of(self.numbers[group.first].word) == Class::Paragraph && !label.contains('(') {
            return Err(PARAGRAPH);
        }
        act.name.clone().map(Cited::Named).ok_or(NO_ACT)
    }

    /// Whether Act `j` is another Act than `i` and beside no provision.
    fn is_stray(&self, j: usize, i: usize) -> bool {
        self.taken.get(j) == Some(&false) && self.full_name(j) != self.full_name(i)
    }

    /// The name of Act `i`, with a listed abbreviation written out.
    fn full_name(&self, i: usize) -> Option<&str> {
        let name = self.acts[i].name.as_deref()?;
        let listed = ABBREVIATIONS.iter().find(|(short, _)| *short == name);
        Some(listed.map_or(name, |(_, full)| full))
    }
}
