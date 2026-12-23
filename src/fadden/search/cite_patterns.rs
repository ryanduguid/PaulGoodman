// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The patterns `cite_scan` reads a draft with.
use std::sync::{Arc, LazyLock};

use super::{CLAUSE_VERB, LABEL, SOURCE_WORDS, YEAR, in_title};
use crate::pyre::{self, Re};

/// Where a word may start: `'s 999'` holds one, and `Act's 2 parts`, `U.S. 100` and `P.S. 2`
/// do not.
const WORD_START: &str = r"(?<![^\W_])(?<![^\W_]['’])(?<!\b[UuPp]\.)";
/// White space that crosses no blank line.
const SPACE: &str = r"(?:(?!\s*\n\s*\n)\s*)";
/// What parts 2 words of a phrase: spaces, or 1 line break.
const BETWEEN: &str = r"(?:[^\S\n]+|[^\S\n]*\n[^\S\n]*)";
/// Provision words, long or short. `Class::of` tells them apart by their first letters.
const WORDS: &str = r"(?:(?i:(?:sub-?){0,2}(?:sections?|sects?|sctns?|secs?|ss?|paragraphs?|paras?|divisions?|divs?|clauses?|cl[sl]?|items?|regulations?|regs?))|§§?)";
/// A number joined to one before it, or a bracketed part of it such as `(2)(a)`.
const PARTS: &str = r"(?:\([0-9A-Za-z]{1,6}\))+";
/// `no` or `number` before a number.
const NO: &str = r"(?:(?i:nos?|numbers?)\b\.?)";
/// A ruling's number: its year, a slash and its place in that year.
const RULING: &str = r"(?:9\d|(?:19|20)\d{2})/[Dd]?\d+\w*(?!/)";
/// Dashes, minus signs and hyphens.
const DASH: &str = "[‒–—―−‐‑-]";
/// Nouns that a number before them counts. None is also a verb that a section is the
/// subject of in tax writing, other than `returns`.
const COUNTED: &str = r"(?:(?:other(?!\s+than)|key|main|separate|different|additional|new)\s+[a-z-]+|(?:clients?|customers?|people|persons?|staff|employees|taxpayers|companies|trusts|trustees|beneficiaries|entities|partners|members|directors|parties|individuals|businesses|years?|months?|weeks?|days?|hours?|minutes?|seconds|items?|shares|units|dollars|cents|times|cases|invoices|payments|returns|assets|pages|copies|others|points|steps|conditions|requirements|grounds|elements|reasons|options|exceptions|categories|amounts|deductions|properties|loans|leases|contracts|agreements|transactions|accounts|documents|of\s+(?:them|us|whom))\b)";
/// Documents other than legislation that have numbered provisions.
const DOCUMENTS: &str = "(?:sub)?leases?|contracts?|agreements?|deeds?|polic(?:y|ies)|handbooks?|manuals?|guides?|memorand(?:um|a)|reports?|submissions?|judgments?|agendas?|minutes|invoices?|letters?|e-?mails?|memos?";
/// The same, each of them 1 document.
const DOCUMENT: &str = "(?:sub)?lease|contract|agreement|deed|policy|handbook|manual|guide|memorandum|report|submission|judgment|agenda|minutes|invoice|letter|e-?mail|memo";
/// Words that may follow a whole name or number in a sentence. After any other lower-case
/// word, `the lease` may only describe it, as in `the lease payments`, and a number may
/// count it.
const FOLLOWERS: &str = r"(?:and|or|nor|but|if|when|where|while|whilst|because|since|so|unless|until|than|then|as|at|by|for|from|in|into|on|onto|to|of|with|within|without|under|over|before|after|about|against|between|through|via|per|the|an?|this|that|these|those|which|who|it|they|we|you|he|she|there|no|not|only|also|both|each|any|all|is|are|was|were|be|been|has|have|had|do|does|did|can|cannot|could|may|might|must|shall|should|will|would|appl(?:y|ies|ied)|provides?|requires?|says?|states?|sets?|gives?|allows?|deals?|governs?|covers?|includes?|excludes?|operates?|refers?|makes?|means|prevails?|continues?|extends?|affects?|differs?|agrees?|dated|however|too|ff|et)\b";
const MONTH: &str = r"(?:January|February|March|April|May|June|July|August|September|October|November|December|(?:Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\b\.?)";
/// A run of capitalised words that ends as a source's name does.
const NAME: &str = r"[A-Z][\w'’]*(?:\s+(?:of|and|the|for|to|on|[A-Z(][\w'’()-]*)){0,20}?\s+(?:Act|Regulations?|Rules)\b(?:\s+(?:18|19|20)\d{2}\b)?";
/// An Act's initials: `ITAA36`, `TAA`, `SISA` or `ITAA 1936`, but not `Part IVA`.
const INITIALS: &str =
    r"(?![IVX]+A\b)(?:[A-Z]{2,}\d{2,4}|[A-Z]{2,}\s+(?:18|19|20)\d{2}|[A-Z]{2,}A)\b(?!/)";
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
const CLAUSE_END: &str = r#"[*]*["”’'\])]*(?:\s*(?:[.,;:!?)\]]|\Z)|\s*\n\s*\n|\s+(?:and|or|because|for|if|when|where|since|but|so|to|by|with|at|from|which|that|unless|until|while|whilst|in|the|an?|it|they|we|there|no)\b)"#;
const FOLLOWING: &str =
    r"[*]*(?:\s*(?:ff\b|et\s+seq\b|onwards\b)|\s+and\s+following\b(?!\s+(?:the|this|that|an?)\b))";
