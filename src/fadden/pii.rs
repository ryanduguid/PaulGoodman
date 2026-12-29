// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden/pii_patterns.py`'s detectors for the ported stages: personal names
//! beside registration numbers, and digests of contact details (email, phone,
//! tax file number) that never carry the identifier itself. The patterns are
//! the Python module's, unchanged; the Python distribution stages still use it.
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::{Exc, sha256_hex};
use crate::py;
use crate::pyjson::{self, Json};
use crate::pyre;
use crate::pyvalue;

const TOKEN: &str = "[A-Z][A-Za-z'\u{2019}-]{1,20}";
const REGNO: &str = r"\b\d{8}\b";
const EMAIL: &str = r"\b[\w.+-]+@[\w-]+(?:\.[\w-]+)+\b";
macro_rules! phone_numbers {
    () => {
        concat!(
            r"\(0\d\)[\s-]?\d{4}[\s-]?\d{4}",
            r"|0[2-8][\s-]?\d{4}[\s-]?\d{4}",
            r"|04\d{2}[\s-]?\d{3}[\s-]?\d{3}",
            r"|\+61[\s-]?(?:\(0\)[\s-]?)?\d(?:[\s-]?\d){8}",
            r"|\+61[\s-]?\(0?\d\)[\s-]?\d(?:[\s-]?\d){7}",
            r"|1[38]00[\s-]?\d{3}[\s-]?\d{3}",
        )
    };
}
const PHONE: &str = concat!(
    r"(?<!\d)(?<!\d\.)(?:",
    phone_numbers!(),
    r"|(?<!\d-)13[\s-]?\d{2}[\s-]?\d{2}(?!-\d)",
    r")(?!\d)"
);
const TFN: &str =
    "\\b(?:tax file number|TFN)\\b\\s*(?:[.:\u{2013}-]\\s*)?(\\d(?:[\\s-]?\\d){7,8})(?![\\s-]?\\d)";
const TFN_BARE: &str = r"(?<![\d$])(?<![\d$][\s-])(\d{3}([\s-]?)\d{3}\2\d{3})(?![\s-]?\d)";

/// Each contact pattern without its lookarounds and backreference, so it
/// matches wherever the exact pattern could, and more. Lookaround keeps the
/// exact patterns off the regex crate's fast engines; these supersets run on
/// them. Only the possible start positions need the exact pattern, even in
/// a multi-volume Act that contains a few number-like strings.
const PHONE_ANY: &str = concat!("(?:", phone_numbers!(), r"|13[\s-]?\d{2}[\s-]?\d{2})");
const TFN_ANY: &str = "tax file number|TFN";
const TFN_BARE_ANY: &str = r"\d{3}[\s-]?\d{3}[\s-]?\d{3}";
// Labelled numbers precede bare runs so the latter can exclude their spans.
const NUMBERS: [(&str, &str, &str, u8); 3] = [
    ("phone", PHONE, PHONE_ANY, 0),
    ("tfn", TFN, TFN_ANY, pyre::I),
    ("tfn", TFN_BARE, TFN_BARE_ANY, 0),
];
const STATUTORY: &str = concat!(
    r"\b(Act|Regulation|Schedule|Division|Subdivision|Part|Chapter|Section|",
    r"Commissioner|Minister|Treasurer|Commonwealth|Australian|Australia|Board|",
    r"Tax|Taxation|Income|Superannuation|Court|Tribunal|Determination|Notice|",
    r"Instrument|Amendment|January|February|March|April|May|June|July|August|",
    r"September|October|November|December)\b",
);
/// Weighted mod-11 check-digit sum every issued nine-digit TFN satisfies.
const TFN_WEIGHTS: [u32; 9] = [1, 4, 3, 7, 5, 8, 6, 9, 10];

fn name_pattern() -> String {
    format!(r"\b{TOKEN},?\s+{TOKEN}(?:\s+{TOKEN})?\b")
}

/// `is_statutory(candidate)`: a NAME match that is legislative vocabulary.
fn is_statutory(candidate: &str) -> bool {
    if pyre::re(STATUTORY, 0).is_match(candidate) {
        return true;
    }
    let all_caps = candidate
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|t| t.len() > 1 && t.chars().all(|c| c.is_ascii_uppercase()));
    all_caps && pyre::re(STATUTORY, pyre::I).is_match(candidate)
}

