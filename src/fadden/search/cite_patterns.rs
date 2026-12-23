// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The patterns `cite_scan` reads a draft with.
use std::sync::{Arc, LazyLock};

use super::{CLAUSE_VERB, LABEL, SOURCE_WORDS, YEAR, in_title};
use crate::pyre::{self, Re};

/// Where a word may start: `'s 999'` holds one, and `Act's 2 parts` and `U.S. 100` do not.
const WORD_START: &str = r"(?<![^\W_])(?<![^\W_]['’])(?<!\bU\.)";
/// White space that crosses no blank line.
const SPACE: &str = r"(?:(?!\s*\n\s*\n)\s*)";
/// Provision words, long or short. `Class::of` tells them apart by their first letters.
const WORDS: &str = r"(?:(?i:(?:sub-?){0,2}(?:sections?|sects?|sctns?|secs?|ss?|paragraphs?|paras?|divisions?|divs?|clauses?|cls?|items?|regulations?|regs?))|§§?)";
/// A number joined to one before it, or a bracketed part of it such as `(2)(a)`.
const PARTS: &str = r"(?:\([0-9A-Za-z]{1,6}\))+";
/// A number in any shape, read or not, with one hyphen that ends its line.
const TOKEN: &str = r"\d\w*(?:[.‐‑−/-]+(?:\n[ \t]*(?=\d))?\w+)*(?:\([^()\s]{1,6}\))*";
/// Dashes, minus signs and hyphens.
const DASH: &str = "[‒–—―−‐‑-]";
/// Nouns that a number before them counts.
const COUNTED: &str = "clients?|customers?|people|persons?|staff|employees|taxpayers|companies|trusts|entities|partners|members|directors|parties|years?|months?|weeks?|days?|hours?|minutes?|seconds|items?|shares|units|dollars|cents|times|cases|invoices|payments|returns|assets|pages|copies|others?|points|steps";
/// Documents other than legislation that have numbered provisions.
const DOCUMENTS: &str = "(?:sub)?leases?|contracts?|agreements?|deeds?|polic(?:y|ies)|handbooks?|manuals?|guides?|memorand(?:um|a)|reports?|submissions?|judgments?|agendas?|minutes|invoices?|letters?|e-?mails?|memos?";
const MONTH: &str = r"(?:January|February|March|April|May|June|July|August|September|October|November|December|(?:Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\b\.?)";
/// A run of capitalised words that ends as a source's name does.
const NAME: &str = r"[A-Z][\w'’]*(?:\s+(?:of|and|the|for|to|on|[A-Z(][\w'’()-]*)){0,20}?\s+(?:Act|Regulations?|Rules)\b(?:\s+(?:18|19|20)\d{2}\b)?";
/// An Act's initials: `ITAA36`, `TAA`, `SISA` or `ITAA 1936`.
const INITIALS: &str = r"(?:[A-Z]{2,}\d{2,4}|[A-Z]{2,}\s+(?:18|19|20)\d{2}|[A-Z]{2,}A)\b(?!/)";
/// Between an Act named first and its provision.
const AFTER_ACT: &str = r"[*]*(?:\s*\(Cth\)[*]*)?(?:,?\s+Sch(?:edule|\.)?\s+\d+[A-Z]?)?,?\s+";
/// Provisions that `this` may name.
const PROVISIONS: &str =
    "(?:sub)?(?:section|paragraph|division)|part|chapter|item|(?:sub)?clause|provisions?";
/// The words of a plain lead-in to an Act.
const LEAD_IN: &str = r"(?i:see(?:\s+also)?|under|per|by|cf|both|(?:pursuant|according|refers?)\s+to|(?:for\s+the\s+)?(?:purposes?|terms|requirements|meaning)\s+of|(?:in\s+)?accordance\s+with)|(?<![Aa]s )\b[Ii]n";
/// Words that make an Act named before a comma something other than the source of the
/// provision after it, or that open a clause another one completes.
const CONTRASTS: &str = r"unlike|contrary|contrast|compared|despite|notwithstanding|amend(?:ed|s|ing)|repealed|replaced|inserted|commentary|handbook|manual|guide|memorandum|not|no|never|nor|neither|cannot|\w+n['’]t|unless|except(?:ing)?|exempt|without|(?:other|rather)\s+than|instead|outside|apart|exclud(?:ed|es|ing)|differs?|prevails?|overrides?|if|where|when|although|though|while|whilst|whereas|before|after|once|even";
/// Where a clause may start.
const ANCHOR: &str =
    r#"(?:\A|[.!?;:,]\s|\n[ \t]*\n|\n[ \t]*(?:[*•>-]|\d+[.)])[ \t]|(?<![A-Za-z,])\n|["“‘'(\[])\s*"#;
