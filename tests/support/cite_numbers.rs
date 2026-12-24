// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The numbers of a draft, and those that a cite-check report accounts for. It shares no
//! code with the scanner, so that the tests can check 1 against the other.
use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

pub fn field<'a>(entry: &'a Value, name: &str) -> &'a str {
    entry[name].as_str().unwrap_or_default()
}

/// A run of `text` that starts with a digit, with the letters, hyphens, full stops, slashes
/// and bracketed parts attached to it: where it starts and ends. A provision word may touch
/// it, as in `s8-1`.
fn runs(text: &str) -> Vec<(usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| chars.get(i).map_or(' ', |c| c.1);
    let (mut runs, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        let word: String = {
            let before = chars[..i].iter().rev().map(|c| c.1);
            let word: Vec<char> = before.take_while(|c| c.is_alphanumeric()).collect();
            word.iter().rev().collect::<String>().to_lowercase()
        };
        let touched = matches!(&*word, "" | "s" | "ss" | "sec" | "section" | "reg" | "div");
        if !at(i).is_ascii_digit() || !touched {
            i += 1;
            continue;
        }
        let start = i;
        // `810-S46` is 2 numbers, and so is `5,000-10,000`.
        let thousands = start > 1 && at(start - 1) == ',' && at(start - 2).is_ascii_digit();
        let parts = |i: usize| {
            let next = |n: usize| at(i + n).is_ascii_digit();
            let amount = (2..5).any(|n| (1..n).all(next) && at(i + n) == ',' && next(n + 1));
            (matches!(at(i + 1), 's' | 'S') && next(2)) || (thousands && i == start + 3 && amount)
        };
        loop {
            while at(i).is_alphanumeric() {
                i += 1;
            }
            let part = (1..8).find(|n| at(i) == '(' && !at(i + n).is_alphanumeric());
            if part.is_some_and(|n| n > 1 && at(i + n) == ')') {
                i += part.unwrap() + 1;
            } else if at(i - 1) != ')'
                && "-‐‑−./".contains(at(i))
                && at(i + 1).is_alphanumeric()
                && !parts(i)
            {
                i += 1;
            } else {
                break;
            }
        }
        let end = chars.get(i).map_or(text.len(), |c| c.0);
        runs.push((chars[start].0, end));
    }
    runs
}

/// The digits a run starts with, as an entry's key may write the rest of it another way.
fn digits(run: &str) -> String {
    run.chars().take_while(char::is_ascii_digit).collect()
}

/// `draft` cut at each stop before a capital or a bracket, blank line, table bar and list
/// item.
fn sentences(draft: &str) -> Vec<(usize, &str)> {
    static CUT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[.!?]\s+[A-Z(]|\n\s*\n|\||\n[ \t>]*(?:[*•+-]|\d{1,3}[.)]|\d+\.\d+)[ \t]")
            .unwrap()
    });
    let mut from = 0;
    let mut sentences = Vec::new();
    for cut in CUT.find_iter(draft) {
        sentences.push((from, &draft[from..=cut.start()]));
        from = cut.start() + 1;
    }
    sentences.push((from, &draft[from..]));
    sentences
}

/// A provision word or sign, or a ruling prefix, with a number.
static CITES: LazyLock<Regex> = LazyLock::new(|| {
    let words = r"(?i:(?:sub-?)*(?:sections?|secs?|ss?|paragraphs?|paras?|divisions?|divs?|clauses?|cls?|cll|items?|regulations?|regs?))\b\.?|§§?";
    let gap = r#"\s*(?:nos?\.? |numbers? )?[(\["“'‘]?"#;
    let lead = r#"(?:^|[\s("“\[]|[\s(]['‘])"#;
    Regex::new(&format!(
        r"{lead}(?:(?:{words}){gap}\d|(?:TR|PCG|GSTR|LCR|PS LA) (?:19|20)\d\d/\d)"
    ))
    .unwrap()
});
/// The name or initials of an Act that the index or the command knows.
static KNOWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:ITAA ?(?:19)?(?:36|97)|TAA 1953|GST Act|Corporations Act 2001|Income Tax Assessment Act 19\d\d)\b")
        .unwrap()
});
/// A year that ends an instrument's name and an Act's Schedule.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:Act|Regulations?|Regs?|Rules?)\s(?:18|19|20)\d\d(?:$|[^\w/])|\b(?:ITAA|TAA)\s?(?:19)?(?:36|53|97)\b|\bSch(?:edule)? \d+\w*")
        .unwrap()
});