/// `private_person_registration_details(text)`: the NAME matches that survive
/// the statutory filter, and the 8-digit registration numbers.
pub fn private_person_registration_details(text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let names = pyre::re(&name_pattern(), 0)
        .find_iter(text)
        .filter(|name| !is_statutory(name))
        .map(str::to_string)
        .collect();
    let numbers = pyre::re(REGNO, 0)
        .find_iter(text)
        .map(str::to_string)
        .collect();
    (names, numbers)
}

/// `has_private_person_registration_pair(text)`.
pub fn has_private_person_registration_pair(text: &str) -> bool {
    crate::static_re!(REGNO, 0).is_match(text)
        && crate::static_re!(&name_pattern(), 0)
            .find_iter(text)
            .any(|name| !is_statutory(name))
}

fn plausible_tfn(value: &str) -> bool {
    let digits: Vec<u32> = value.chars().filter_map(py::decimal_value).collect();
    digits.len() == 9
        && digits
            .iter()
            .zip(TFN_WEIGHTS)
            .map(|(d, w)| d * w)
            .sum::<u32>()
            % 11
            == 0
}

/// `_contact_value(kind, match)`: the normalised identifier a digest covers.
fn contact_value(kind: &str, value: &str) -> String {
    if kind == "email" {
        return py::casefold(py::strip(value));
    }
    let digits: String = value.chars().filter(|&c| py::is_decimal(c)).collect();
    if kind == "phone" && value.starts_with("+61") {
        // International notation of a national number gets the same digest.
        let rest: String = digits.chars().skip(2).collect();
        return if rest.starts_with('0') {
            rest
        } else {
            format!("0{rest}")
        };
    }
    digits
}

/// `(kind, sha256)` for each contact in `text`, never the identifier: each
/// match in the text as written, then each further match in the text as
/// rendered (HTML character references decoded once, then NFKC-normalised),
/// so a full-width `@` or an `&#64;` does not hide a contact, then each further
/// match in either text with its invisible characters removed ([`INVISIBLE`]),
/// so a zero-width space does not hide one, then with controls removed too
/// ([`INVISIBLE_OR_CONTROL`]), so a NUL does not, then in the rendered text as
/// shown, in display order ([`display_order`]) with each of [`DASHES`] read as
/// a hyphen-minus, so neither a right-to-left override nor a non-breaking
/// hyphen does, with invisible characters removed and then with controls
/// removed too. The rendered text is NFKC-normalised again after a removal. The text as written is still read because NFKC can
/// turn a superscript into a digit a pattern refuses to follow, each text is
/// still read with its invisible characters because removing one can join a
/// contact to the text after it, and with its controls because a control
/// beside a contact can be all that separates it from the text before it.
/// Each reading's matches keep their own digests, so the digests reported are
/// exactly those any reading gives.
pub fn contact_fingerprints(text: &str) -> Vec<(&'static str, String)> {
    let rendered: String = crate::html::unescape(text).nfkc().collect();
    let displayed = display_order(&rendered);
    // A removed character can leave a pair NFKC composes, such as a letter
    // and a combining accent a combining grapheme joiner kept apart.
    fn composed(removed: Cow<'_, str>) -> Cow<'_, str> {
        match removed {
            Cow::Owned(removed) => Cow::Owned(removed.nfkc().collect()),
            unchanged => unchanged,
        }
    }
    let shown = |hidden: &Regex| -> String {
        composed(hidden.replace_all(&displayed, "")).replace(DASHES, "-")
    };
    let readings: [&str; 8] = [
        text,
        &rendered,
        &INVISIBLE.replace_all(text, ""),
        &composed(INVISIBLE.replace_all(&rendered, "")),
        &INVISIBLE_OR_CONTROL.replace_all(text, ""),
        &composed(INVISIBLE_OR_CONTROL.replace_all(&rendered, "")),
        &shown(&INVISIBLE),
        &shown(&INVISIBLE_OR_CONTROL),
    ];
    let mut found = fingerprints_as_written(text);
    for (i, reading) in readings.iter().enumerate().skip(1) {
        if readings[..i].contains(reading) {
            continue;
        }
        // shortcut: a further reading's match pairs with an earlier match of
        // the same digest, not the same place, so occurrence counts can be off
        // by the matches one reading alone finds (a contact in mixed forms
        // counts twice). The digests reported, which the gates test, are exact.
        // Pairing by source offset would need offsets mapped through decoding,
        // NFKC and removal.
        let mut unmatched = found.clone();
        for finding in fingerprints_as_written(reading) {
            match unmatched.iter().position(|f| *f == finding) {
                Some(i) => {
                    unmatched.swap_remove(i);
                }
                None => found.push(finding),
            }
        }
    }
    found
}

/// The characters Unicode marks `Default_Ignorable_Code_Point` or as format
/// characters (general category `Cf`), which a renderer shows as nothing: the
/// soft hyphen, zero-width space, non-joiner and joiner, word joiner, byte
/// order mark, combining grapheme joiner, direction marks and controls,
/// variation selectors, Hangul fillers, interlinear annotation marks and tag
/// characters amongst them.
static INVISIBLE: LazyLock<Regex> = LazyLock::new(|| {
    // shortcut: the properties as the regex crate's Unicode tables give them
    // (Unicode 16 in regex-syntax 0.8.11). A character that shows as a blank
    // cell, such as U+2800 BRAILLE PATTERN BLANK, is kept: it reads as a gap,
    // as a space does. Add such characters here if the corpus uses one inside
    // a contact.
    Regex::new(r"[\p{Default_Ignorable_Code_Point}\p{Cf}]").expect("pattern")
});

/// [`INVISIBLE`] and the controls (`Cc`) other than white space, which a
/// renderer need not show, such as a NUL a JSON escape decodes to.
static INVISIBLE_OR_CONTROL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{Default_Ignorable_Code_Point}\p{Cf}\p{Cc}--\s]").expect("pattern")
});

