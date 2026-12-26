// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `search cite-check`: the verdict on each draft of a table, and what holds for any draft.
//! Every draft is fabricated.
#[path = "support/cite_index.rs"]
mod cite_index;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::time::{Duration, Instant};

use cite_index::{Index, TITLES};
use serde_json::Value;

fn field<'a>(entry: &'a Value, name: &str) -> &'a str {
    entry[name].as_str().unwrap_or_default()
}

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
    assert!(count("A negative or a contrast before the Act", 4) >= 10);
    // The 2 closed lists of BUILD.md, and drafts 1 step outside each.
    assert!(count("Shapes that are skipped", 0) >= 20);
    for section in [
        "Near misses of a skipped shape",
        "Near misses of a judged shape",
    ] {
        assert!(count(section, 4) >= 20);
        let mut rows = rows.iter().filter(|r| r.section == section);
        assert!(
            rows.all(|r| r.listed.contains("unread") && !r.listed.contains("skipped")),
            "{section}"
        );
    }
    let mut judged = rows
        .iter()
        .filter(|r| r.section == "Shapes that are judged");
    assert!(judged.clone().count() >= 20);
    assert!(judged.all(|r| r.code < 2 && !r.listed.contains("unread")));
}

/// Windows line breaks and the byte-order mark some editors save change no verdict.
#[test]
fn a_draft_saved_on_windows_gets_the_same_verdicts() {
    let index = Index::new();
    let verdicts = |draft: &str| {
        let (code, entries) = index.entries(draft);
        let entries = entries
            .iter()
            .map(|entry| (listed(entry), entry["line"].clone()));
        (code, entries.collect::<Vec<_>>())
    };
    let rows = table();
    let broken = rows.iter().filter(|row| row.draft.contains('\n'));
    let numbered = rows.iter().filter(|row| row.draft.starts_with(['1', '2']));
    assert!(broken.clone().count() >= 50 && numbered.clone().count() >= 10);
    for draft in broken.chain(numbered).map(|row| &row.draft) {
        let saved = format!("\u{feff}{}", draft.replace('\n', "\r\n"));
        assert_eq!(verdicts(&saved), verdicts(draft), "{draft:?}");
    }
    // A quotation's place is still counted in the bytes of the draft as saved.
    let draft = "\u{feff}1. Section 8-1 of the\r\nITAA 1997 is \"a rule\".";
    let (_, entries) = index.entries(draft);
    let quotation = &entries[1]["quotations"][0];
    assert_eq!(quotation["start"], draft.find('"').unwrap());
}

/// Parts of the generated drafts: citations, what may stand between them and odd text.
const PARTS: [&str; 83] = [
    "See ",
    "ITAA 1997 ",
    "Under the ITAA 1936, ",
    "It is not taxed under the ITAA 1936, ",
    "At step 2 ",
    "Since 2025 Regulation of losses (50) and Trusts Act 2099, ",
    "As S. 2020 Regs ",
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
    "901",
    "902-9(1)",
    "903.4.12",
    "904GZZZZH",
    "1983",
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
    " and possibly 95",
    " up to and including 95",
    " -- 95",
    " … and 95",
    "/95",
    ",\n- 95\n- 95A",
    " (but not 96) to 95",
    " (about 96 trusts)-95 (or $7,000-$9,000)",
    "-S95",
    " and S95 of Superannuation Industry (Supervision) Act 2093 or 95",
    "\nRegs 95 and 1.10.15",
    " (ITAA 1936 s 95(1)) or the 1936 Act, 95",
    " of the same Act, 95",
    " of the ITAA 1936 as amended, 95 and 8-1 of the ITAA 1997, 95A",
    " applies.",
    " of the former Act.",
    " of the ITAA 1997 contracts are taxed.",
    " of the lease.",
    " returns were lodged.",
    " May 2026.",
    " of Corporations Regulations 2001.",
    " of Sample Trusts (1997 Act) Act 2099.",
    "Schedule 1 to the Taxation Administration Act",
    " and the Corporations Act, Schedule 2",
    " or 1997",
    "/1997",
    "\n\n1. ",
    "\n2) ",
    "the 1936 Act",
    "é",
    "\u{a0}",
    "\u{200b}",
    "٣",
    "₂",
    "𝟗",
    "😀",
    "\r\n",
    "_",
    "**",
    "“s 8-1”",
    "|",
];
/// The closed list in BUILD.md, as a report words it.
const SKIPS: [&str; 7] = [
    "a date",
    "numbers an item of the draft's own list",
    "an amount of money",
    "a percentage",
    "a time",
    "a pinpoint or the year of a case",
    "of a document that is not legislation",
];

