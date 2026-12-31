// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The patterns `cite_scan` reads a draft with. BUILD.md lists what each one accepts.

/// Provision words, long or short. `Class::of` tells them apart by their first letters.
const WORDS: &str = r"(?:(?i:(?:sub-?){0,2}(?:sections?|sects?|sctns?|secs?|ss?|paragraphs?|paras?|divisions?|divs?|clauses?|cl[sl]?|items?|regulations?|regs?))|§§?|rr?(?=[\s.]|\d+[A-Z]{0,3}(?!\w)))";
/// Where a word may start: `'s 999'` holds one, and `Act's 2 parts`, `U.S. 100` and `P.S. 2`
/// do not.
const WORD_START: &str = r"(?<![^\W_])(?<![^\W_]['’])(?<!\b[UuPp]\.)";
const NO: &str = r"(?:(?i:nos?|numbers?)\b\.?\s*)";
/// A year, which a footnote's superscript number may follow.
const YEAR: &str = r"(?:18|19|20)\d{2}(?![0-9A-Za-z_])";
const DAY: &str = r"(?:0?[1-9]|[12]\d|3[01])(?:st|nd|rd|th)?";
const MONTH: &str = r"(?:January|February|March|April|May|June|July|August|September|October|November|December|(?:Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\b\.?)";
const PARTS: &str = r"(?:\([0-9A-Za-z]{1,6}\))+";
/// A part set apart from its number, as in `s 97 (1)` and `s 97(1) and (2)`.
const SPACED_PART: &str = r"\((?:\d{1,3}[A-Z]{0,2}|[a-z]{1,4}|[A-Z]{1,2})\)";
/// The instruments whose names end in one of these words.
const INSTRUMENT: &str = r"(?:Act|Regulations?|Regs?|Rules?)";
/// Documents other than legislation, 1 of each.
const DOCUMENTS: &str = r"(?:sub)?lease|contract|agreement|(?:trust\s+)?deed|policy|handbook|manual|guide|memorandum|report|submission|judgment|agenda|minutes|invoice|letter|e-?mail|memo";

/// What may join 2 numbers of a list. `range` is a dash or `to`, and `last` a word that
/// comes before a list's last number.
pub(super) const JOINER: &str = r"[*]*(?:\s*(?P<range>[‒–—―-])\s*|\s+(?P<to>to)\s+|\s*,?\s*(?P<last>&\s*|\b(?:and/or|and|or)\s+)|\s*,\s*)[*]*\Z";
/// Notes after a number, such as `(general deductions)` or `(ITAA 1936 s 8(1))`.
pub(super) const NOTES: &str =
    r#"(?:\s*[(\[](?=["'“‘]?[A-Za-z])(?:[^()\[\]]|\([^()\[\]]*\)){0,200}[)\]]){1,2}"#;
/// A label with a letter after its digits, or a hyphen.
pub(super) const SHAPED: &str = r"\d+(?:[A-Z]+|[A-Z]*[-‐‑]\w+)(?!\w)";

/// Between a provision and an Act named after it, allowing up to 3 container steps
/// such as `of Part VA of the` or `of Part 2-5 in` before a Schedule.
pub(super) fn act_after() -> String {
    let step = crate::fadden::search::CONTAINER_STEP;
    format!(
        r"[*]*(?:(?P<word>\s+(?:of|in|under)\s+(?:{step}\s+(?:of|in)\s+){{0,3}}(?:the\s+)?|\s*(?P<bracket>\()(?:the\s+)?)|(?P<space>[ \t]+)|\s*,\s+)[*]*\Z"
    )
}

/// Up to 3 container steps after a Division with no Act named after it,
/// such as ` of Part VA` or ` of Part 2-5 of Chapter 2`.
pub(super) fn trailing_containers() -> String {
    let step = crate::fadden::search::CONTAINER_STEP;
    format!(r"[*]*\s+(?:of|in|under)\s+{step}(?:\s+(?:of|in)\s+{step}){{0,2}}")
}
/// Between an Act named first and its provision.
pub(super) const ACT_BEFORE: &str = r"(?P<comma>,)?\s+\Z";
/// After an Act's name and still part of its citation. In `ITAA 1936, Schedule 1 to the TAA
/// 1953` the Schedule is the next Act's.
pub(super) const ACT_TAIL: &str =
    r"[*]*(?:\s*\(Cth\))?[*]*(?:,?\s+Sch(?:edule|\.)?\s+\d+[A-Z]?\b(?!\s+(?:to|of)\b))?";
