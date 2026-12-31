// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Sample titles with repeated Divisions in Parts and Schedules.

use super::super::{ACT, Case, OTHER, build, case, row, s, search, write_sources, write_title};
use super::ITAA36;
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeMap;

fn sections(rid: &str, entries: &[(&str, &str, &str)]) -> Vec<Value> {
    (1..)
        .zip(entries)
        .map(|(ordinal, &(number, heading, text))| {
            row(rid, ordinal, Some(number), text, heading, None)
        })
        .collect()
}

fn income_tax_rows() -> Vec<Value> {
    sections(
        ITAA36,
        &[
            (
                "6",
                "6 Interpretation",
                "See Division 3 of Part VA, Division 3 of Part VA of this Act, \
                 Divisions 3 and 4 of Part VA, Division 3, Division 6, \
                 Division 6 under Part IX, Division 3 of Part IX and Division 3 of Part VIIB.",
            ),
            (
                "51",
                "51 Losses and outgoings",
                "Deductions under Division 3 of Part III.",
            ),
            ("97", "97 Beneficiary", "Trust income."),
            (
                "166",
                "166 Assessment",
                "See section 202C under Division 3 of Part VA. \
                 See section 202E under Division 4 of Part VA of this Act.",
            ),
            ("202C", "202C Quotation", "Quotation of tax file numbers."),
            ("202D", "202D Form", "Form of quotation."),
            ("202E", "202E Offences", "Offences."),
            ("251T", "251T [Repealed]", "[Repealed]"),
        ],
    )
}

fn levels(container: &str, division: &str) -> Vec<String> {
    vec![
        format!("## {container}"),
        format!("### Division {division}"),
    ]
}

fn income_tax_headings() -> BTreeMap<usize, Vec<String>> {
    BTreeMap::from([
        (1, vec!["## Part I\u{2014}Preliminary".into()]),
        (
            2,
            levels(
                "Part III\u{2014}Liability to taxation",
                "3\u{2014}Deductions",
            ),
        ),
        (3, vec!["### Division 6\u{2014}Trust income".into()]),
        (
            4,
            levels(
                "Part IV\u{2014}Returns and assessments",
                "3\u{2014}Assessments",
            ),
        ),
        (
            5,
            levels(
                "Part VA\u{2014}Tax file numbers",
                "3\u{2014}Quotation of tax file numbers",
            ),
        ),
        (7, vec!["### Division 4\u{2014}Offences".into()]),
        (
            8,
            levels("Part VIIB\u{2014}Medicare levy", "3\u{2014}Repealed"),
        ),
    ])
}

fn cross_references() -> Vec<Value> {
    sections(
        OTHER,
        &[
            (
                "5",
                "5 Cross reference",
                "See Division 3 of Part VA of the ITAA 1936, Division 3 of the ITAA 1936, \
                 Division 6 of the ITAA 1936, Division 6 of Part IX of the ITAA 1936, \
                 Division 6 of Part Ix of the ITAA 1936, Division 12 of Part 2-5 of the \
                 Sample Levy Act 2099 and Division 12 of the Sample Levy Act 2099. \
                 See Division 6 under Part IX of the ITAA 1936.",
            ),
            (
                "4",
                "4 Definitions",
                "tfn rule means a rule under Division 3 of Part VA of the ITAA 1936 or \
                 Division 3 of the ITAA 1936.",
            ),
        ],
    )
}

fn levy_rows() -> Vec<Value> {
    sections(
        ACT,
        &[
            (
                "12-1",
                "12-1 Withholding",
                "See Division 13. See Division 14 of Part 1.",
            ),
            ("12-2", "12-2 Schedule", "Schedule."),
            ("13-1", "13-1 First", "First schedule."),
            ("14-1", "14-1 Amounts", "First amount."),
            ("13-2", "13-2 Second", "Second schedule."),
            ("14-2", "14-2 Amounts", "Second amount."),
        ],
    )
}

pub(super) fn division_corpus() -> Case {
    let c = case();
    let headings = BTreeMap::from([
        (
            1,
            levels("Part 2\u{2011}5\u{2014}Pay as you go", "12\u{2014}Payments"),
        ),
        (2, levels("Schedule 1\u{2014}Other", "12\u{2014}Other")),
        (3, vec!["### Division 13\u{2014}First".into()]),
        (4, levels("Part 1\u{2014}Amounts", "14\u{2014}First")),
        (5, levels("Schedule 2\u{2014}Other", "13\u{2014}Second")),
        (6, levels("Part 1\u{2014}Amounts", "14\u{2014}Second")),
    ]);
    let mut listed = Vec::new();
    for (rid, name, rows, structure) in [
        (
            ITAA36,
            "Income Tax Assessment Act 1936",
            income_tax_rows(),
            income_tax_headings(),
        ),
        (
            OTHER,
            "Other Sample Act 2099",
            cross_references(),
            BTreeMap::new(),
        ),
        (ACT, "Sample Levy Act 2099", levy_rows(), headings),
    ] {
        let count = rows.len() as i64;
        listed.push(write_title(
            &c.root, rid, name, &rows, &structure, true, count,
        ));
    }
    write_sources(&c.root, listed);
    c
}

pub(super) fn indexed_corpus() -> (Case, Connection) {
    let c = division_corpus();
    build(&c);
    let conn = search::open_index(&s(&c.out)).expect("open repeated Division index");
    (c, conn)
}
