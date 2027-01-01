// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move lookup logic into its own module.

use super::{
    AS_AT_BOUNDARY, Connection, DERIVED_BOUNDARY, Page, Path, Result, Value, apply_as_at,
    attach_optional_as_at, cited_by, document_facts, json, paragraphs, params, parse_as_at,
    schema_version, second_reading, source_problems, valid_sha,
};

pub(super) fn aliases_metadata(
    connection: &Connection,
    sha: &str,
) -> Result<(String, String, u32)> {
    valid_sha(sha)?;
    let attempt = connection.query_row(
        "SELECT aliases,metadata,page_count FROM documents WHERE sha256=?1",
        [sha],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    );
    attempt.map_err(Into::into)
}

pub(super) fn require_paragraph_table(connection: &Connection) -> Result<()> {
    if schema_version(connection)? < 3 {
        return Err("this index has no paragraph table; rebuild it as the README describes".into());
    }
    Ok(())
}

pub(super) fn stored_paragraph_sql(label: Option<&str>) -> &'static str {
    if label.is_some() {
        // Select by label first. Otherwise SQLite can walk the whole PDF in ordinal order.
        "WITH matches AS MATERIALIZED (
            SELECT ordinal,label,candidate FROM paragraphs WHERE document_sha256=?1 AND label=?2
        )
        SELECT ordinal,label,candidate FROM matches
        WHERE ordinal BETWEEN ?3 AND ?4 ORDER BY ordinal"
    } else {
        "SELECT ordinal,label,candidate FROM paragraphs WHERE document_sha256=?1
        AND ordinal BETWEEN ?3 AND ?4 ORDER BY ordinal"
    }
}

/// One PDF's stored paragraphs with ordinals in `range`, as `(ordinal, label, candidate)`.
pub(super) fn stored_paragraphs(
    connection: &Connection,
    sha: &str,
    label: Option<&str>,
    range: (i64, i64),
) -> Result<Vec<(i64, String, Value)>> {
    let mut statement = connection.prepare(stored_paragraph_sql(label))?;
    let rows = statement.query_map(params![sha, label, range.0, range.1], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
    })?;
    let mut paragraphs = Vec::new();
    for row in rows {
        let (ordinal, label, candidate) = row?;
        paragraphs.push((ordinal, label, serde_json::from_str(&candidate)?));
    }
    Ok(paragraphs)
}

/// Keeps only neighbours continuing `label`'s series in reading order.
fn trim_series(label: &str, side: Vec<Value>, forward: bool) -> Vec<Value> {
    let mut previous = label.to_owned();
    let mut kept: Vec<Value> = side
        .into_iter()
        .take_while(|row| {
            let next = row["paragraph"].as_str().unwrap_or_default();
            let continues = if forward {
                paragraphs::same_series(&previous, next)
            } else {
                paragraphs::same_series(next, &previous)
            };
            previous = next.to_owned();
            continues
        })
        .collect();
    if !forward {
        kept.reverse();
    }
    kept
}

/// Adds up to `context` stored neighbours on each side of every returned candidate.
fn add_context(
    connection: &Connection,
    sha: &str,
    result: &mut Value,
    ordinals: &[i64],
    context: i64,
) -> Result<()> {
    let label = result["paragraph"].as_str().unwrap_or_default().to_owned();
    let candidates = result["candidates"]
        .as_array_mut()
        .ok_or("lookup has no candidates")?;
    for (candidate, ordinal) in candidates.iter_mut().zip(ordinals) {
        let mut sides = [Vec::new(), Vec::new()];
        let range = (ordinal - context, ordinal + context);
        for (neighbour, label, mut row) in stored_paragraphs(connection, sha, None, range)? {
            if neighbour != *ordinal {
                row["paragraph"] = json!(label);
                row["ordinal"] = json!(neighbour);
                sides[usize::from(neighbour > *ordinal)].push(row);
            }
        }
        let [mut before, after] = sides;
        before.reverse();
        let before = trim_series(&label, before, false);
        let after = trim_series(&label, after, true);
        candidate["context"] = json!({"ordinal":ordinal,"before":before,"after":after});
    }
    result["context_boundary"] = json!(
        "Context paragraphs are stored neighbours in reading order, stopping where the label series changes or restarts, such as at an appendix, a copyright notice or reproduced text. The second reader does not check them; look each one up to confirm it."
    );
    Ok(())
}

/// The candidates for `label` with their stored ordinals; an index without the paragraph
/// table resolves them from its pages and has no ordinals.
fn candidates(connection: &Connection, sha: &str, label: &str) -> Result<(Value, Vec<i64>)> {
    if schema_version(connection)? >= 3 {
        let stored = stored_paragraphs(connection, sha, Some(label), (0, i64::MAX))?;
        let ordinals = stored.iter().map(|(ordinal, _, _)| *ordinal).collect();
        let found = stored.into_iter().map(|(_, _, candidate)| candidate);
        return Ok((paragraphs::resolve(label, found.collect()), ordinals));
    }
    let pages = document_pages(connection, sha)?;
    Ok((paragraphs::lookup(&pages, label)?, Vec::new()))
}