/// From the start of a clause to an Act that opens it, as in `Under the ITAA 1936, s 8`.
pub(super) const ACT_OPENS: &str = r"[^\w)\]]*(?:(?i:under|in|see)\s+)?(?:(?i:the)\s+)?[^\w)\]]*\Z";
/// From the start of a clause to a provision that opens it, as in `See s 8, ITAA 1936`.
pub(super) const PROVISION_OPENS: &str = r"[^\w)\]]*(?:(?i:see)\s+)?[^\w)\]]*\Z";
/// The year of `the 1936 Act`.
pub(super) const YEAR_OF_ACT: &str = r"\b(?P<year>(?:18|19|20)\d{2})\s+Act\b";
/// The initials and the last 2 digits of the year of `ITAA36` or `ITAA 1936`.
pub(super) const SHORT_FORM: &str = r"\b([A-Z]{2,})\s?(?:19)?(\d{2})(?![0-9A-Za-z_])";
/// Before an Act's name, as in `Schedule 1 to the TAA 1953`.
pub(super) const ACT_LEAD: &str = r"\bSch(?:edule|\.)?\s+\d+[A-Z]?\s+(?:to|of)\s+(?:the\s+)?[*]*\Z";
const OTHER_SOURCE: &str = r"[*]*(?:[\s,(]*\bof\b|[\s,(]*\b(?:in|under)\s+(?:(?:the|this|that|an?|its|our)\s+)?(?:[\w'’-]+\s+){0,2}?(?i:acts?|bill|regulations?|rules?|schedule|code|ordinance|{DOCUMENTS})\b|[ \t(]*(?:(?:in|under)\s+(?:the\s+)?)?(?!FY)(?:[A-Z]{2,}\s?\d{2,4}|[A-Z]{2,}A)\b(?!/)|\s*(?:ff\b|et\s+seq\b|and\s+following\b))";

/// A negative or a contrast, or a document about an Act. Before an Act and its section it
/// leaves open whose section it is.
pub(super) const CONTRAST: &str = r"\b(?i:not|no|nor|never|neither|none|nothing|cannot|without|unless|except(?:ing|s)?|exclud(?:e|es|ed|ing)|exempt|unlike|contrary|contrast|compared|despite|notwithstanding|instead|rather|than|apart|aside|outside|beyond|opposed|distinct|different(?:ly)?|differs?|regardless|irrespective|ignoring|prevails?|overrides?|amend(?:s|ed|ing)|repeal(?:s|ed|ing)|replac(?:es|ed|ing)|guide|commentary|handbook|manual|memorandum)\b|\w+n['’]t\b";

pub(super) const PERCENT: &str = r"\s*(?:%|per\s?cent\b)";
pub(super) const MONEY: &str = r"[$€£]\s?\Z";
pub(super) const TIME: &str =
    r"(?:\d{1,2}(?:[:.][0-5]\d)?\s?(?:[ap]m\b|[ap]\.m\b)|(?:[01]?\d|2[0-4]):[0-5]\d(?!\w))";
/// 2 years that may be an income year, as in `2024-25`.
pub(super) const INCOME_YEAR: &str =
    r"(?P<first>(?:19|20)\d{2})(?P<link>[-‐‑–/])(?P<second>\d{2}(?:\d{2})?)(?![\w/-])";
/// A comma straight after an Act, with no bracket closed before it.
pub(super) const ACT_COMMA: &str = r#"[*"”’']*\s*,"#;
/// After words that end their clause.
pub(super) const CLAUSE_END: &str = r#"[*"”’')\]]*\s*(?:[.,;:!?)\]]|\Z)"#;
/// A word before `N of the lease`.
pub(super) const ANY_WORD: &str =
    r"(?<![\w'’-])(?!(?i:and|or|to|of|in|by|for|than|all|the|with|from|at)\b)[A-Za-z]+\s+\Z";
/// The initials of a listed Act with its year, short or whole, as in `ITAA36`.
const INITIALS: &str =
    r"\b(?:ITAA\s?(?:19)?(?:36|97)|TAA\s?(?:19)?53|FBTAA\s?(?:19)?86)(?![\w(]|[-‐‑.]\d)";
/// A date in digits that a provision's number may look like, as `7.9.11` and `97/98/99` do.
pub(super) const SHORT_DATE: &str = r"(?:\d{1,2}/\d{1,2}/\d{2}|\d{1,2}\.\d{1,2}\.\d{4})(?!\w)";

/// After a section, a source other than the Act before it, or `ff`.
pub(super) fn other_source() -> String {
    OTHER_SOURCE.replace("{DOCUMENTS}", DOCUMENTS)
}