/// The dashes NFKC keeps that a reader takes for the hyphen-minus the contact
/// patterns accept: hyphen (NFKC's form of the non-breaking hyphen the
/// Register's EPUBs use), figure dash, en dash and minus sign.
const DASHES: [char; 4] = ['\u{2010}', '\u{2012}', '\u{2013}', '\u{2212}'];

/// `text` in the order a renderer shows it, by the Unicode bidirectional
/// algorithm with each paragraph one line: under a right-to-left override a
/// contact written backwards shows forwards, and right-to-left marks can show
/// a contact's parts in another order than they are written. A parenthesis
/// at a right-to-left level shows mirrored (rule L4), so `(20)` written
/// backwards shows as `(02)`. Text with no right-to-left character or control
/// shows as written.
fn display_order(text: &str) -> Cow<'_, str> {
    use unicode_bidi::{BidiClass, BidiInfo, bidi_class};
    let right_to_left = |c| {
        matches!(
            bidi_class(c),
            BidiClass::R | BidiClass::AL | BidiClass::RLE | BidiClass::RLO | BidiClass::RLI
        )
    };
    if !text.chars().any(right_to_left) {
        return Cow::Borrowed(text);
    }
    let bidi = BidiInfo::new(text, None);
    let mut shown = String::with_capacity(text.len());
    for paragraph in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let run_text = &text[run.clone()];
            if levels[run.start].is_rtl() {
                // shortcut: mirrors only the parentheses, the one mirrored
                // pair the contact patterns use; unicode-bidi has no mirroring
                // table.
                shown.extend(run_text.chars().rev().map(|c| match c {
                    '(' => ')',
                    ')' => '(',
                    c => c,
                }));
            } else {
                shown.push_str(run_text);
            }
        }
    }
    Cow::Owned(shown)
}

/// Whether the text immediately before a bare nine-digit run labels it as an
/// Australian Company Number (`ACN` or `A.C.N.`), not a tax file number.
fn is_acn_prefix(before: &str) -> bool {
    let trimmed =
        before.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '\u{2013}'));
    ["a.c.n.", "acn"].into_iter().any(|label| {
        trimmed
            .len()
            .checked_sub(label.len())
            .filter(|&split| trimmed.is_char_boundary(split))
            .is_some_and(|split| {
                trimmed[split..].eq_ignore_ascii_case(label)
                    && trimmed[..split]
                        .chars()
                        .next_back()
                        .is_none_or(|c| !c.is_alphanumeric())
            })
    })
}

