// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `docs/manifest-md.schema.json` against fabricated extracted rows, without
//! fetching a title or building the corpus: the cached and superseded fixture
//! rows pass, and each of 6 single-field edits fails.

use serde_json::{Value, json};

fn validator() -> jsonschema::Validator {
    let schema = serde_json::from_str(include_str!("../docs/manifest-md.schema.json")).unwrap();
    // Draft 2020-12 treats `format` as an annotation unless asked to assert it,
    // and the impossible-date edit below relies on `format: date`.
    jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap()
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("corpus/fixtures/manifest-md.json")).unwrap()
}

#[test]
fn cached_and_superseded_rows_pass() {
    assert!(validator().is_valid(&fixture()));
}

#[test]
fn each_invalid_variant_fails() {
    let validator = validator();
    type Edit = (&'static str, fn(&mut Value));
    let edits: [Edit; 6] = [
        ("id outside the register pattern", |rows| {
            rows[0]["id"] = json!("../id")
        }),
        ("sourceUrl missing", |rows| {
            rows[0].as_object_mut().unwrap().remove("sourceUrl");
        }),
        ("negative word count", |rows| rows[0]["words"] = json!(-1)),
        ("superseded row marked current", |rows| {
            rows[1]["version_is_current"] = json!(true)
        }),
        ("impossible retrieved date", |rows| {
            rows[0]["retrieved"] = json!("2026-02-29")
        }),
        ("amendments flag not a boolean", |rows| {
            rows[0]["hasCommencedUnincorporatedAmendments"] = json!("yes")
        }),
    ];
    for (name, edit) in edits {
        let mut rows = fixture();
        edit(&mut rows);
        assert!(!validator.is_valid(&rows), "{name} passed validation");
    }
}