/// After an Act or its section, words that may name another Act and that `acts` does not
/// read as one: a year (`or 1997`, `/1997`, `or SISA 1993`), initials (`or SISA`, `or
/// SISA93`) with no provision of their own, or `or the new Act`.
pub(super) fn another_act() -> String {
    let join = r"(?:\s*/\s*|\s*,?\s*(?:&|\b(?:and/or|and|or|nor)\b)\s*)(?:of\s+)?(?:the\s+)?";
    let year = format!(r"[(\[]?(?:[A-Z]{{2,}}\s+)?{YEAR}(?![-‐‑–/.]\d)");
    let initials =
        format!(r"(?:[A-Z]{{2,}}\d{{2,4}}|[A-Z][A-Z()]*A)(?!\w|\s+(?:{YEAR}|{WORDS}[\s.]*\d))");
    let words = format!(r"(?:[a-z][a-z'’-]*\s+){{0,2}}Act\b(?!\s+{YEAR})");
    format!(r"[*]*{join}[*]*(?:{year}|{initials}|{words})")
}

/// A date that starts with its number.
pub(super) fn date() -> String {
    format!(
        r"(?:{DAY}\s+{MONTH}(?!\w)(?:,?\s+{YEAR})?|\d{{1,2}}/\d{{1,2}}/\d{{4}}(?!\w)|\d{{1,2}}-\d{{1,2}}-\d{{4}}(?!\w)|\d{{4}}-\d{{2}}-\d{{2}}(?!\w)|{YEAR}\s+(?:(?:income|financial|tax|calendar)\s+)?years?\b)"
    )
}

pub(super) fn month_before() -> String {
    format!(r"\b{MONTH}\s+\Z")
}

/// What may follow a month, as in `June 2026` and `June 30, 2026`.
pub(super) fn after_month() -> String {
    format!(r"(?:{YEAR}|{DAY}(?!\w)(?:,?\s+{YEAR})?)")
}

/// Years, and days of 1 month, that the word before them shows are dates, as in `for 2024 and
/// 2025`, `the 1936 and 1997 Acts` and `on 5 and 6 July`.
pub(super) fn years() -> String {
    let year = format!(r"{YEAR}(?![-‐‑–/.]\d)");
    let join = r"(?:\s*[,–-]\s*|\s*,?\s+(?:and|or|to)\s+)";
    let years = format!("{year}(?:{join}{year})*");
    let days = format!(r"{DAY}(?:{join}{DAY})+\s+{MONTH}(?!\w)(?:\s+{YEAR})?");
    format!(
        r"\b(?:(?i:in|since|from|until|till|before|after|between|during|for|years?|ended|ending|calendar|early|late|mid|up\s+to)\s+(?={YEAR})|(?i:the)\s+(?={years}\s+(?:Acts?|(?:(?:income|financial|tax|calendar)\s+)?years?)\b)|(?i:on|of|from|by|until|till|before|after|between|for|the)\s+(?={days}))(?P<years>{years}|{days})"
    )
}

/// After a number, `of the lease` or another of the documents. A capital after it may go on
/// with the name of an Act, as in `the Contract Act 1950`.
pub(super) fn of_document() -> String {
    format!(r"\s+of\s+the\s+[*]*(?i:{DOCUMENTS})\b(?![\s-]+[A-Z])")
}

/// What else may end an Act's name, besides what `ends_name` accepts. A line break does,
/// and so does `and` unless words that end as an instrument's name does follow it.
pub(super) fn name_end() -> String {
    let more = r"(?:the\s+)?(?:[A-Z][\w'’()-]*\s+(?:(?:of|and|the|for|to|on)\s+)*){0,8}";
    format!(
        r#"(?:[*]*\s*\([^()\n]*\))*[*]*(?:\s*[?!|/\[¹²³⁴-⁹]|["”’']|\s*\n|\s+[–—-]\s|[–—]|\s+(?:and|or|&)\s+(?!{more}(?i:{INSTRUMENT}|bill|code|ordinance|schedule)s?\b))"#
    )
}

/// Where an Act's name or a listed abbreviation may end.
pub(super) fn act_end() -> String {
    format!(
        r"\b(?:{INSTRUMENT}\b(?:\s+{YEAR})?|[A-Z]{{2,}}\s+{YEAR}|{INITIALS})(?P<state>\s+\([A-Z][A-Za-z]{{1,3}}\))?"
    )
}

