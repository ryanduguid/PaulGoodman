// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `search cite-check`: the verdict on each draft of a table, and that nothing with the
//! shape of a citation is left out of the report. Every draft is fabricated.
#[path = "support/cite_index.rs"]
mod cite_index;

use std::process::Command;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use cite_index::{Index, TITLES};
use regex::Regex;
use serde_json::Value;

/// A section of the table, an exit code, what the report lists and the draft.
struct Row {
    section: &'static str,
    code: i32,
    listed: &'static str,
    draft: String,
}

fn table() -> Vec<Row> {
    let mut section = "";
    let mut rows = Vec::new();
    for line in include_str!("data/cite_check.txt").lines() {
        if let Some(name) = line.strip_prefix("## ") {
            section = name;
        } else if let Some((code, rest)) = line.split_once(" | ") {
            let (listed, draft) = rest.split_once(" | ").unwrap();
            rows.push(Row {
                section,
                code: code.parse().unwrap(),
                listed,
                draft: draft.replace("\\n", "\n").replace("\\u00a0", "\u{a0}"),
            });
        }
    }
    rows
}

fn field<'a>(entry: &'a Value, name: &str) -> &'a str {
    entry[name].as_str().unwrap_or_default()
}

/// An entry as the table writes it: `resolved 8-1 ITAA97` or `unread s 4.2`.
fn listed(entry: &Value) -> String {
    let outcome = field(entry, "outcome");
    if matches!(outcome, "unread" | "skipped") {
        return format!("{outcome} {}", field(entry, "citation"));
    }
    let title = TITLES.iter().find(|t| t.0 == field(entry, "register_id"));
    let title = title.map_or(String::new(), |t| format!(" {}", t.1));
    format!("{outcome} {}{title}", field(entry, "key"))
}

#[test]
fn every_draft_of_the_table_gets_its_verdicts() {
    let index = Index::new();
    let rows = table();
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let (code, entries) = index.entries(&row.draft);
            let got: Vec<String> = entries.iter().map(listed).collect();
            let got = got.join("; ");
            let right = (code, &*got) == (row.code, row.listed);
            (!right).then(|| format!("{code} | {got} | {:?}", row.draft))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let count = |section: &str, code: i32| {
        let rows = rows.iter().filter(|r| r.section == section);
        assert!(rows.clone().all(|r| r.code == code), "{section}");
        rows.count()
    };
    assert!(count("Correct drafts", 0) >= 30);
    assert!(count("Prose with no citation", 3) >= 30);
    assert!(count("A negative or a contrast before the Act", 1) >= 10);
    assert!(rows.len() >= 200);
}

/// The broad pattern, written apart from the scanner's: a provision word or an ATO ruling
/// prefix, then a digit. `r` needs a decimal number, and a prefix such as `TD` a year and a
/// slash, as BUILD.md says. The regex crate has no look-behind, so `candidates` checks what
/// stands before it.
static CANDIDATE: LazyLock<Regex> = LazyLock::new(|| {
    let words = "(?:sub-?)*(?:sections?|sects?|sctns?|secs?|ss?|paragraphs?|paras?|divisions?|divs?|clauses?|cls?|cll|items?|regulations?|regs?)|§§?";
    let rulings = r"(?:PS ?LA|GSTR|GSTD|GSTB|LCTD|FTD|SMSFR|SMSFD|PCG|LCG|WETR|TR)";
    let gap = r#"\.?(?:\s*(?i:nos?|numbers?)\b\.?)?\s*[(\["“'‘]?"#;
    let narrow = r"(?i:MT|CR|PR|ER|TA|ID|TD|LCR|SGD)\s?(?P<year>(?:19|20)\d\d/\d)|IT (?:No\.? )?(?P<it>\d{3})|(?i:rr?)\.?\s(?P<rule>\d+\.\d)";
    let pattern = format!(r"(?:(?i:{words}){gap}|{rulings}\s?)(?P<number>\d)|{narrow}");
    Regex::new(&pattern).unwrap()
});
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d[0-9A-Za-z¹]*(?:[-.‐‑/][0-9A-Za-z¹]+)*(?P<parts>(?:\([0-9A-Za-z]{1,6}\))*)")
        .unwrap()
});
/// A joiner and the start of a number, after any bracketed parts joined to the last one, a
/// title and notes in brackets.
static JOINED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:,|;| and| to|–|-) ?\([0-9A-Za-z]{1,6}\))*(?: (?:of )?(?:the )?(?:ITAA|TAA) \d{4})?(?: [(\[][^()\[\]\n]*[)\]]){0,2}(?:\s*(?:,|;|&|\+)\s*(?:(?:and/or|and|or|&)\s+)?|\s+(?:and/or|and|or|to)\s+|\s*[–—]\s*)\d")
        .unwrap()
});