/// `contact_fingerprints(text)` of the Python module: each contact match in
/// pattern order. A bare nine-digit run counts only outside a labelled TFN,
/// not labelled as an ACN, and with a valid check digit.
fn fingerprints_as_written(text: &str) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    if text.contains('@') {
        for email in crate::static_re!(EMAIL, 0).find_iter(text) {
            found.push((
                "email",
                sha256_hex(contact_value("email", email).as_bytes()),
            ));
        }
    }
    let mut labelled = Vec::new();
    for (kind, pattern, prefix, flags) in NUMBERS {
        let exact = pyre::re(pattern, flags);
        let possible = pyre::re(prefix, flags);
        for c in exact.captures_at_candidates(text, &possible) {
            let value = c.get(usize::from(kind == "tfn")).expect("number capture");
            if pattern == TFN {
                labelled.push((value.start(), value.end()));
            } else if pattern == TFN_BARE {
                let inside = labelled
                    .iter()
                    .any(|&(s, e)| s <= value.start() && value.end() <= e);
                if inside || is_acn_prefix(&text[..value.start()]) || !plausible_tfn(value.as_str())
                {
                    continue;
                }
            }
            let normalised = contact_value(kind, value.as_str());
            let digest = sha256_hex(normalised.as_bytes());
            found.push((kind, digest));
        }
    }
    found
}

/// One approved organisational contact: `(kind, sha256, register_id)`.
pub type Approved = (String, String, String);

/// `load_contact_allowlist(path)`: the hashed organisational-contact policy,
/// strictly validated.
pub fn load_contact_allowlist(path: &str) -> Result<Vec<Approved>, Exc> {
    let text = crate::pyio::read_text(path)?;
    let document = pyjson::loads_standard(&text).map_err(super::json_error)?;
    let has_keys = |value: &Json, keys: &[&str]| value.has_exactly(keys);
    if !has_keys(&document, &["schema_version", "entries"]) {
        return Err(Exc::value("invalid contact allowlist document"));
    }
    let entries = match document.at("entries") {
        Json::Array(items)
            if pyvalue::py_eq(document.at("schema_version"), &Json::Int(1.into())) =>
        {
            items
        }
        _ => return Err(Exc::value("unsupported contact allowlist schema")),
    };
    let sha = pyre::re(r"[0-9a-f]{64}\Z", 0);
    let rid_re = pyre::re(r"[A-Z]\d{4}[A-Z]\d{5}\Z", 0);
    let full =
        |re: &pyre::Re, value: &Json| value.as_str().is_some_and(|s| re.match_at(s, 0).is_some());
    let mut approved: Vec<Approved> = Vec::new();
    for entry in entries {
        if !has_keys(entry, &["kind", "sha256", "register_id", "reason"]) {
            return Err(Exc::value("invalid contact allowlist entry"));
        }
        let kind = entry.at("kind");
        if matches!(kind, Json::Array(_) | Json::Object(_)) {
            return Err(Exc::Type(format!(
                "cannot use '{0}' as a set element (unhashable type: '{0}')",
                pyvalue::type_name(kind)
            )));
        }
        if !matches!(kind.as_str(), Some("email" | "phone")) {
            return Err(Exc::value("invalid contact allowlist kind"));
        }
        if !full(&sha, entry.at("sha256")) {
            return Err(Exc::value("invalid contact allowlist digest"));
        }
        if !full(&rid_re, entry.at("register_id")) {
            return Err(Exc::value("invalid contact allowlist register id"));
        }
        let reason = entry.at("reason");
        let blank = match reason {
            Json::Str(s) => s
                .code_points()
                .iter()
                .all(|&cp| char::from_u32(cp).is_some_and(py::is_space)),
            _ => true,
        };
        if blank {
            return Err(Exc::value("invalid contact allowlist reason"));
        }
        let reason_text = pyvalue::points_lossy(&pyvalue::str_points(reason));
        if !contact_fingerprints(&reason_text).is_empty() {
            return Err(Exc::value(
                "contact allowlist reason contains a raw identifier",
            ));
        }
        let key = (
            kind.as_str().unwrap_or_default().to_string(),
            entry.at("sha256").as_str().unwrap_or_default().to_string(),
            entry
                .at("register_id")
                .as_str()
                .unwrap_or_default()
                .to_string(),
        );
        if approved.contains(&key) {
            return Err(Exc::value("duplicate contact allowlist entry"));
        }
        approved.push(key);
    }
    Ok(approved)
}

fn expect_engines_agree(agree: bool, pattern: &str, text: &str) -> Result<(), String> {
    if !agree {
        return Err(format!("{pattern:?} differs between engines on {text:?}"));
    }
    Ok(())
}

