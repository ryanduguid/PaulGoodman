// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Which source a draft gives a group of provisions, if it is clear.
use super::group::{Class, Group};
use super::{Scanner, Span, boundary_before, single_spaced, start_of_last};
use crate::fadden::search::cited_in;
use crate::pyre::Re;

/// The source the text gives a group.
pub(super) enum Source {
    Unnamed,
    /// Another source is named, or it is not clear that the one named is the group's.
    Doubtful,
    /// Named after the group, up to `end`. `this Act` and a Schedule give no name.
    After {
        act: Option<String>,
        end: usize,
    },
    /// Named before the group, from `from`, with a comma between them or none.
    Before {
        act: String,
        from: usize,
        comma: bool,
    },
    /// An Act's initials that no title is listed under.
    Initials(Span),
    Ruling(Span),
    /// A document that is not legislation, or that may be if not `sure`.
    Document {
        end: usize,
        sure: bool,
    },
}

impl<F: Fn(&str) -> Option<String>> Scanner<'_, F> {
    /// The source named after `group`. `before` is the one named before it, with a comma
    /// between them if `comma`: a comma may then stand here too.
    pub(super) fn source_after(&self, group: &Group, before: &Source, comma: bool) -> Source {
        let end = group.end;
        // In `ITAA 1997 s 8 ITAA 1936 s 10` each Act is that of the provision after it.
        let first = matches!(before, Source::Before { comma: false, .. });
        let own = |to: usize| !(first && self.at(&self.re.next_provision, to).is_some());
        if let Some(found) = self.at(&self.re.ruling_after, end) {
            return Source::Ruling(found.span("ruling").expect("ruling"));
        }
        let document = self.end_at(&self.re.document_after, end);
        if let Some(to) = document.or_else(|| self.end_at(&self.re.document_named, end)) {
            // In `the assignment under s 9 of the lease` the lease may be what is assigned.
            let lead = &self.draft[start_of_last(&self.draft[..group.start], 60)..group.start];
            let plain = group.class == Class::Clause || self.re.noun_lead.search(lead).is_none();
            let sure = document.is_some() && plain;
            return Source::Document { end: to, sure };
        }
        if let Some(found) = self.at(&self.re.title_after, end) {
            let act = cited_in(&found.caps, [1, 2]);
            return Source::After {
                act,
                end: found.end(),
            };
        }
        let beside = self.at(&self.re.title_beside, end);
        if let Some((from, end)) = beside.and_then(|found| found.span("act"))
            && own(end)
        {
            let act = Some(single_spaced(&self.draft[from..end]));
            return Source::After { act, end };
        }
        if let Some(to) = self.end_at(&self.re.initials_after, end)
            && own(to)
        {
            return Source::Initials((end, to));
        }
        let other = if comma {
            &self.re.other_after_comma
        } else {
            &self.re.other_after
        };
        match self.at(other, end) {
            Some(_) => Source::Doubtful,
            None => Source::Unnamed,
        }
    }

    /// The source named straight before a provision at `start`, and whether a comma parts
    /// them. The numbers joined to it end at `end`.
    pub(super) fn source_before(&self, start: usize, end: usize) -> (Source, bool) {
        let window = boundary_before(self.draft, start.saturating_sub(300));
        let Some(gap) = self.re.after_act.search(&self.draft[window..start]) else {
            return (Source::Unnamed, false);
        };
        let gap = gap.get(0).expect("group 0");
        if gap.as_str().matches('\n').count() > 1 {
            return (Source::Unnamed, false);
        }
        let (named, comma) = (window + gap.start(), gap.as_str().contains(','));
        let act = self
            .held_act(named)
            .or_else(|| self.named(named, &self.re.act_before));
        let Some((from, act)) = act.filter(|&(from, _)| from >= self.taken) else {
            let initials = self.named(named, &self.re.initials_before);
            let initials = initials.filter(|&(from, _)| from >= self.taken);
            let source =
                initials.map_or(Source::Unnamed, |(from, _)| Source::Initials((from, start)));
            return (source, comma);
        };
        if self.gives(from, comma, end) {
            (Source::Before { act, from, comma }, comma)
        } else {
            (Source::Doubtful, comma)
        }
    }

    /// The held title or listed abbreviation that ends at `named`, and where it starts. A
    /// capitalised word before it, other than one that starts a sentence, makes it the end
    /// of another title's name.
    fn held_act(&self, named: usize) -> Option<(usize, String)> {
        let before = &self.draft[..named];
        let act = (self.names)(&single_spaced(&before[start_of_last(before, 200)..]))?;
        let start = start_of_last(before, act.chars().filter(|c| !c.is_whitespace()).count());
        let lead = &before[start_of_last(&before[..start], 100)..start];
        let longer = self.re.capitalised.search(lead).is_some()
            && self.re.sentence_word.search(lead).is_none();
        (!longer).then_some((start, act))
    }

    /// The name that `pattern` finds ending at `named`, and where it starts.
    fn named(&self, named: usize, pattern: &Re) -> Option<(usize, String)> {
        let from = start_of_last(&self.draft[..named], 200);
        let found = pattern.search(&self.draft[from..named])?;
        let act = found.name("act").expect("act");
        Some((from + act.start(), single_spaced(act.as_str())))
    }

    /// Whether the text gives the Act named from `from` to the provision after it, whose
    /// numbers end at `end`. After a comma it does so only in a plain lead-in, which opens
    /// a clause (`Under the ITAA 1936, s 8 applies`) or closes one (`It is taxed under the
    /// ITAA 1936, s 8.`), and never after a negative or a contrast.
    fn gives(&self, from: usize, comma: bool, end: usize) -> bool {
        let window = start_of_last(&self.draft[..from], 500);
        let lead = self.re.emphasis.sub("", &self.draft[window..from]);
        // A lead cut short does not start the draft.
        let lead = if window > 0 { format!("x{lead}") } else { lead };
        let contrast = self.re.contrast.search(&lead).is_some();
        let closes = self.re.closing_lead.search(&lead).is_some();
        let ends = self.at(&self.re.clause_end, end).is_some();
        if !comma {
            // `Unlike the X Act s 8 taxes it` may start a clause with s 8.
            let completes = closes || self.re.contrast_lead.search(&lead).is_some();
            return !(contrast && completes) || ends;
        }
        !contrast && (self.re.opening_lead.search(&lead).is_some() || (closes && ends))
    }
}

/// Which of the sources `before` and `after` a group is its own. `last` is whether the
/// group is beside `after`, and `listed` whether it holds several numbers.
pub(super) fn choose<'s>(
    before: &'s Source,
    after: &'s Source,
    last: bool,
    listed: bool,
) -> &'s Source {
    match (before, after) {
        (_, Source::Unnamed) => before,
        (Source::Before { comma: false, .. }, _) if !last => before,
        (Source::Before { comma: false, .. }, Source::Document { .. }) => &Source::Doubtful,
        (Source::Before { .. }, Source::After { .. }) if !last || listed => &Source::Doubtful,
        _ => after,
    }
}
