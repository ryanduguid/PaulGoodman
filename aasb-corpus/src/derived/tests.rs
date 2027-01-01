// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Group the original fixtures and tests by subject.

use super::*;

fn page(number: u32, text: &str) -> Page {
    Page {
        page: number,
        text: text.into(),
        provenance: "native".into(),
        needs_review: false,
    }
}

fn cited(text: &str) -> Vec<(String, String)> {
    citations(&[page(1, text)])
        .into_iter()
        .map(|c| (c.standard, c.label))
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(s, l)| ((*s).to_owned(), (*l).to_owned()))
        .collect()
}

#[test]
fn citations_name_a_standard_and_each_listed_label() {
    assert_eq!(
        cited("as required by paragraph 26 of AASB 16."),
        pairs(&[("AASB 16", "26")])
    );
    assert_eq!(
        cited("paragraphs 26, 27 and Aus27.1 of\n**AASB 16** Leases"),
        pairs(&[("AASB 16", "26"), ("AASB 16", "27"), ("AASB 16", "Aus27.1")])
    );
    // A range cites its endpoints only; a subparagraph cites its parent.
    assert_eq!(
        cited("paragraphs B19–B21 of AASB 3 and paragraph 35(a) of AASB S2,"),
        pairs(&[("AASB 3", "B19"), ("AASB 3", "B21"), ("AASB S2", "35")])
    );
    assert_eq!(
        cited("Paragraph 9 of AASB 10 is amended."),
        pairs(&[("AASB 10", "9")])
    );
    assert!(cited("paragraph 26 of this Standard").is_empty());
    assert!(cited("paragraph 5 and Appendix B of AASB 3").is_empty());
    assert!(cited("paragraphs of AASB 16").is_empty());
    let found = citations(&[
        page(1, "Intro.\n"),
        page(2, "x\nsee paragraph 9 of AASB 10"),
    ]);
    assert_eq!((found[0].pdf_page, found[0].line), (2, 2));
}

#[test]
fn kinds_come_from_catalogue_rows() {
    assert_eq!(kind(&[json!({"standard":"AASB 16"})]), "standard");
    assert_eq!(
        kind(&[json!({"title":"AASB 2026-1 Amendments to Australian Accounting Standards"})]),
        "amending_standard"
    );
    assert_eq!(
        kind(&[json!({"standard":"AASB Interpretation 12"})]),
        "interpretation"
    );
    assert_eq!(
        kind(&[json!({"title":"Agenda Decision: Fabricated topic"})]),
        "agenda_decision"
    );
    assert_eq!(kind(&[]), "other");
}

fn catalogue() -> Value {
    json!({"retrieved_date":"2026-10-15","listings":[
            {"standard":"AASB 1060","title":"General Purpose Financial Statements – Simplified Disclosures for For-Profit and Not-for-Profit Tier 2 Entities"},
            {"standard":"AASB 1061","title":"General Purpose Financial Statements – Not-for-Profit Private Sector Tier 3 Entities"},
            {"standard":"AASB 16","title":"Leases"}]})
}

#[test]
fn tiers_are_read_from_titles_and_otherwise_left_empty() {
    let tier = |row: Value| reporting_tier(&catalogue(), &[row])["tier"].clone();
    assert_eq!(tier(json!({"standard":"AASB 1060"})), 2);
    assert_eq!(tier(json!({"standard":"AASB 1061"})), 3);
    assert_eq!(
        tier(
            json!({"title":"AASB 2024-1 Amendments – Supplier Finance Arrangements: Tier 2 Disclosures"})
        ),
        2
    );
    assert_eq!(tier(json!({"standard":"AASB 16"})), Value::Null);
    assert_eq!(
        tier(
            json!({"title":"AASB 2021-6 Amendments – Disclosure of Accounting Policies: Tier 2 and Other Australian Accounting Standards"})
        ),
        Value::Null
    );
    assert_eq!(
        reporting_tier(&catalogue(), &[json!({"standard":"AASB 1060"})])["basis"],
        "General Purpose Financial Statements – Simplified Disclosures for For-Profit and Not-for-Profit Tier 2 Entities"
    );
}

