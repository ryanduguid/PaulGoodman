// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Group the original fixtures and tests by subject.

use super::candidates::{fragments, section_heading};
use super::headings::{
    before_table_title, nested_title, printed_successor, separate_title, split_inline_heading,
    trim_diagram_label, wrapped_heading,
};
use super::notes::{ruled_note_matches, trim_displaced_note, trim_unruled_note};
use super::page_tail::{PageTail, printed_label};
use super::recovery::{displaced_column, joined_opening, table_start};
use super::sequence::later_line_labels;
use super::*;

fn page(number: u32, text: &str) -> Page {
    Page {
        page: number,
        text: text.into(),
        provenance: "native".into(),
        needs_review: false,
    }
}

fn recovered(pages: &[Page], readings: &[String], label: &str) -> Value {
    resolve(
        label,
        index(pages, Some(readings))
            .into_iter()
            .filter(|anchored| anchored.label == label)
            .map(|anchored| anchored.candidate)
            .collect(),
    )
}

const LOST: &str =
    "Extraction lost this label; the second reader places it. Read the source page to confirm.";

/// As AASB S2 (December 2025) B20 to B31: the labels come first, the bodies after, and a
/// page-foot footnote's number is lost too.
fn column() -> ([Page; 3], Vec<String>) {
    let pages = [
            page(1, "B24 Fabricated earlier text applies.
"),
            page(
                2,
                "B25

B26

B27

In some fabricated circumstances an entity discloses more.

## Fabricated heading

Paragraph 29(a) requires an entity to disclose the fabricated approach.
**The fabricated approach set out** The Fabricated Protocol includes several approaches an entity might use.
This is a fabricated footnote the reader numbers.
",
            ),
            page(3, "B28 Fabricated later text applies.
"),
        ];
    let readings = [
        "B24 Fabricated earlier text applies.
",
        "B25 In some fabricated circumstances an entity
discloses more.
Fabricated heading
B26 Paragraph 29(a) requires an entity to disclose the fabricated approach.
The fabricated approach set out
B27 The Fabricated Protocol includes several approaches an entity
might use.
4 This is a fabricated footnote the reader numbers.
",
        "B28 Fabricated later text applies.
",
    ]
    .map(String::from)
    .into();
    (pages, readings)
}

mod anchors;
mod boundaries;
mod captions;
mod columns;
mod footnotes;
mod headings;
mod omissions;
mod recovery;
mod tables;