/// Where a clause may end.
const CLAUSE_END: &str = r#"[*]*["”’'\])]*(?:\s*(?:[.,;:!?)\]]|\Z)|\s*\n\s*\n|\s+(?:and|or|because|for|if|when|where|since|but|so|to|by|with|at|from|which|that|unless|until|while|whilst|in)\b)"#;
const FOLLOWING: &str =
    r"[*]*(?:\s*(?:ff\b|et\s+seq\b|onwards\b)|\s+and\s+following\b(?!\s+(?:the|this|that|an?)\b))";
/// The last word of a regulation's name before `Regulations 1994`. A word that starts a
/// sentence may be no part of a name, as in `Since Regulation 1994 applies`.
const TITLE_LEAD: &str = r"(?:\)|\b[A-Z]{2,}|[\w)]\s+[A-Z][\w'’]*)\s+\Z";

/// An ATO ruling, by its prefix or in words. A prefix that is also an ordinary
/// abbreviation needs a year and a slash after it; `IT` alone may have a number.
fn ruling() -> String {
    let number = r"\d{2,4}/[Dd]?\d+\w*";
    let prefix = r"PS\s?LA|PS\s?GA|GST[RD]|SMSF(?:RB?|D)|PCG|LC[RG]|SG[RD]|FTR|WET[RD]|T[RD]";
    let plain = r"\d\w*(?:[.‐‑−/-]\w+)*";
    let common = r"(?i:MT|CR|PR|ER|TA|ID|IT)\s*(?:9\d|(?:19|20)\d{2})/D?\d+\w*";
    let word = r"(?i:rulings?|determinations?|guidelines?|statements?)\s+(?:(?i:nos?\b\.?)\s*)?";
    format!(
        r"(?:(?i:{prefix})\s*{number}|(?:{prefix})\s*{plain}|{common}|IT\s*\d{{3,4}}|{word}{number})(?!\w)(?:{PARTS})?"
    )
}

/// Every pattern, compiled once.
pub(super) struct Patterns {
    /// Anything with the shape of a citation, up to its first digit.
    pub(super) start: Arc<Re>,
    /// `start`'s provision word and gap, straight after a joiner.
    pub(super) head: Arc<Re>,
    /// `subsection (2) of` and the provision word and gap after it, from the bracket.
    pub(super) part_of: Arc<Re>,
    pub(super) part: Arc<Re>,
    pub(super) label: Arc<Re>,
    pub(super) token: Arc<Re>,
    /// Brackets and quotation marks that may open and close a number.
    pub(super) opened: Arc<Re>,
    pub(super) closed: Arc<Re>,
    /// What links a number to the next: a range, or a list's comma or `and`.
    pub(super) joiner: Arc<Re>,
    /// `ff` and the like, which make a range with no end.
    pub(super) following: Arc<Re>,
    /// A part set apart from its number, as in `s 97 (1)`.
    pub(super) spaced_part: Arc<Re>,

    /// What a list goes on with after the title of the provisions before it.
    pub(super) stray: Arc<Re>,
    pub(super) date: Arc<Re>,
    pub(super) year: Arc<Re>,
    pub(super) count: Arc<Re>,
    pub(super) list_number: Arc<Re>,
    /// A count that a provision word or `IT` only seems to introduce, as in `that section.
    /// 5 clients came`, `5 s 3 times` and `IT 2000 staff`.
    pub(super) own_count: Arc<Re>,
    pub(super) title_lead: Arc<Re>,
    pub(super) title_year: Arc<Re>,
    pub(super) document_lead: Arc<Re>,

