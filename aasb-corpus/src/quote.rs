// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move quote logic into its own module.

use super::{HashMap, Result, Value, json, literal};

// Fewer consecutive words than this are too common to locate a quotation.
const PARTIAL_MIN_WORDS: usize = 4;

/// The longest quotation graded, in characters as the MCP schema's `maxLength` counts them.
/// Grading costs page words times quotation words on every page searched.
pub(super) const MAX_QUOTE_CHARS: usize = 16_384;

/// The longest quotation graded, in words: almost twice the 1,071 words of the 2026-10-15
/// snapshot's longest page, which bounds any quotation that one page can hold.
pub(super) const MAX_QUOTE_WORDS: usize = 2_048;

/// The longest page graded, in words: almost 4 times the 2026-10-15 snapshot's longest page.
/// With `MAX_QUOTE_WORDS` it bounds one page's partial grading at about 8.4 million steps.
pub(super) const MAX_PAGE_WORDS: usize = 4_096;

/// A word at either end of a quotation must be complete. Punctuation may
/// abut text, for example a clause "(a)" in "12(a)ii".
fn contains_quote(text: &str, quote: &str) -> bool {
    let word = |c: char| {
        c.is_alphanumeric() || c == '_' || unicode_normalization::char::is_combining_mark(c)
    };
    let first = quote.chars().next().expect("nonblank quotation");
    let left = word(first);
    let right = quote.ends_with(word);
    let mut from = 0;
    while let Some(offset) = text[from..].find(quote) {
        let start = from + offset;
        if !(left && text[..start].ends_with(word)
            || right && text[start + quote.len()..].starts_with(word))
        {
            return true;
        }
        // A later valid match can overlap this one, as in "xnet net net".
        from = start + first.len_utf8();
        if left {
            from = text.len() - text[from..].trim_start_matches(word).len();
        }
    }
    false
}

pub(super) struct QuoteScratch {
    pub(super) run: Vec<usize>,
    pub(super) seen: Vec<u64>,
    pub(super) step: u64,
}

impl QuoteScratch {
    pub(super) fn new(quote_len: usize) -> Self {
        Self {
            run: vec![0; quote_len + 1],
            seen: vec![0; quote_len + 1],
            step: 0,
        }
    }
}

/// Precomputed normalised quotation and descending 1-based word positions for sparse DP.
pub(super) struct PreparedQuote<'a> {
    pub(super) raw: &'a str,
    pub(super) norm: &'a str,
    pub(super) words: &'a [&'a str],
    pub(super) positions: HashMap<&'a str, Vec<usize>>,
}

impl<'a> PreparedQuote<'a> {
    pub(super) fn new(raw: &'a str, norm: &'a str, words: &'a [&'a str]) -> Result<Self> {
        if words.is_empty() {
            return Err("a blank quotation is not valid".into());
        }
        let mut positions: HashMap<&str, Vec<usize>> = HashMap::new();
        for (idx, &word) in words.iter().enumerate().rev() {
            positions.entry(word).or_default().push(idx + 1);
        }
        Ok(Self {
            raw,
            norm,
            words,
            positions,
        })
    }

    pub(super) fn longest_run(
        &self,
        page_words: &[&str],
        scratch: &mut QuoteScratch,
    ) -> (usize, usize) {
        // Advance past the previous page's last step so no run carries over.
        scratch.step += 2;
        let (mut length, mut end) = (0, 0);
        for &word in page_words {
            let step = scratch.step;
            scratch.step += 1;
            if let Some(indices) = self.positions.get(word) {
                for &j in indices {
                    let prev = if scratch.seen[j - 1] == step - 1 {
                        scratch.run[j - 1]
                    } else {
                        0
                    };
                    let next = prev + 1;
                    scratch.run[j] = next;
                    scratch.seen[j] = step;
                    if next > length {
                        (length, end) = (next, j);
                    }
                }
            }
        }
        (length, end)
    }

    pub(super) fn grade(&self, text: &str, scratch: &mut QuoteScratch) -> Result<Value> {
        let norm_text = literal(text);
        let page_words: Vec<&str> = norm_text.split_whitespace().collect();
        if page_words.len() > MAX_PAGE_WORDS {
            return Err("an indexed page over 4,096 words is not graded; rebuild the index".into());
        }
        if contains_quote(text, self.raw) {
            return Ok(json!({"grade":"exact"}));
        }
        if ((norm_text != text || self.norm != self.raw) && contains_quote(&norm_text, self.norm))
            || page_words
                .windows(self.words.len())
                .any(|window| window == self.words)
        {
            return Ok(json!({"grade":"normalised"}));
        }
        if self.words.len() < PARTIAL_MIN_WORDS {
            return Ok(json!({"grade":"none"}));
        }
        let (length, end) = self.longest_run(&page_words, scratch);
        if length < PARTIAL_MIN_WORDS {
            return Ok(json!({"grade":"none"}));
        }
        Ok(
            json!({"grade":"partial","matched_words":length,"quote_words":self.words.len(),
            "first_matched_word":end - length + 1}),
        )
    }
}

pub(super) fn grade_rank(grade: &Value) -> (usize, u64) {
    let rank = match grade["grade"].as_str() {
        Some("exact") => 3,
        Some("normalised") => 2,
        Some("partial") => 1,
        _ => 0,
    };
    (rank, grade["matched_words"].as_u64().unwrap_or(0))
}
