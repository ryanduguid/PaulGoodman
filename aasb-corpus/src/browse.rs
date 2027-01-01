// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Separate row decoding from pagination.

//! Navigate one captured version without sending its text to the caller.

use crate::{QueryOptions, Result, matching_documents, require_paragraph_table, schema_version};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

const LABELS: &str = "SELECT pdf_page,label,needs_review,ordinal FROM paragraphs
    WHERE document_sha256=?1 ORDER BY ordinal LIMIT ?2 OFFSET ?3";

const REFERENCES: &str = "SELECT c.pdf_page,c.cited_label,p.needs_review,c.line,c.cited_standard
    FROM citations c JOIN pages p ON p.document_sha256=c.citing_document_sha256
        AND p.page=c.pdf_page
    WHERE c.citing_document_sha256=?1 ORDER BY c.pdf_page,c.line,c.id LIMIT ?2 OFFSET ?3";

fn listing(connection: &Connection, references: bool) -> Result<(&'static str, &'static str)> {
    if references {
        if schema_version(connection)? < 4 {
            return Err(
                "this index has no citations table. Rebuild the snapshot to list references."
                    .into(),
            );
        }
        Ok((
            REFERENCES,
            "References identify a standard and label, never the applicable version. Ranges list only their endpoints.",
        ))
    } else {
        require_paragraph_table(connection)?;
        Ok((
            LABELS,
            "Labels are navigation aids. Check the paragraph status and source page before relying on a match.",
        ))
    }
}

/// Keep repeated labels and separate references on the same line in source order.
pub(super) fn document(
    connection: &Connection,
    options: &QueryOptions,
    references: bool,
) -> Result<Value> {
    let sha = options
        .version
        .as_deref()
        .ok_or("browse requires a version")?;
    let mut result = matching_documents(connection, options)?
        .pop()
        .ok_or("the version does not match the requested standard")?;
    if options.as_at.is_some() {
        result["as_at_boundary"] = json!(crate::AS_AT_BOUNDARY);
    }
    let (sql, boundary) = listing(connection, references)?;
    let mut statement = connection.prepare_cached(sql)?;
    let rows = statement.query_map(params![sha, options.limit + 1, options.offset], |row| {
        listing_item(row, references)
    })?;
    let mut items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let more = items.len() > options.limit as usize;
    items.truncate(options.limit as usize);
    result["results"] = Value::Array(items);
    result["references"] = json!(references);
    result["limit"] = json!(options.limit);
    result["offset"] = json!(options.offset);
    result["has_more"] = json!(more);
    result["next_offset"] = json!(more.then_some(options.offset + i64::from(options.limit)));
    result["boundary"] = json!(boundary);
    Ok(result)
}

fn listing_item(row: &rusqlite::Row<'_>, references: bool) -> rusqlite::Result<Value> {
    let mut item = json!({"pdf_page":row.get::<_, u32>(0)?, "label":row.get::<_, String>(1)?,
            "needs_review":row.get::<_, bool>(2)?});
    if references {
        item["line"] = json!(row.get::<_, u32>(3)?);
        item["standard"] = json!(row.get::<_, String>(4)?);
    } else {
        item["ordinal"] = json!(row.get::<_, i64>(3)?);
    }
    Ok(item)
}