/// The `pattern_engines` fuzz target's invariant for one input: wherever a
/// detector's pattern runs on the regex crate, it finds the same groups at
/// the same places as `fancy_regex`. Candidate searches must also return every
/// group at the same offset as an unrestricted search.
#[doc(hidden)]
pub fn check_engines(data: &[u8]) -> Result<(), String> {
    let text = String::from_utf8_lossy(data);
    let name = name_pattern();
    let patterns: [(&str, u8); 10] = [
        (&name, 0),
        (REGNO, 0),
        (EMAIL, 0),
        (PHONE, 0),
        (PHONE_ANY, 0),
        (TFN_ANY, pyre::I),
        (TFN_BARE_ANY, 0),
        (TFN_BARE, 0),
        (STATUTORY, 0),
        (STATUTORY, pyre::I),
    ];
    for (_, pattern, prefix, flags) in NUMBERS {
        let exact = pyre::re(pattern, flags);
        let possible = pyre::re(prefix, flags);
        let fast = exact
            .captures_at_candidates(&text, &possible)
            .map(pyre::Caps::spans);
        expect_engines_agree(
            fast.eq(exact.captures_iter(&text).map(pyre::Caps::spans)),
            pattern,
            &text,
        )?;
    }
    patterns.into_iter().try_for_each(|(pattern, flags)| {
        expect_engines_agree(
            pyre::re(pattern, flags).engines_agree(&text),
            pattern,
            &text,
        )
    })
}

/// The fuzz target's invariants for one input (fuzz/fuzz_targets): every
/// reported name and registration number occurs in the text, and every
/// contact fingerprint names a known kind and carries a SHA-256 digest, never
/// the identifier. The seed corpus replays through this in the unit tests.
pub fn check_one_input(data: &[u8]) -> Result<(), String> {
    let text = String::from_utf8_lossy(data);
    check_findings(
        &text,
        &private_person_registration_details(&text),
        &contact_fingerprints(&text),
    )
}

/// `check_one_input`'s invariants over what the detectors reported for `text`.
pub fn check_findings(
    text: &str,
    (names, numbers): &(BTreeSet<String>, BTreeSet<String>),
    fingerprints: &[(&str, String)],
) -> Result<(), String> {
    if !names
        .iter()
        .chain(numbers)
        .all(|found| text.contains(found.as_str()))
    {
        return Err("a reported match is not in the text".into());
    }
    let reported_pair = !names.is_empty() && !numbers.is_empty();
    if has_private_person_registration_pair(text) != reported_pair {
        return Err("registration pair disagrees with the reported matches".into());
    }
    for (kind, digest) in fingerprints {
        let hex = digest.len() == 64
            && digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if !matches!(*kind, "email" | "phone" | "tfn") || !hex {
            return Err(format!("malformed fingerprint ({kind:?}, {digest:?})"));
        }
    }
    Ok(())
}