fn status(text: Option<&str>) -> Value {
    validity(&catalogue(), &[json!({"applies_to_periods_text":text})])
}

#[test]
fn validity_restates_catalogue_periods_at_the_retrieval_date() {
    let current = status(Some(
        "Applies to periods beginning on or after 1 July 2026 but before 1 January 2027",
    ));
    assert_eq!(current["status"], "current");
    assert_eq!(current["applies_from"], "2026-07-01");
    assert_eq!(current["applies_before"], "2027-01-01");
    assert_eq!(current["as_at"], "2026-10-15");
    let future = status(Some(
        "Applies to periods beginning on or after 1 January 2027",
    ));
    assert_eq!(future["status"], "not_yet_effective");
    assert_eq!(future["applies_before"], Value::Null);
    let old = status(Some(
        "Applies to periods beginning on or after 1 January 2025 but before 1 July 2026",
    ));
    assert_eq!(old["status"], "superseded");
    let amendment = status(Some(
        "beginning on or after 1 July 2025 that end on or after 28 February 2026",
    ));
    assert_eq!(amendment["applies_from"], "2025-07-01");
    assert_eq!(amendment["status"], "current");
    assert_eq!(amendment["periods_ending_on_or_after"], "2026-02-28");
}

#[test]
fn but_before_bounds_the_clause_it_follows() {
    // After an end-date clause it bounds period ends, not beginnings.
    let ends = status(Some(
        "Applies to periods beginning on or after 1 January 2023 that end on or after 30 June 2023 but before 30 September 2023",
    ));
    assert_eq!(ends["applies_before"], Value::Null);
    assert_eq!(ends["periods_ending_on_or_after"], "2023-06-30");
    assert_eq!(ends["periods_ending_before"], "2023-09-30");
    assert_eq!(ends["status"], "superseded");
    let both = status(Some(
        "Applies to periods beginning on or after 1 July 2021 but before 1 January 2022 that end before 30 June 2022",
    ));
    assert_eq!(both["applies_before"], "2022-01-01");
    assert_eq!(both["periods_ending_before"], "2022-06-30");
}

#[test]
fn period_end_bounds_count_and_unread_dates_leave_the_status_empty() {
    // A version for periods that end before a past date no longer applies to new periods.
    let ended = status(Some(
        "Applies to periods beginning on or after 1 January 2024 that end before 30 June 2024",
    ));
    assert_eq!(ended["status"], "superseded");
    assert_eq!(ended["periods_ending_before"], "2024-06-30");
    // Any date the text states in a way not read here leaves the status empty.
    // Early application is optional, so only the mandatory periods count.
    let early = status(Some(
        "Annual reporting periods beginning on or after 1 July 2021 but before 1 January 2027. Early application is permitted for periods beginning on or after 1 January 2020.",
    ));
    assert_eq!(early["status"], "current");
    // Rows for one PDF that state different periods but the same status keep it.
    let rows = validity(
        &catalogue(),
        &[
            json!({"applies_to_periods_text":"beginning on or after 1 January 2027"}),
            json!({"applies_to_periods_text":"beginning on or after 1 January 2028"}),
        ],
    );
    assert_eq!(rows["status"], "not_yet_effective");
    assert_eq!(rows["applies_from"], Value::Null);
    let unread = status(Some(
        "Applies to periods beginning on or after 1 January 2024 unless deferred to 1 July 2028",
    ));
    assert_eq!(unread["status"], Value::Null);
    assert_eq!(unread["applies_from"], "2024-01-01");
    for unstated in [
        status(None),
        status(Some("Voluntary for entities that elect to apply it.")),
    ] {
        assert_eq!(unstated["status"], Value::Null);
    }
    let disagree = validity(
        &catalogue(),
        &[
            json!({"applies_to_periods_text":"beginning on or after 1 January 2027"}),
            json!({"applies_to_periods_text":"beginning on or after 1 January 2025"}),
        ],
    );
    assert_eq!(disagree["status"], Value::Null);
    let undated = validity(
        &json!({}),
        &[json!({"applies_to_periods_text":"beginning on or after 1 January 2027"})],
    );
    assert_eq!(undated["status"], Value::Null);
    assert_eq!(undated["applies_from"], "2027-01-01");
}

