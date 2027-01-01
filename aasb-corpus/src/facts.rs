// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move facts logic into its own module.

use super::{
    BTreeMap, Connection, Page, Result, Value, derived, json, params, schema_version, standard_key,
};

/// One stored citation: page, line, cited standard key, cited label and citing kind.
pub(super) type CitationRow = (u32, i64, String, String, String);

/// Each paragraph the document's pages cite, as `build` stores it and `verify` re-derives it.
pub(super) fn citation_rows(metadata: &[Value], pages: &[Page]) -> Result<Vec<CitationRow>> {
    let kind = derived::kind(metadata);
    derived::citations(pages)
        .into_iter()
        .map(|citation| {
            Ok((
                citation.pdf_page,
                i64::try_from(citation.line)?,
                standard_key(&citation.standard),
                citation.label,
                kind.to_owned(),
            ))
        })
        .collect()
}

/// The principal standards a document's catalogue rows name, as `standard_key`s.
fn standard_keys(metadata: &[Value]) -> Vec<String> {
    metadata
        .iter()
        .filter_map(|row| row["standard"].as_str())
        .map(standard_key)
        .collect()
}

/// Each document's validity and reporting tier, in hash order. A version is superseded by
/// the versions of the same standard whose stated periods begin on its stated end date.
pub(super) fn derive_facts(
    connection: &Connection,
    catalogue: &Value,
) -> Result<Vec<(String, Value, Value)>> {
    let mut statement =
        connection.prepare("SELECT sha256,metadata FROM documents ORDER BY sha256")?;
    let mut facts = Vec::new();
    for row in statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (sha, metadata) = row?;
        let metadata: Vec<Value> = serde_json::from_str(&metadata)?;
        let validity = derived::validity(catalogue, &metadata);
        facts.push((
            sha,
            standard_keys(&metadata),
            validity,
            derived::reporting_tier(catalogue, &metadata),
        ));
    }
    for index in 0..facts.len() {
        let (_, keys, validity, _) = &facts[index];
        let successors: Vec<&String> = facts
            .iter()
            .filter(|(_, other_keys, other, _)| {
                validity["applies_before"].is_string()
                    && other["applies_from"] == validity["applies_before"]
                    && other_keys.iter().any(|key| keys.contains(key))
            })
            .map(|(sha, _, _, _)| sha)
            .collect();
        let successors = json!(successors);
        facts[index].2["superseded_by"] = successors;
    }
    Ok(facts
        .into_iter()
        .map(|(sha, _, validity, tier)| (sha, validity, tier))
        .collect())
}

/// Stores each document's validity and reporting tier.
pub(super) fn insert_facts(connection: &Connection, catalogue: &Value) -> Result<()> {
    for (sha, validity, tier) in derive_facts(connection, catalogue)? {
        let attempt = connection.execute(
            "INSERT INTO document_facts VALUES (?1,?2,?3)",
            params![sha, validity.to_string(), tier.to_string()],
        );
        attempt?;
    }
    Ok(())
}

/// A document's stored validity and reporting tier; `None` before schema 4.
pub(super) fn document_facts(connection: &Connection, sha: &str) -> Result<Option<(Value, Value)>> {
    if schema_version(connection)? < 4 {
        return Ok(None);
    }
    let attempt = connection
        .prepare_cached(
            "SELECT validity,reporting_tier FROM document_facts WHERE document_sha256=?1",
        )?
        .query_row([sha], |r| Ok((r.get(0)?, r.get(1)?)));
    let (validity, tier): (String, String) = attempt?;
    Ok(Some((
        serde_json::from_str(&validity)?,
        serde_json::from_str(&tier)?,
    )))
}

pub(super) const DERIVED_BOUNDARY: &str = "validity restates the catalogue's period text against its retrieval date (as_at); it does not decide which version applies to a reporting period. reporting_tier is what a catalogue title states, and null where no title states one. cited_by lists pages of other standards' documents whose text cites this standard and label; a citation names no version, and a range cites only its endpoints.";

const CITED_BY: &str =
    "SELECT c.citing_document_sha256,c.pdf_page,c.line,c.kind,d.metadata FROM citations c
        JOIN documents d ON d.sha256=c.citing_document_sha256
        WHERE c.cited_standard IN (SELECT value FROM json_each(?1)) AND c.cited_label=?2
        ORDER BY c.kind,c.citing_document_sha256,c.pdf_page,c.line";

/// The pages of other documents whose text cites `label` of this document's standard,
/// grouped by the citing document's kind; at most 20 of each kind.
pub(super) fn cited_by(connection: &Connection, metadata: &[Value], label: &str) -> Result<Value> {
    let keys = standard_keys(metadata);
    let mut statement = connection.prepare(CITED_BY)?;
    let mut groups: BTreeMap<&str, Vec<Value>> = [
        "interpretation",
        "agenda_decision",
        "amending_standard",
        "standard",
        "other",
    ]
    .into_iter()
    .map(|kind| (kind, Vec::new()))
    .collect();
    let mut total = 0;
    let rows = statement.query_map(params![serde_json::to_string(&keys)?, label], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, u32>(1)?,
            r.get::<_, u32>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (sha, page, line, kind, citing) = row?;
        let citing: Vec<Value> = serde_json::from_str(&citing)?;
        // Other versions of the same standard cite their own paragraphs.
        if standard_keys(&citing).iter().any(|key| keys.contains(key)) {
            continue;
        }
        total += 1;
        let title = citing
            .first()
            .map(|row| row.get("version_label").unwrap_or(&row["title"]).clone());
        if let Some(group) = groups
            .get_mut(kind.as_str())
            .filter(|group| group.len() < 20)
        {
            group.push(json!({"document_sha256":sha,"pdf_page":page,"line":line,"title":title}));
        }
    }
    let shown: usize = groups.values().map(Vec::len).sum();
    Ok(
        json!({"interpretations":groups["interpretation"],"agenda_decisions":groups["agenda_decision"],
        "amending_standards":groups["amending_standard"],"standards":groups["standard"],
        "other":groups["other"],"total":total,"truncated":shown < total}),
    )
}