/// A contact `(kind, sha256, register_id)` that no allowlist entry approves.
pub type Unapproved = (&'static str, String, String);

/// `unapproved_contact_fingerprints(text, register_id, approved)`, sorted: a
/// tax file number is never approved.
pub fn unapproved_contact_fingerprints(
    text: &str,
    register_id: &str,
    approved: &[Approved],
) -> Vec<Unapproved> {
    let mut found: Vec<Unapproved> = contact_fingerprints(text)
        .into_iter()
        .filter(|(kind, digest)| {
            *kind == "tfn"
                || !approved
                    .iter()
                    .any(|(k, d, r)| k == kind && d == digest && r == register_id)
        })
        .map(|(kind, digest)| (kind, digest, register_id.to_string()))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// A JSON row's privacy findings, as `privacy_findings_in_file` gives a file's:
/// whether its decoded strings and numbers, keys and nested values included,
/// pair a name with a registration number, across fields as the file scan
/// would, and their unapproved contacts. JSON escapes can hide either from the
/// file scan. Contacts are sought in each value alone: joined, the end of one
/// and the start of the next can read as a phone number.
pub fn privacy_findings_in_row(
    row: &Json,
    register_id: &str,
    approved: &[Approved],
) -> (bool, Vec<Unapproved>) {
    let mut strings = Vec::new();
    decoded_strings(row, &mut strings);
    let (mut names, mut numbers, mut contacts) = (false, false, Vec::new());
    for text in &strings {
        let (n, r) = private_person_registration_details(text);
        names |= !n.is_empty();
        numbers |= !r.is_empty();
        contacts.extend(unapproved_contact_fingerprints(text, register_id, approved));
    }
    contacts.sort();
    contacts.dedup();
    (names && numbers, contacts)
}

/// Every string in a JSON value, keys included, decoded, and every number as
/// Python writes it: a registration number can be a JSON number.
fn decoded_strings(value: &Json, out: &mut Vec<String>) {
    let decode = |s: &pyjson::PyStr| pyvalue::points_lossy(&s.code_points());
    match value {
        Json::Str(s) => out.push(decode(s)),
        Json::Int(_) | Json::Float(_) => out.push(pyvalue::repr(value)),
        Json::Array(items) => items.iter().for_each(|item| decoded_strings(item, out)),
        Json::Object(fields) => {
            for (key, item) in fields {
                out.push(decode(key));
                decoded_strings(item, out);
            }
        }
        _ => {}
    }
}

/// Whether a privacy check could not read a file: `OSError` or `UnicodeError`.
pub fn unreadable(error: &Exc) -> bool {
    match error {
        Exc::Os(_) => true,
        Exc::Value { class, .. } => class.starts_with("Unicode"),
        _ => false,
    }
}

/// `privacy_findings_in_file(path, register_id, approved)`: whether the file
/// pairs a name with a registration number, and its unapproved contacts. A
/// file that is not UTF-8, or carries C0 or C1 controls other than tab, line
/// endings and form feed, is refused as `UnicodeError`.
pub fn privacy_findings_in_file(
    path: &str,
    register_id: &str,
    approved: &[Approved],
) -> Result<(bool, Vec<Unapproved>), Exc> {
    let text = crate::pyio::read_text(path)?;
    refuse_controls(&text)?;
    Ok((
        has_private_person_registration_pair(&text),
        unapproved_contact_fingerprints(&text, register_id, approved),
    ))
}

/// Refuse, as `UnicodeError`, text carrying C0 or C1 controls other than tab,
/// line endings and form feed.
pub fn refuse_controls(text: &str) -> Result<(), Exc> {
    let binary = text.chars().any(|c| {
        let cp = u32::from(c);
        (cp < 32 && !matches!(c, '\t' | '\n' | '\r' | '\x0c')) || (127..=159).contains(&cp)
    });
    if binary {
        return Err(Exc::Value {
            class: "UnicodeError",
            message: "redistributed file contains binary control bytes".into(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_reject_a_missing_registration_pair() {
        let text = "| Smith, John | 12345678 | s 30-15 |";
        let mut pair = private_person_registration_details(text);
        assert!(check_findings(text, &pair, &[]).is_ok());
        pair.1.clear();
        assert_eq!(
            check_findings(text, &pair, &[]).unwrap_err(),
            "registration pair disagrees with the reported matches"
        );
    }

    #[test]
    fn candidate_search_matches_whole_text_including_overlaps() {
        for text in [
            "1.13 1300 123 456",
            "213 13 24 68 and 13 24 68-1",
            "13 1300 123 456",
            "xTFN 123456789 TFN: 123 456 789",
            "ə\u{301}TFN １２３４５６７８９ and 123 456-789 012 345",
            "$123 456 789 012 and １２３ ４５６ ７８９",
            "1300123456 1300123456 +61 (02) 1234 5678",
        ] {
            check_engines(text.as_bytes()).expect("all contact spans must agree");
        }
        let expected = contact_fingerprints("1300 123 456");
        assert_eq!(expected.len(), 1);
        assert_eq!(contact_fingerprints("1.13 1300 123 456"), expected);
    }

    #[test]
    fn allowlist_reason_unreadable_os_and_engine_check() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("allow.json");
        std::fs::write(
            &path,
            r#"{"schema_version":1,"entries":[{"register_id":"A","kind":"email","sha256":"0000000000000000000000000000000000000000000000000000000000000000","reason":123}]}"#,
        )
        .unwrap();
        assert!(load_contact_allowlist(&path.to_string_lossy()).is_err());
        assert!(expect_engines_agree(false, "p", "t").is_err());
        let os = crate::pyos::OsError::new(
            &std::io::Error::other("io"),
            None,
            crate::pyos::Style::Errno,
        );
        assert!(unreadable(&Exc::Os(os)));
    }
}