/// Each number in `draft` that the broad pattern finds, with every number joined to it.
fn candidates(draft: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for candidate in CANDIDATE.captures_iter(draft) {
        let start = candidate.get(0).unwrap().start();
        let mut before = draft[..start].chars().rev();
        let last = before.next();
        let after_letter = before.next().is_some_and(char::is_alphanumeric);
        let in_word = last.is_some_and(char::is_alphanumeric)
            || (matches!(last, Some('\'' | '’')) && after_letter)
            || draft[..start].ends_with("U.")
            || draft[..start].ends_with("P.");
        if in_word || candidate[0].matches('\n').count() > 1 {
            continue;
        }
        let number = ["number", "year", "it", "rule"].iter();
        let number = number.flat_map(|name| candidate.name(name)).next();
        let mut at = number.unwrap().start();
        loop {
            let number = NUMBER.captures(&draft[at..]).unwrap();
            let parts = number.name("parts").unwrap();
            found.push(&draft[at..at + parts.start()]);
            at += parts.end();
            match JOINED.find(&draft[at..]) {
                Some(joined) if joined.as_str().matches('\n').count() < 2 => at += joined.end() - 1,
                _ => break,
            }
        }
    }
    found
}

/// Whether `text` holds `number` whole. A provision word may touch it, as in `s8-1`.
fn holds(text: &str, number: &str) -> bool {
    let link = |c: char| matches!(c, '-' | '/');
    text.match_indices(number).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = &text[at + number.len()..];
        let more = after.trim_start_matches(link);
        !before.is_some_and(|c| c.is_numeric() || link(c))
            && !more.starts_with(char::is_alphanumeric)
    })
}

/// The candidates of `draft` that no entry accounts for: a citation by its key, by its
/// range, a bracketed part or the name of its title, and unread or skipped text by what it
/// quotes.
fn unaccounted<'d>(draft: &'d str, entries: &[Value]) -> Vec<&'d str> {
    let accounts = |entry: &Value, number: &str| {
        let quoted = holds(field(entry, "citation"), number);
        let part = field(entry, "citation").contains(&format!("({number})"));
        let year = holds(field(entry, "cited_act"), number);
        match field(entry, "outcome") {
            "unread" | "skipped" | "multi_section" => quoted,
            _ => field(entry, "key") == number || part || year,
        }
    };
    let mut numbers = candidates(draft);
    numbers.retain(|number| !entries.iter().any(|entry| accounts(entry, number)));
    numbers
}