/// The last word of a regulation's name before `Regulations 1994`. A word that starts a
/// sentence may be no part of a name, as in `Since Regulation 1994 applies`.
const TITLE_LEAD: &str = r"(?:\)|\b[A-Z]{2,}|[\w)]\s+[A-Z][\w'’]*)\s+\Z";

/// An ATO ruling, by its prefix or in words. A prefix that is also an ordinary
/// abbreviation, and words, need a year and a slash after them; `IT` alone may have a
/// number.
fn ruling() -> String {
    let number = r"\d{2,4}/[Dd]?\d+\w*";
    let prefix = r"PS\s?LA|PS\s?GA|GST[RDB]|SMSF(?:RB?|D)|PCG|LCG|LCT[RD]|SGR|FT[RD]|WET[RD]|TR";
    let plain = r"\d\w*(?:[.‐‑−/-]\w+)*";
    let common = r"MT|CR|PR|ER|TA|TD|ID|IT|LCR|SGD";
    let words = r"rulings?|determinations?|compliance\s+guidelines?|practice\s+statements?";
    let no = format!(r"\s*(?:{NO}\s*)?");
    format!(
        r"(?:(?i:{prefix}){no}{number}|(?:{prefix}){no}{plain}|(?i:{common}|(?:{words})(?=\s)){no}{RULING}|IT{no}\d{{3,4}})(?!\w)(?:{PARTS})?"
    )
}

/// What shows that a number is no provision's, or may be none.
pub(super) struct Others {
    pub(super) ruling_number: Arc<Re>,
    pub(super) date: Arc<Re>,
    pub(super) year: Arc<Re>,
    /// A percentage, an ordinal or a time, which no provision's number is.
    pub(super) measure: Arc<Re>,
    pub(super) count: Arc<Re>,
    /// A number before a noun that is not on the list, which may count it.
    pub(super) noun: Arc<Re>,
    pub(super) list_number: Arc<Re>,
    /// A count that a provision word only seems to introduce, as in `that section. 5 clients
    /// came` and `5 s 3 times`.
    pub(super) own_count: Arc<Re>,
    /// A long provision word with a full stop, which ends a sentence.
    pub(super) long_stop: Arc<Re>,
    pub(super) title_lead: Arc<Re>,
    pub(super) title_year: Arc<Re>,
    pub(super) agenda: Arc<Re>,
}