pub(super) fn document_pages(connection: &Connection, sha: &str) -> Result<Vec<Page>> {
    let attempt = connection.prepare(
        "SELECT page,text,provenance,needs_review FROM pages WHERE document_sha256=?1 ORDER BY page",
    );
    let mut statement = attempt?;
    let pages = statement
        .query_map([sha], |r| {
            Ok(Page {
                page: r.get(0)?,
                text: r.get(1)?,
                provenance: r.get(2)?,
                needs_review: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(pages)
}

fn attach_paragraph_facts(
    connection: &Connection,
    sha: &str,
    metadata: &[Value],
    label: &str,
    as_at: Option<&str>,
    result: &mut Value,
) -> Result<()> {
    let facts = document_facts(connection, sha)?;
    if let Some((validity, tier)) = &facts {
        result["cited_by"] = cited_by(connection, metadata, label)?;
        result["validity"] = validity.clone();
        result["reporting_tier"] = tier.clone();
        result["derived_boundary"] = json!(DERIVED_BOUNDARY);
    }
    if let Some(day) = as_at {
        apply_as_at(facts.as_ref().map(|(v, _)| v), metadata, day, result);
        result["as_at_boundary"] = json!(AS_AT_BOUNDARY);
    }
    Ok(())
}

pub(super) fn paragraph(
    root: &Path,
    connection: &Connection,
    sha: &str,
    label: &str,
    context: Option<i64>,
    as_at: Option<&str>,
) -> Result<Value> {
    let (aliases, metadata, page_count) = aliases_metadata(connection, sha)?;
    paragraphs::check_label(label)?;
    if context.is_some() {
        require_paragraph_table(connection)?;
    }
    let (mut result, ordinals) = candidates(connection, sha, label)?;
    let sources: Value = serde_json::from_str(&aliases)?;
    // A reading of replaced or removed source bytes cannot confirm the indexed text.
    confirm_source(root, sha, &sources, page_count as usize, &mut result)?;
    if let Some(context) = context {
        add_context(connection, sha, &mut result, &ordinals, context)?;
    }
    let version_metadata: Vec<Value> = serde_json::from_str(&metadata)?;
    attach_paragraph_facts(
        connection,
        sha,
        &version_metadata,
        label,
        as_at,
        &mut result,
    )?;
    result["document_sha256"] = json!(sha);
    result["sources"] = sources;
    result["version_metadata"] = json!(version_metadata);
    Ok(result)
}

fn confirm_source(
    root: &Path,
    sha: &str,
    sources: &Value,
    page_count: usize,
    result: &mut Value,
) -> Result<()> {
    let problems = if result["status"] == "found" {
        source_problems(root, sha, sources)?
    } else {
        Vec::new()
    };
    let reading = if result["status"] == "found" && problems.is_empty() {
        second_reading(root, sha, page_count)?
    } else {
        None
    };
    paragraphs::confirm(result, reading.as_ref())?;
    if !problems.is_empty() {
        result["second_reader"] = json!({"status":"source_changed","reasons":problems});
    }
    Ok(())
}

/// Removes a flag that takes no value; reports whether it was present.
pub(super) fn take_flag(arguments: &mut Vec<String>, flag: &str) -> bool {
    let position = arguments.iter().position(|argument| argument == flag);
    if let Some(position) = position {
        arguments.remove(position);
    }
    position.is_some()
}

/// Parses the paragraph options: `--context N` (1 to 5) and `--as-at YYYY-MM-DD`.
pub(super) fn paragraph_options(arguments: &[String]) -> Result<(Option<i64>, Option<String>)> {
    if !arguments.len().is_multiple_of(2) {
        return Err("invalid paragraph option; use --context N or --as-at YYYY-MM-DD".into());
    }
    let mut context = None;
    let mut as_at = None;
    for pair in arguments.as_chunks::<2>().0 {
        match pair[0].as_str() {
            "--context" if context.is_none() => match pair[1].parse() {
                Ok(count @ 1..=5) => context = Some(count),
                _ => return Err("context must be 1 to 5 paragraphs".into()),
            },
            "--as-at" if as_at.is_none() => as_at = Some(parse_as_at(&pair[1])?),
            _ => {
                return Err(
                    "invalid paragraph option; use --context N or --as-at YYYY-MM-DD".into(),
                );
            }
        }
    }
    Ok((context, as_at))
}

pub(super) fn optional_as_at_arg(arguments: &[String]) -> Result<Option<String>> {
    match arguments {
        [] => Ok(None),
        [flag, day] if flag == "--as-at" => parse_as_at(day).map(Some),
        _ => Err("invalid command or arguments".into()),
    }
}

pub(super) fn page(
    connection: &Connection,
    sha: &str,
    number: u32,
    as_at: Option<&str>,
) -> Result<Value> {
    valid_sha(sha)?;
    let (text, provenance, needs_review, aliases, metadata) = connection.query_row(
        "SELECT p.text,p.provenance,p.needs_review,d.aliases,d.metadata FROM pages p
        JOIN documents d ON d.sha256=p.document_sha256 WHERE p.document_sha256=?1 AND p.page=?2",
        params![sha, number],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, bool>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        },
    )?;
    let version_metadata: Vec<Value> = serde_json::from_str(&metadata)?;
    let mut result = json!({"document_sha256":sha,"pdf_page":number,"text":text,"provenance":provenance,
        "needs_review":needs_review,"sources":serde_json::from_str::<Value>(&aliases)?,
        "version_metadata":&version_metadata});
    attach_optional_as_at(connection, sha, &version_metadata, as_at, &mut result)?;
    Ok(result)
}