#[test]
fn nothing_in_the_table_that_looks_like_a_citation_is_left_out() {
    let index = Index::new();
    let (mut found, mut lost) = (0, Vec::new());
    for row in table() {
        let entries = index.entries(&row.draft).1;
        let numbers = unaccounted(&row.draft, &entries);
        if !numbers.is_empty() {
            lost.push(format!("{:?} loses {numbers:?}", row.draft));
        }
        found += candidates(&row.draft).len();
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
    assert!(found > 300, "{found}");
    // The check itself fails when the report lacks one.
    let draft = "ITAA 1997 ss 8-1; 999-99 and reg 5";
    assert_eq!(candidates(draft), ["8-1", "999-99", "5"]);
    let mut entries = index.entries(draft).1;
    entries.remove(1);
    assert_eq!(unaccounted(draft, &entries), ["999-99"]);
}

/// The parts of the generated drafts.
const LEADS: [&str; 6] = [
    "",
    "See ",
    "ITAA 1997 ",
    "Under the ITAA 1936, ",
    "It is not taxed under the ITAA 1936, ",
    "At step 2 ",
];
const WORDS: [&str; 16] = [
    "s ",
    "ss ",
    "S",
    "Section ",
    "sections\n",
    "§ ",
    "sec. ",
    "para ",
    "Subdiv ",
    "cl ",
    "items ",
    "Reg ",
    "section no ",
    "subsection (",
    "TR ",
    "s '",
];
const NUMBERS: [&str; 4] = ["901", "902-9(1)", "903.4", "904GZZZZH"];
const JOINERS: [&str; 15] = [
    "",
    ", 95",
    "; 95-1",
    " and 95",
    ",95A",
    " and/or 95-1",
    " to 95",
    "–95",
    ", & 95",
    " (a loss) and 95",
    " (Losses), 95",
    " [now s 96] and 95",
    " of the ITAA 1936, 95 and 95A",
    " of the ITAA 1936 (Cth); 95",
    ", 2019-20 and 95",
];
const ENDS: [&str; 6] = [
    " applies.",
    " of the former Act.",
    " of the ITAA 1997 contracts are taxed.",
    " of the lease.",
    " returns were lodged.",
    " May 2026.",
];

#[test]
fn nothing_in_generated_drafts_that_looks_like_a_citation_is_left_out() {
    let index = Index::new();
    let (mut drafts, mut lost) = (0, Vec::new());
    for (i, lead) in LEADS.iter().enumerate() {
        for (j, word) in WORDS.iter().enumerate() {
            for (k, number) in NUMBERS.iter().enumerate() {
                for (l, joiner) in JOINERS.iter().enumerate() {
                    // Every pair of parts, with every fourth combination of the endings.
                    let ends = ENDS.iter().enumerate();
                    for (_, end) in ends.filter(|(m, _)| (i + j + k + l + m) % 4 == 0) {
                        let draft = format!("{lead}{word}{number}{joiner}{end}");
                        let entries = index.entries(&draft).1;
                        let numbers = unaccounted(&draft, &entries);
                        if !numbers.is_empty() {
                            lost.push(format!("{draft:?} loses {numbers:?}"));
                        }
                        drafts += 1;
                    }
                }
            }
        }
    }
    assert!(drafts >= 5_000, "{drafts}");
    lost.truncate(40);
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

#[test]
fn a_skipped_entry_has_its_own_heading_and_no_effect_on_the_exit_code() {
    let index = Index::new();
    let draft = "Under ITAA 1936 s 8, 10 May 2026 is the due date.\nSee clause 5 of the lease.";
    let (code, out) = index.check(draft, &[]);
    assert_eq!(code, 0, "{out}");
    let skipped = "Skipped, as the text beside each shows it is not a citation of legislation:\n\
        line 1: 10 May 2026: a date\n\
        line 2: clause 5 of the lease: of a document that is not legislation\n\
        1 citations: 1 resolved. ";
    assert!(out.contains(skipped), "{out}");
    let (_, entries) = index.entries(draft);
    let skipped = &entries[1];
    assert_eq!(entries.len(), 3);
    assert_eq!(
        (&skipped["kind"], &skipped["line"]),
        (&"skipped".into(), &1.into())
    );
    assert_eq!(skipped["reason"], "a date");
    assert!(skipped["register_id"].is_null() && skipped["cited_act"].is_null());
    // Every entry has the same fields.
    let names =
        |entry: &Value| -> Vec<String> { entry.as_object().unwrap().keys().cloned().collect() };
    assert_eq!(names(skipped), names(&entries[0]));

    let (code, out) = index.check("See clause 5 of the lease.", &[]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("0 citations: no citations read."), "{out}");
    let (code, out) = index.check("No law was cited.", &[]);
    assert!(code == 3 && !out.contains("Skipped, as"), "{out}");
    // `--as-at` gives a skipped entry no standing.
    let (code, out) = index.check(draft, &["--as-at", "2099-07-15", "--json"]);
    assert_eq!(code, 0, "{out}");
    let entry: Value = serde_json::from_str(out.lines().nth(1).unwrap()).unwrap();
    assert!(entry["as_at"].is_null(), "{out}");
}

#[test]
fn a_failure_outranks_unread_text_and_unread_text_a_clean_report() {
    let index = Index::new();
    for (draft, code) in [
        ("See s 999-99 of the ITAA 1997 and TR 9999/1.", 1),
        ("See s 8-1 of the ITAA 1997. TR 9999/1 agrees.", 4),
        ("TR 9999/1 agrees, as clause 5 of the lease does.", 4),
        ("Clause 5 of the lease agrees.", 3),
        (
            "Section 8-1 of the ITAA 1997 and clause 5 of the lease agree.",
            0,
        ),
    ] {
        assert_eq!(index.check(draft, &[]).0, code, "{draft}");
    }
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fadden"));
        command
            .args(["search", "cite-check"])
            .args(args)
            .output()
            .unwrap()
    };
    assert_eq!(run(&[]).status.code(), Some(2));
    let help = String::from_utf8(run(&["--help"]).stdout).unwrap();
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(help.contains("is listed as skipped and does not change the exit code"));
}

#[test]
fn a_title_given_stands_in_only_for_a_citation_that_names_no_source() {
    let index = Index::new();
    let title = ["--title", TITLES[0].0, "--json"];
    for (draft, code, want) in [
        ("Under s 8-1 a loss is deductible.", 0, "assumed 8-1 ITAA97"),
        ("Under s 999-99 a claim fails.", 1, "not_held 999-99 ITAA97"),
        (
            "Under s 8-1 and s 8-5 it is.",
            0,
            "assumed 8-1 ITAA97; assumed 8-5 ITAA97",
        ),
        ("See s 8-1 of the former Act.", 1, "ambiguous 8-1"),
        (
            "Unless taxed under the ITAA 1936, s 8 applies.",
            1,
            "ambiguous 8",
        ),
        (
            "Under s. 109ZZZ ITAA36 it is taxed.",
            4,
            "unread s. 109ZZZ ITAA36",
        ),
        ("See para 5 above.", 4, "unread para 5"),
        (
            "As paragraph 5(a) above says, it is due.",
            4,
            "unread paragraph 5(a)",
        ),
        (
            "Under s 8 of the lease it is due.",
            3,
            "skipped s 8 of the lease",
        ),
    ] {
        let (got, out) = index.check(draft, &title);
        let entries = out
            .lines()
            .map(|l| listed(&serde_json::from_str(l).unwrap()));
        let entries: Vec<String> = entries.collect();
        assert_eq!((got, &*entries.join("; ")), (code, want), "{draft}");
    }
}

#[test]
fn a_citation_is_printed_with_its_nearest_sections_standing_and_quotations() {
    let index = Index::new();
    let draft = "Section 8-9 of the ITAA 1997 is \"a rule\". See clause 5 of the lease.";
    let (code, out) = index.check(draft, &["--as-at", "2099-07-15"]);
    assert_eq!(code, 1, "{out}");
    let lines: Vec<&str> = out.lines().take(5).collect();
    assert!(lines[0].starts_with("line 1: not_held: Section 8-9 of the ITAA 1997:"));
    assert_eq!(lines[1], "  nearest held sections: 8-5, 10");
    assert!(
        lines[2].starts_with("  as at 2099-07-15: captured"),
        "{out}"
    );
    assert!(
        lines[3].ends_with(": a rule") && lines[4].starts_with("Skipped, "),
        "{out}"
    );
}

#[test]
fn a_report_quotes_the_draft_as_it_is_written() {
    let index = Index::new();
    let (_, out) = index.check("See _s 8-1_ of the ITAA 1997.", &[]);
    assert!(out.contains("resolved: s 8-1_ of the ITAA 1997: "), "{out}");
    // The text looked back over can start inside a character.
    let accented = format!("{} and ITAA 1997 s 8-1.", "é".repeat(200));
    assert_eq!(index.check(&accented, &[]).0, 0);
    // A lead longer than the scanner looks back over does not start the draft.
    let long = format!(
        "{}. Taxed under the ITAA 1936, s 8 applies.",
        "word ".repeat(300)
    );
    assert_eq!(index.check(&long, &[]).0, 1);
}

#[test]
fn a_long_draft_is_read_in_time_that_grows_with_its_length() {
    let index = Index::new();
    let digits = format!("s {} of the ITAA 1997.", "9".repeat(5_000));
    let list: Vec<String> = (1_001..2_001).map(|n| n.to_string()).collect();
    let list = format!("ITAA 1997 ss {}.", list.join(", "));
    let shared = format!("{}s 8-1 of the ITAA 1997", "s 8-1 and ".repeat(50));
    let noted = format!("ITAA 1997 ss {}8-5.", "8-1 (see s 8), ".repeat(500));
    for (draft, count, code) in [
        ("s 8 and ".repeat(10_000), 10_000, 1),
        ("s 8 é and ".repeat(10_000), 10_000, 1),
        ("section 8 and ".repeat(5_000), 5_000, 1),
        ("TR 2022/1, ".repeat(5_000), 5_000, 4),
        ("subsection (1) of ".repeat(5_000), 1, 4),
        (digits, 1, 1),
        (list, 1_000, 1),
        (shared, 51, 1),
        (noted, 1_001, 1),
    ] {
        let start = Instant::now();
        let (got, entries) = index.entries(&draft);
        let name: String = draft.chars().take(20).collect();
        assert_eq!((got, entries.len()), (code, count), "{name}");
        // Generous, as a debug build under coverage is slow: a scan that read the draft
        // once for each citation took minutes.
        assert!(start.elapsed() < Duration::from_secs(60), "{name}");
        let quoted = entries.iter().map(|e| field(e, "citation").len());
        assert!(quoted.sum::<usize>() < 40 * draft.len(), "{name}");
    }
}