/// Every pattern, compiled once.
pub(super) struct Patterns {
    pub(super) others: Others,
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

    /// `(general deductions)` between a number and the `of` before its title.
    pub(super) note: Arc<Re>,
    /// The name of a source that a citation is not checked against.
    pub(super) any_source: Arc<Re>,

    pub(super) ruling_after: Arc<Re>,
    pub(super) document_after: Arc<Re>,
    /// `of the lease`, whatever follows.
    pub(super) document_named: Arc<Re>,
    /// `the assignment under`, whose `of the lease` may come after the provision.
    pub(super) noun_lead: Arc<Re>,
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
    /// A contrast that the Act itself completes, as in `apart from the`.
    pub(super) contrast_lead: Arc<Re>,
    pub(super) opening_lead: Arc<Re>,
    pub(super) closing_lead: Arc<Re>,
}

fn re(pattern: &str) -> Arc<Re> {
    pyre::re(pattern, 0)
}

/// A number in any shape, read or not, with one hyphen that ends its line. A provision word
/// after a hyphen or slash starts the next number, as in `s 8-1-s 8-5`.
fn token() -> String {
    format!(r"\d\w*(?:[.‐‑−/-]+(?!{WORDS}[\s.]*\d)(?:\n[ \t]*(?=\d))?\w+)*(?:\([^()\s]{{1,6}}\))*")
}