    pub(super) ruling_after: Arc<Re>,
    pub(super) document_after: Arc<Re>,
    pub(super) title_after: Arc<Re>,
    pub(super) title_beside: Arc<Re>,
    pub(super) initials_after: Arc<Re>,
    /// Between an Act's name and the number of a provision after it.
    pub(super) next_provision: Arc<Re>,
    pub(super) other_after: Arc<Re>,
    pub(super) other_after_comma: Arc<Re>,
    pub(super) clause_verb: Arc<Re>,
    pub(super) clause_end: Arc<Re>,

    pub(super) after_act: Arc<Re>,
    pub(super) act_before: Arc<Re>,
    pub(super) initials_before: Arc<Re>,
    pub(super) capitalised: Arc<Re>,
    pub(super) sentence_word: Arc<Re>,
    pub(super) emphasis: Arc<Re>,
    pub(super) contrast: Arc<Re>,
    pub(super) opening_lead: Arc<Re>,
    pub(super) closing_lead: Arc<Re>,
}

fn re(pattern: &str) -> Arc<Re> {
    pyre::re(pattern, 0)
}

/// Between a provision word and its number: a stop, white space, `no` or `number`, and
/// opening brackets and quotation marks.
fn gap() -> String {
    format!(r#"\.?[*]*{SPACE}(?:(?<=[\s.])(?i:nos?|numbers?)\b\.?{SPACE})?[*(\["“'‘`]*"#)
}

/// A bare `r` or `rr`, only where a decimal number, `of` regulations or a regulation's
/// year shows that it cites a regulation.
fn rule() -> String {
    let number = format!(r"\d+[A-Z]*(?:{PARTS})?");
    let more = r"(?:\s*,\s*|\s+(?:and|or|to)\s+)";
    let after = format!(
        r"(?:\.\s*|\s+)[1-9]\d*[A-Z]*\.\d|\.?\s*{number}(?:{more}{number}){{0,20}}\s+(?:of|in)\s+(?:the\s+)?[A-Z][^.;:\n]{{0,100}}\b(?:Regulations?|Rules?)\b"
    );
    let year = r"(?:(?<=Regulations\s\d{4}\s)|(?<=Regulations\s\d{4},\s)|(?<=Rules\s\d{4}\s)|(?<=Rules\s\d{4},\s))";
    format!(r"(?i:rr?)\b(?={after})|{year}(?i:rr?)(?=\.?\s*\d)")
}

/// What may link 2 numbers. A list's joiner may follow a note, as in `ss 8-1 (losses) and
/// 8-5`.
fn joiner() -> String {
    let words =
        r"and/or|and(?:\s+also)?|or|nor|plus|as\s+well\s+as|together\s+with|along\s+with|but\s+not";
    let range = format!(
        r"\s+(?:to|through|thru|until|till)\s+|\s*(?:(?P<dash>{DASH})|/)\s*|\s*(?:~|…|\.\.+)\s*|:(?=\d)|\s+\.(?=\d)"
    );
    let list = format!(
        r"\s*(?P<stop>[,;])\s*(?:(?:{words})\s+|[&+]\s*)?|(?P<and>\s+(?:and|or)(?:\s+also)?\s+|\s*&\s*)|\s*[&+]\s*|\s+\(?(?:{words})\s+"
    );
    let gloss = r"(?:\s+\([a-z][^()\d\n]{0,80}\))?";
    format!(r"[*]*(?P<joiner>(?P<range>{range})|{gloss}(?:{list}))[*]*")
}

/// A number that a list goes on with after a title, as in `s 8-1 of the ITAA 1997 and 8-5`.
fn stray() -> String {
    format!(
        r"[*]*(?:\s*[,;]\s*(?:(?:and|or)\s+)?|\s+(?:and|or|&)\s+)(?P<number>\d{{1,3}}[A-Z]*-\d{{1,3}}[A-Z]{{0,2}}(?:{PARTS})?)(?![\w-]|\s+(?:{COUNTED}|{MONTH})\b)"
    )
}

/// `of the lease` and `of Lease A`, unless a word for a source follows in the sentence,
/// as in `of the Insurance Contracts Act 1984`.
fn document_after() -> String {
    let the = r"(?:the|an?|this|that|my|your|our|their|its|his|her)\s+";
    let between = format!(r"(?!(?i:{SOURCE_WORDS})\b|[A-Z]{{2,}}|\S*\d)[\w'’&-]+\s+");
    format!(
        r"[*]*\s+of\s+(?:{the})?[*]*(?:{between}){{0,3}}?(?i:{DOCUMENTS})\b(?!(?:(?!\n\s*\n)[^.;:]){{0,80}}\b(?i:{SOURCE_WORDS})\b)"
    )
}

/// `of` or `in` and the title cited, as `citations` reads it, or `Sch 1 to` a title.
fn title_after() -> String {
    let this = format!(r"this\s+(?i:{SOURCE_WORDS}|{PROVISIONS})\b");
    let title = in_title()
        .replace(r"this\s+\w+", &this)
        .replace("Schedule", r"Sch(?:edule|\.)?")
        .replace(r"\*?", r"[*]*")
        .replace(r"(?:of|in)\s+", &format!(r"(?:of|in)\s+(?!{MONTH})"));
    format!("[*]*(?:{title})")
}

/// Whether the text after a provision's numbers names another source for it: `of`
/// anything, a source or document it is `in` or `under`, or a name beside it that has no
/// provision of its own after it.
fn other_after(comma: &str) -> String {
    let documents = format!("(?i:{SOURCE_WORDS}|{DOCUMENTS})");
    let name = format!(
        r"(?:{NAME}|{INITIALS}|(?!{MONTH}|(?:In|On|At|By|For|From|Since|During)\b)[A-Z][A-Za-z]*(?:\s+[A-Z][A-Za-z]*){{0,3}}\s+{YEAR}|(?:[A-Z][\w'’]*\s+){{0,4}}?(?=[A-Z]){documents}\b)(?!/)"
    );
    let the = r"(?:(?:the|an?|this|that|those|these|my|your|our|their|its|his|her)\s+)?";
    let source = format!(
        r"[\s,(*]+(?:in|under|within|from|pursuant\s+to)\s+{the}[*]*(?:{name}|(?:(?!(?:the|an?)\b)[\w'’-]+\s+){{0,3}}?{documents}\b)"
    );
    let beside = format!(
        r"(?!\s*\n\s*\n)[*]*{comma}(?:\s+\(?|\s*[\[–—(]\s*|\s+-\s+)[*]*(?:the\s+)?[*]*{name}(?!(?:\s+{YEAR})?{AFTER_ACT}{WORDS}{}\d)",
        gap()
    );
    format!(r"(?:[\s,(*]*\bof\b(?!\s+course\b)|{source}|{beside})")
}

/// A date, or an income year.
fn date() -> String {
    let day = r"(?:0?[1-9]|[12]\d|3[01])";
    format!(
        r"(?:{day}\s+{MONTH}\b(?:\s+\d{{4}}\b)?|\d{{1,2}}[/.]\d{{1,2}}[/.]\d{{2,4}}\b|\d{{1,2}}-\d{{1,2}}-\d{{4}}\b|(?:19|20)\d{{2}}[-–/]\d{{2}}\b(?![-\d])|(?:19|20)\d{{2}}\s+(?:(?:income|financial|tax)\s+)?year\b)"
    )
}

/// A number and what it counts or measures.
fn count() -> String {
    format!(
        r"\d[\d,.]*(?:\s*%|\s*per\s?cent\b|(?:st|nd|rd|th)\b|\s*(?:am|pm)\b|[\s-]+(?:{COUNTED})\b)"
    )
}

/// A count that a provision word or `IT` only seems to introduce.
fn own_count() -> String {
    let (date, count) = (date(), count());
    let long = "(?:sub-?)?(?:section|paragraph|division|clause|item|regulation)s?";
    format!(
        r"(?:(?i:{long})\.\s+(?:{count}|{date})|(?<=\d\s)(?:secs?|s)\s+\d+\s+(?:times|sets|reps|intervals)\b|IT\s+{count})"
    )
}

/// `subsection (2) of` and the provision word and gap after it.
fn part_of(head: &str) -> String {
    let more = format!(r"(?:(?:\s*,\s*|\s+(?:and|or|to)\s+|\s*{DASH}\s*){PARTS})*");
    format!(r"{PARTS}{more}\s+(?:of|to|in)\s+(?:the\s+)?{head}")
}

/// Everything with the shape of a citation.
fn start(ruling: &str) -> String {
    let (rule, gap) = (rule(), gap());
    format!(r"{WORD_START}(?:(?P<ruling>{ruling})|(?P<word>{WORDS}|{rule})(?P<gap>{gap})(?=\d))")
}

/// The ruling that a paragraph is `of`.
fn ruling_after(ruling: &str) -> String {
    format!(r"[*]*\s+(?:of|in|to)\s+(?:the\s+)?(?:[A-Z][a-z]+\s+){{0,3}}?(?P<ruling>{ruling})")
}

/// A lead-in to an Act that ends its clause, as in `It is taxed under the ITAA 1936, s 8.`
fn closing_lead() -> String {
    let words = "and|or|also|apply|applies|applying|unlike|despite|notwithstanding|than";
    format!(r"(?<![A-Za-z])(?:{LEAD_IN}|(?i:{words}))\s+(?:the\s+)?\Z")
}

impl Patterns {
    pub(super) fn get() -> Arc<Patterns> {
        static PATTERNS: LazyLock<Arc<Patterns>> = LazyLock::new(|| Arc::new(Patterns::new()));
        PATTERNS.clone()
    }

    fn new() -> Patterns {
        let (gap, ruling) = (gap(), ruling());
        let head = format!(r"(?P<word>{WORDS})(?P<gap>{gap})(?=\d)");
        let act = r"\b(?:(?:See|Under|In|Unlike)\s+)?(?:[Tt]he\s+)?";
        let beside = format!(r"[*]*[ \t]+\(?(?:the\s+)?[*]*(?P<act>{NAME}|[A-Z]*TAA\s+{YEAR})");
        Patterns {
            start: re(&start(&ruling)),
            head: re(&head),
            part_of: re(&part_of(&head)),
            part: re(PARTS),
            label: re(LABEL),
            token: re(&format!(r"(?:{TOKEN}|{PARTS})")),
            opened: re(r#"(?P<open>[(\["“'‘`]*)(?=\d)"#),
            closed: re(r#"[)\]"”’'`]"#),
            joiner: re(&joiner()),
            following: re(FOLLOWING),
            spaced_part: re(r"[*]*[ \t]+(?:\((?:\d{1,3}[A-Z]{0,2}|[a-z]{1,4}|[A-Z]{1,2})\))+"),
            stray: re(&stray()),
            date: re(&date()),
            year: re(YEAR),
            count: re(&count()),
            list_number: re(r"\d{1,3}[.)]\s"),
            own_count: re(&own_count()),
            title_lead: re(TITLE_LEAD),
            title_year: re(&format!(r"Reg(?:ulation)?s?\s+{YEAR}(?!\()")),
            document_lead: re(&format!(r"\b(?i:{DOCUMENTS})(?:['’]s?)?\s+\Z")),
            ruling_after: re(&ruling_after(&ruling)),
            document_after: re(&document_after()),
            title_after: re(&title_after()),
            title_beside: re(&beside),
            initials_after: re(&format!(
                r"[*]*(?:\s+(?:of|in)\s+|[ \t]+)(?:the\s+)?\(?[*]*{INITIALS}"
            )),
            next_provision: re(&format!(r"{AFTER_ACT}{WORDS}{gap}\d")),
            other_after: re(&other_after("")),
            other_after_comma: re(&other_after(",?")),
            clause_verb: re(&format!("[*]*{CLAUSE_VERB}")),
            clause_end: re(CLAUSE_END),
            after_act: re(&format!("{AFTER_ACT}$")),
            act_before: re(&format!(r"{act}(?P<act>{NAME}(?:\s+\([A-Za-z]+\))?)$")),
            initials_before: re(&format!("{act}(?P<act>{INITIALS})$")),
            capitalised: re(r"[A-Z][\w'’)]*\s+$"),
            sentence_word: re(r#"(?:\A|[.!?;:\n(>*"“‘-])\s*[A-Z]\w*\s+$"#),
            // A `*` that starts a list item stays.
            emphasis: re(r"\*(?!\s)|(?<=\S)\*"),
            contrast: re(&format!(r"\b(?i:{CONTRASTS})\b[^.;:!?]*\Z")),
            opening_lead: re(&format!(r"{ANCHOR}(?:(?:{LEAD_IN})\s+)?(?:[Tt]he\s+)?\Z")),
            closing_lead: re(&closing_lead()),
        }
    }
}