#[test]
fn citations_read_bracketed_clauses_and_subparagraph_ranges() {
    assert_eq!(
        cited("(paragraph 26 of AASB 16) and [paragraphs 27 and 28 of AASB 16]"),
        pairs(&[("AASB 16", "26"), ("AASB 16", "27"), ("AASB 16", "28")])
    );
    assert_eq!(
        cited("paragraphs 26, 27(a)–(c) and 35(a) and (b) of AASB S2"),
        pairs(&[("AASB S2", "26"), ("AASB S2", "27"), ("AASB S2", "35")])
    );
    assert!(cited("paragraph (a) of AASB 16").is_empty());
    assert!(cited("paragraph (1) of AASB 16").is_empty());
}

#[test]
fn invalid_calendar_dates_are_refused_and_earlier_application_is_ignored() {
    for bad in [
        "beginning on or after 31 February 2027",
        "beginning on or after 29 February 2026",
        "beginning on or after 29 February 1900",
        "beginning on or after 31 April 2027",
        "beginning on or after 1 January 25",
    ] {
        let found = status(Some(bad));
        assert_eq!(found["applies_from"], Value::Null, "{bad}");
        assert_eq!(found["status"], Value::Null, "{bad}");
    }
    assert_eq!(
        status(Some("beginning on or after 29 February 2024"))["applies_from"],
        "2024-02-29"
    );
    assert_eq!(
        status(Some("beginning on or after 29 February 2000"))["applies_from"],
        "2000-02-29"
    );
    let earlier = status(Some(
        "Applies to periods beginning on or after 1 July 2026. Earlier application is permitted for periods beginning on or after 1 January 2025.",
    ));
    assert_eq!(earlier["status"], "current");
    assert_eq!(earlier["applies_from"], "2026-07-01");
}

#[test]
fn valid_iso_date_and_superseded_flag_preserve_calendar_and_unknown_bounds() {
    for ok in ["2026-10-15", "2024-02-29", "2000-02-29", "1000-01-01"] {
        assert!(valid_iso_date(ok), "{ok}");
    }
    for bad in [
        "2026-02-29",
        "1900-02-29",
        "2026-04-31",
        "2026-13-01",
        "2026-00-10",
        "2026-01-00",
        "0999-01-01",
        "2026/10/15",
        "2026-10/15",
        "2026-10-1",
        "2026-+1-01",
        "2026-10-é",
    ] {
        assert!(!valid_iso_date(bad), "{bad}");
    }
    assert_eq!(
        superseded_flag(&json!({"status": "superseded"})),
        Some(true)
    );
    assert_eq!(superseded_flag(&json!({"status": "current"})), Some(false));
    assert_eq!(
        superseded_flag(&json!({"status": "not_yet_effective"})),
        Some(false)
    );
    assert_eq!(superseded_flag(&json!({"status": null})), None);
}

#[test]
fn validity_at_treats_expiry_boundaries_as_exclusive() {
    let boundary = [json!({"applies_to_periods_text":
            "Applies to periods beginning on or after 1 July 2026 but before 1 January 2027"})];
    assert_eq!(
        validity_at(Some("2026-06-30"), &boundary)["status"],
        "not_yet_effective"
    );
    assert_eq!(
        validity_at(Some("2026-07-01"), &boundary)["status"],
        "current"
    );
    assert_eq!(
        validity_at(Some("2026-12-31"), &boundary)["status"],
        "current"
    );
    assert_eq!(
        validity_at(Some("2027-01-01"), &boundary)["status"],
        "superseded"
    );
    let end_bound = [json!({"applies_to_periods_text":
            "Applies to periods beginning on or after 1 January 2024 that end before 30 June 2024"})];
    assert_eq!(
        validity_at(Some("2024-06-29"), &end_bound)["status"],
        "current"
    );
    assert_eq!(
        validity_at(Some("2024-06-30"), &end_bound)["status"],
        "superseded"
    );
}