/// The numbers an entry accounts for: those that unread and skipped text quotes, and the key
/// of a citation, with the last number of its range.
pub fn accounted(entry: &Value) -> Vec<String> {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:\s*[(\[][^()\[\]]*[)\]])*\s*(?:to\s|[‒–—―-])\s*$").unwrap()
    });
    let text = field(entry, "citation");
    let runs = runs(text);
    let of = |run: &(usize, usize)| digits(&text[run.0..run.1]);
    if matches!(field(entry, "outcome"), "unread" | "skipped") {
        return runs.iter().map(of).collect();
    }
    let mut numbers = vec![digits(field(entry, "key"))];
    let first = runs.iter().position(|run| of(run) == numbers[0]);
    let first = first.expect("a citation quotes its number");
    // A number in a note between the 2, as in `ss 97 (but not 98) to 99`, is no end of it.
    let mut later = runs[first + 1..].iter();
    let last = later.find(|last| RANGE.is_match(&text[runs[first].1..last.0]));
    numbers.extend(last.map(of));
    numbers
}

/// The numbers of the citing sentences of `draft` that are in no entry, and any number that
/// is in more entries than the draft has places for. One in an Act's name or a quotation is
/// covered by the entry for that.
pub fn miscounted(draft: &str, entries: &[Value]) -> Vec<String> {
    let mut listed: BTreeMap<String, i32> = BTreeMap::new();
    for number in entries.iter().flat_map(accounted) {
        *listed.entry(number).or_default() += 1;
    }
    let quoted = |at: usize| {
        let texts = entries.iter().flat_map(|e| e["quotations"].as_array());
        let mut texts = texts.flatten().map(|q| field(q, "quote"));
        texts.any(|text| {
            let mut found = draft.match_indices(text);
            found.any(|(from, _)| !text.is_empty() && from <= at && at < from + text.len())
        })
    };
    let (mut needed, mut places) = (BTreeMap::new(), BTreeMap::new());
    let draft = &draft.replace('_', " ");
    // `(2)` in `ss 8-1(1) and (2)` is part of the citation that quotes it.
    let part = |number: &str| {
        let mut texts = entries.iter().map(|e| field(e, "citation"));
        texts.any(|text| text.contains(&format!("({number}")))
    };
    for (from, sentence) in sentences(draft) {
        let mut plain = sentence.to_string();
        for name in NAMED.find_iter(sentence) {
            plain.replace_range(name.range(), &"-".repeat(name.len()));
        }
        let cites = CITES.is_match(&plain) || KNOWN.is_match(sentence);
        for name in NAMED.find_iter(sentence) {
            for (start, end) in runs(name.as_str()) {
                *places
                    .entry(digits(&name.as_str()[start..end]))
                    .or_default() += 1;
            }
        }
        for (start, end) in runs(&plain) {
            let number = digits(&plain[start..end]);
            *places.entry(number.clone()).or_default() += 1;
            let covered = quoted(from + start) || (plain[..start].ends_with('(') && part(&number));
            *needed.entry(number).or_default() += i32::from(cites && !covered);
        }
    }
    let of =
        |counts: &BTreeMap<String, i32>, number: &str| counts.get(number).copied().unwrap_or(0);
    let missing = needed.iter().filter(|(n, count)| of(&listed, n) < **count);
    let extra = listed.iter().filter(|(n, count)| of(&places, n) < **count);
    missing.chain(extra).map(|(n, _)| n.clone()).collect()
}