/// Between a provision word and its number: a stop, white space, `no` or `number`, and
/// opening brackets and quotation marks.
fn gap() -> String {
    format!(r#"\.?[*]*{SPACE}(?:(?<=[\s.]){NO}{SPACE})?[*(\["“'‘`]*"#)
}

/// A bare `r` or `rr`, only where a decimal number, named regulations after it or a
/// regulation's year before it shows that it cites a regulation.
fn rule() -> String {
    let number = format!(r"\d+[A-Z]*(?:{PARTS})?");
    let more = r"(?:\s*,\s*|\s+(?:and|or|to)\s+)";
    let named = r"\s+(?:of|in)\s+(?:the\s+)?[A-Z][^.;:\n]{0,100}\b|,\s+(?:the\s+)?[*]*(?:[A-Z(][\w'’()-]*\s+){0,10}";
    let after = format!(
        r"(?:\.\s*|\s+)[1-9]\d*[A-Z]*\.\d|\.?\s*{number}(?:{more}{number}){{0,20}}(?:{named})(?:Regulations?|Rules?)\b"
    );
    format!(r"(?i:rr?)\b(?={after})")
}

/// A regulation's year, up to a bare `r` after it, as in `Rules 2011 (Cth) r 5`.
const RULE_YEAR: &str = r"(?:(?<=Regulations\s)|(?<=Regulation\s)|(?<=Regs\s)|(?<=Rules\s)|(?<=Rule\s))\d{4}[*]*(?:\s+\([A-Za-z]{2,4}\))?[*]*,?\s+(?=(?i:rr?)\.?\s*\d)";

/// A note on a number, as in `ss 8-1 (losses) and 8-5`. In `ss 8-1 (and 8-5)` and `ss 8-1
/// (8-5)` the brackets hold more of the list instead.
fn note() -> String {
    let start = format!(r#"(?!(?:{JOINERS})\s+["“'‘(\[]*\d|\d+[A-Z]*-\d)"#);
    format!(r"(?:\s*\({start}(?:[^()]|\([^()]*\)){{0,200}}\)|\s*\[{start}[^\[\]]{{0,200}}\])")
}

const JOINERS: &str =
    r"and/or|and(?:\s+also)?|or|nor|plus|as\s+well\s+as|together\s+with|along\s+with|but\s+not";

/// What may link 2 numbers, after any notes on the first.
fn joiner() -> String {
    let range = format!(
        r"\s+(?:to|through|thru|until|till)\s+|\s*(?:(?P<dash>{DASH})|/)\s*|\s*(?:~|…|\.\.+)\s*|:(?=\d)|\s+\.(?=\d)"
    );
    let list = format!(
        r"\s*[,;]\s*(?:(?:{JOINERS})\s+|[&+]\s*)?|\s*[&+]\s*|\s+\(?(?:{JOINERS})\s+|\s+\((?=\d+[A-Z]*-\d)"
    );
    let dashed = format!(r"\s+{DASH}\s+(?:[A-Za-z][A-Za-z'’-]*\s+){{0,5}}[A-Za-z][A-Za-z'’-]*");
    let note = note();
    format!(
        r#"[*]*["”’'`)\]]*(?P<note>{dashed}(?={list})|(?:{note}){{0,2}})[*]*(?P<joiner>(?P<range>{range})|{list})[*]*"#
    )
}

/// `of the lease` and `of Lease A`: 1 document, named and set apart from the words after
/// it, with no other source joined to it.
fn document_after() -> String {
    let named = document_named();
    let lettered =
        format!(r"\s+of\s+(?:[A-Z][\w'’]*\s+){{0,3}}(?i:{DOCUMENT})(?=\s+(?:[A-Z]|\d+)\b)");
    let ends = format!(
        r#"(?=[*"”’')\]]*(?:\s*(?:[.,;:!?()\[\]]|\Z)|\s*\n\s*\n|\s+(?:{DASH}|{FOLLOWERS})))"#
    );
    let other = format!(r"(?!\s+(?:and|or)\s+[^.,;:\d]{{0,60}}\b(?i:{SOURCE_WORDS})\b)");
    format!(r"[*]*(?:{named}{ends}{other}|{lettered})")
}

/// `of the lease`, with plain words at most between.
fn document_named() -> String {
    let the = r"(?:(?:the|this|that|my|your|our|their|its|his|her)|[\w-]+['’]s?)\s+";
    let no =
        format!(r"(?i:{SOURCE_WORDS}|{PROVISIONS}|same|regime|scheme|the|an?)\b|[A-Z]{{2,}}|\S*\d");
    format!(r"[*]*\s+of\s+{the}[*]*(?:(?!{no})[\w'’&-]+\s+){{0,3}}?(?i:{DOCUMENT})\b")
}

/// The words before a provision that `of the lease` after it may belong to, as in `the
/// assignment under`.
const NOUN_LEAD: &str = r"\b(?!(?:and|or|but|that|as|so|if|when|where|out|is|are|was|were|see)\b)[\w'’)-]+\s+(?i:under|in|by|per|within|for|(?:pursuant|according)\s+to)\s+(?:the\s+)?\Z";

/// `of` or a comma, and the name of any source.
fn any_source() -> String {
    format!(
        r"[*]*(?:\s+(?:of|in|under)\s+(?:[^\s,;.:()]+\s+){{0,6}}?[*]*(?:(?i:{SOURCE_WORDS}|{DOCUMENTS}|same)\b|{INITIALS})|,\s+(?:the\s+)?[*]*(?:{NAME}|{INITIALS}))[*]*(?:\s+{YEAR})?"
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
        r"(?:{day}{BETWEEN}{MONTH}\b(?:{BETWEEN}\d{{4}}\b)?|\d{{1,2}}[/.]\d{{1,2}}[/.]\d{{2,4}}\b|\d{{1,2}}-\d{{1,2}}-\d{{4}}\b|(?:19|20)\d{{2}}[-–/]\d{{2}}\b(?![-\d])|(?:19|20)\d{{2}}{BETWEEN}(?:(?:income|financial|tax){BETWEEN})?year\b)"
    )
}

/// A whole number, such as `5` or `1,500.50`.
const PLAIN: &str = r"\d+(?:,\d{3})*(?:\.\d+)?";

/// A number and what it counts.
fn count() -> String {
    format!(r"{PLAIN}(?:{BETWEEN}|-){COUNTED}")
}

/// A count that a provision word only seems to introduce.
fn own_count() -> String {
    let (date, count) = (date(), count());
    format!(
        r"(?:{LONG_STOP}\s+(?:{count}|{date})|(?<=\d\s)(?:secs?|s)\s+\d+\s+(?:times|sets|reps|intervals)\b)"
    )
}

/// A long provision word and a full stop.
const LONG_STOP: &str = r"(?i:(?:sub-?)?(?:section|paragraph|division|clause|item|regulation)s?)\.";

/// `subsection (2) of` and the provision word and gap after it.
fn part_of(head: &str) -> String {
    let more = format!(r"(?:(?:\s*,\s*|\s+(?:and|or|to)\s+|\s*{DASH}\s*){PARTS})*");
    format!(r"{PARTS}{more}\s+(?:of|to|in)\s+(?:the\s+)?{head}")
}

/// Everything with the shape of a citation.
fn start(ruling: &str) -> String {
    let (rule, gap) = (rule(), gap());
    format!(
        r"{WORD_START}(?:(?P<ruling>{ruling})|(?P<word>{WORDS}|{rule})(?P<gap>{gap})(?=\d)|{RULE_YEAR}(?P<rule>(?i:rr?))(?P<space>\.?\s*)(?=\d))"
    )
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

impl Others {
    fn new() -> Others {
        Others {
            ruling_number: re(RULING),
            date: re(&date()),
            year: re(YEAR),
            measure: re(&format!(
                r"{PLAIN}(?:\s*%|\s*per\s?cent\b|(?:st|nd|rd|th)\b|\s?[ap]\.?m\b)"
            )),
            count: re(&count()),
            noun: re(&format!(r"{PLAIN}(?:{BETWEEN}|-)(?!{FOLLOWERS})[a-z]")),
            list_number: re(r"(?P<number>\d{1,3})[.)]\s"),
            own_count: re(&own_count()),
            long_stop: re(LONG_STOP),
            title_lead: re(TITLE_LEAD),
            title_year: re(&format!(r"Reg(?:ulation)?s?\s+{YEAR}(?!\()")),
            agenda: re(r"\b(?i:agenda)[^\S\n]+\Z"),
        }
    }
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
            others: Others::new(),
            start: re(&start(&ruling)),
            head: re(&head),
            part_of: re(&part_of(&head)),
            part: re(PARTS),
            label: re(LABEL),
            token: re(&format!(r"(?:{}|{PARTS})", token())),
            opened: re(r#"(?P<open>[(\["“'‘`]*)(?=\d)"#),
            closed: re(r#"[)\]"”’'`]"#),
            joiner: re(&joiner()),
            following: re(FOLLOWING),
            spaced_part: re(r"[*]*[ \t]+(?:\((?:\d{1,3}[A-Z]{0,2}|[a-z]{1,4}|[A-Z]{1,2})\))+"),
            note: re(&format!(r"{}(?=\s+of\s)", note())),
            any_source: re(&any_source()),
            ruling_after: re(&ruling_after(&ruling)),
            document_after: re(&document_after()),
            document_named: re(&document_named()),
            noun_lead: re(NOUN_LEAD),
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
            contrast_lead: re(&format!(
                r"\b(?i:(?:{CONTRASTS})(?:\s+\w+){{0,3}}?\s+(?:from|to|of|with)|outside|excluding|except|without)\s+(?:the\s+)?\Z"
            )),
            opening_lead: re(&format!(r"{ANCHOR}(?:(?:{LEAD_IN})\s+)?(?:[Tt]he\s+)?\Z")),
            closing_lead: re(&closing_lead()),
        }
    }
}