/// What is wrong with the report on `draft`, if anything.
fn broken_promise(index: &Index, draft: &str) -> Option<String> {
    let report = catch_unwind(AssertUnwindSafe(|| index.entries(draft)));
    let Ok((_, entries)) = report else {
        return Some(format!("{draft:?} panics"));
    };
    let kept = |entry: &Value| match field(entry, "outcome") {
        "unread" => true,
        "skipped" => SKIPS.contains(&field(entry, "reason")),
        _ => !field(entry, "cited_act").is_empty(),
    };
    let wrong = entries.iter().find(|entry| !kept(entry))?;
    Some(format!("{draft:?} has {wrong}"))
}

#[test]
fn a_generated_draft_never_panics_or_breaks_a_closed_list() {
    let index = Index::new();
    // A fixed linear congruential sequence, so that a failure repeats.
    let mut seed = 1_u64;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        usize::try_from(seed >> 33).unwrap() % below
    };
    let drafts = (0..5_000).map(|_| {
        let parts = (0..=next(8)).map(|_| PARTS[next(PARTS.len())]);
        parts.collect::<String>()
    });
    let drafts: Vec<String> = drafts.collect();
    let broken: Vec<String> = drafts
        .iter()
        .filter_map(|draft| broken_promise(&index, draft))
        .take(20)
        .collect();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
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
    // The help, the text report and `--json`, on stderr, make the same promise.
    let promise = "cite-check judges the citations it recognises, in the forms BUILD.md lists, \
        and can miss others, so a person still reads the draft.";
    assert!(help.contains(promise));
    let draft = "See s 8-1 of the ITAA 1997. TR 9999/1 agrees. See clause 5 of the lease.";
    let (_, out) = index.check(draft, &[]);
    let totals = format!("2 citations: 1 resolved, 1 unread. {promise}");
    assert!(out.contains(&totals), "{out}");
    let paths = ["index.sqlite", "draft.md"].map(|name| index.path(name));
    let [built, draft] = paths.each_ref().map(|path| path.to_str().unwrap());
    let json = run(&[built, draft, "--json"]);
    assert_eq!(String::from_utf8(json.stderr).unwrap().trim_end(), totals);
    assert_eq!(String::from_utf8(json.stdout).unwrap().lines().count(), 3);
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
        ("See s 8-1 of the former Act.", 4, "unread s 8-1"),
        (
            "Unless taxed under the ITAA 1936, s 8 applies.",
            4,
            "unread s 8",
        ),
        ("Under s. 109ZZZ ITAA36 it is taxed.", 4, "unread s. 109ZZZ"),
        ("See para 5 above.", 4, "unread para 5"),
        (
            "As paragraph 5(a) above says, it is due.",
            4,
            "unread paragraph 5(a)",
        ),
        (
            "It is due under s 8 of the lease.",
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
    // So can the end of the text looked ahead over.
    for lead in ["", "a "] {
        let accented = format!("{lead}ITAA 1997 s 8-1 {}", "é".repeat(300));
        assert_eq!(index.check(&accented, &[]).0, 0);
    }
    // The Act after a lead longer than the scanner looks back over does not open its sentence.
    let long = format!("{}under the ITAA 1936, s 8 applies.", "word ".repeat(300));
    assert_eq!(index.check(&long, &[]).0, 4);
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
        ("s 8 and ".repeat(10_000), 10_000, 4),
        ("s 8 é and ".repeat(10_000), 10_000, 4),
        ("section 8 and ".repeat(5_000), 5_000, 4),
        ("TR 2022/1, ".repeat(5_000), 5_000, 4),
        ("subsection (1) of ".repeat(5_000), 1_250, 4),
        (digits, 1, 1),
        (list, 1_000, 1),
        (shared, 51, 4),
        (noted, 1_001, 4),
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