/// A run of capitalised words that ends as an instrument's name does. The only number in it
/// is a year that opens a bracket, as in `(1997 Act)`, so that no citation is read as a name.
pub(super) fn act_name() -> String {
    let word = r"(?:[A-Z]|\((?:(?:18|19|20)\d{2})?)(?:[^\W\d]|['’()-])*";
    format!(
        r"[A-Z](?:[^\W\d]|['’])*(?:\s+(?:of|and|the|for|to|on|{word})){{0,20}}?\s+{INSTRUMENT}(?P<year>\s+{YEAR})?\Z"
    )
}

/// An Act named by its initials and year, or only by its year, as in `the 1936 Act`.
pub(super) fn short_name() -> String {
    format!(r"(?:(?P<initials>{INITIALS})|\b{YEAR}\s+Act)\Z")
}

/// `Regulation 1994` alone, or after 1 capitalised word, which may only start the sentence.
pub(super) fn no_name() -> String {
    format!(r"(?:(?![A-Z]{{2,}}\s)\S+\s+)?(?:Regulations?|Regs?|Rules?)\s+{YEAR}\Z")
}

/// An ATO ruling's prefix, or its name in words, up to its number. A prefix that is also an
/// ordinary abbreviation, and words, need a year and a slash after them; `IT` alone may
/// have a number.
fn ruling() -> String {
    let prefix = r"PS\s?LA|PS\s?GA|GST[RDB]|SMSF(?:RB?|D)|PCG|LCG|LCT[RD]|SGR|FT[RD]|WET[RD]|TR";
    let common = r"MT|CR|PR|ER|TA|TD|ID|IT|LCR|SGD";
    let words = r"rulings?|determinations?|compliance\s+guidelines?|practice\s+statements?";
    let gap = format!(r"\)?\s*{NO}?");
    let year = r"(?=(?:9\d|(?:19|20)\d{2})/[Dd]?\d+\w*(?!/))";
    format!(
        r"(?:(?:{prefix})s?{gap}(?=\d)|(?i:(?:{prefix}|{common})s?|{words}){gap}{year}|IT\s*{NO}?(?=\d{{3,4}}(?!\w)))"
    )
}

/// Every number, with the provision word or ruling prefix before it. `lead` holds
/// `subsection (2) of`.
pub(super) fn number() -> String {
    let link = r"(?:\s*,\s*|\s*[–-]\s*|\s+)?(?:(?:and/or|and|or|to)\s+)?";
    let parts = format!(r"(?:{PARTS}|[ \t]+{SPACED_PART})(?:{link}{SPACED_PART})*");
    let lead = format!(r"(?:{WORDS}\.?\s*{parts}\s+(?:of|in|to)\s+(?:the\s+)?){{0,3}}");
    let gap = format!(r#"\.?[*]*\s*(?:(?<=[\s.]){NO})?[*(\["“'‘`]*"#);
    let label = format!(
        r"\d\w*(?:(?:[-./‐‑−]+(?!{WORDS}[\s.]*\d)|[-‐‑]\n[ \t]*(?=\d))[^\W_]+)*(?:{parts})?"
    );
    let amount = r"(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?[A-Za-z]{0,2}";
    let money = format!(r"(?:(?<=[$€£])|(?<=[$€£]\s)){amount}(?:[-‐‑–]{amount})?(?!\w|[-‐‑]\d)");
    // The hyphen in `5,000-10,000` joins 2 amounts, and that in `97,104-10` does not.
    let thousands = r"\d{1,3}(?:,\d{3})+(?:\.\d+)?(?!\w|[-‐‑]\d(?!\d{0,2},\d{3}))";
    format!(
        r"(?:{WORD_START}(?:(?P<ruling>{})|{lead}(?P<word>{WORDS})(?P<gap>{gap}))|(?<!\w))(?P<number>\d{{1,2}}:[0-5]\d(?!\d)|{money}|{thousands}|{label})",
        ruling()
    )
}

/// Where a sentence ends: a stop, a blank line, a table bar or the start of a list item. A
/// stop does not end one before `No 5` or `(5)`. `marker` is an item's own number.
pub(super) fn sentence_end() -> String {
    let stop = r"(?<!\bcf)(?<!\bviz)(?<!\betc)(?<!\be\.g)(?<!\bi\.e)(?<!\breg)(?<!\bregs)[.!?]";
    let marker = r"(?P<marker>\d{1,3}(?:(?:\.\d{1,3})*[.)]|(?:\.\d{1,3})+))";
    format!(
        r"{stop}(?=\s+(?!{NO}\d)(?:[A-Z]|\((?!\d))|\s*\Z)|(?:\A|\n\s*\n|\n|(?<=\n))[ \t>]*(?:(?=[*•+-][ \t])|(?={marker}[ \t]))|\n\s*\n|\|"
    )
}
