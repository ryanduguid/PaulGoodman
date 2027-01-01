// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move verify logic into its own module.

use super::{
    CitationRow, Connection, Page, Path, Result, SecondReaderIndex, Sources, Value, citation_rows,
    derive_facts, document_pages, file_hash, filename, hash, json, paragraph_rows, read_json,
    schema_version, stats, valid_sha,
};

/// The stored paragraphs must be exactly those the indexed pages yield today.
fn check_paragraphs(
    connection: &Connection,
    sha: &str,
    pages: &[Page],
    readings: Option<&[String]>,
) -> Result<()> {
    let attempt = connection.prepare(
        "SELECT ordinal,label,pdf_page,needs_review,candidate,text FROM paragraphs
        WHERE document_sha256=?1 ORDER BY ordinal",
    );
    let mut statement = attempt?;
    let mut stored = Vec::new();
    for row in statement.query_map([sha], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get::<_, String>(4)?,
            r.get(5)?,
        ))
    })? {
        let (ordinal, label, page, review, candidate, text) = row?;
        stored.push((
            ordinal,
            label,
            page,
            review,
            serde_json::from_str(&candidate)?,
            text,
        ));
    }
    if stored != paragraph_rows(pages, readings)? {
        return Err("paragraph table differs from the indexed pages; rebuild the index".into());
    }
    Ok(())
}

const DERIVED_DIFFERS: &str = "derived facts differ from the snapshot's sources; rebuild the index";

/// Every stored paragraph (schema 3), citation and document fact (schema 4) must be what
/// the indexed pages, the stored catalogue rows and `catalogue.json` yield today.
pub(super) fn check_derived(root: &Path, connection: &Connection) -> Result<()> {
    let schema = schema_version(connection)?;
    let documents = indexed_metadata(connection)?;
    let second_reader = SecondReaderIndex::load(root)?;
    for (sha, metadata) in documents {
        let pages = document_pages(connection, &sha)?;
        let reading = match second_reader.as_ref() {
            Some(index) => index.reading(&sha, pages.len())?,
            None => None,
        };
        let readings = reading.as_ref().map(|(_, texts)| texts.as_slice());
        check_paragraphs(connection, &sha, &pages, readings)?;
        let citations = if schema >= 4 {
            check_citations(connection, &sha, &metadata, &pages)
        } else {
            Ok(())
        };
        citations?;
    }
    if schema >= 4 {
        check_facts(root, connection)
    } else {
        Ok(())
    }
}

fn indexed_metadata(connection: &Connection) -> Result<Vec<(String, String)>> {
    let documents: Vec<(String, String)> = connection
        .prepare("SELECT sha256,metadata FROM documents")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(documents)
}

/// The stored citations of one document must be those its pages and metadata yield.
pub(super) fn check_citations(
    connection: &Connection,
    sha: &str,
    metadata: &str,
    pages: &[Page],
) -> Result<()> {
    let metadata: Vec<Value> = serde_json::from_str(metadata)?;
    let attempt = connection.prepare_cached(
        "SELECT pdf_page,line,cited_standard,cited_label,kind FROM citations
        WHERE citing_document_sha256=?1 ORDER BY id",
    );
    let stored = attempt?
        .query_map([sha], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<std::result::Result<Vec<CitationRow>, _>>()?;
    if stored == citation_rows(&metadata, pages)? {
        Ok(())
    } else {
        Err(DERIVED_DIFFERS.into())
    }
}

fn check_facts(root: &Path, connection: &Connection) -> Result<()> {
    let catalogue: Value = read_json(&root.join("catalogue.json"))?;
    let attempt = connection.prepare(
        "SELECT document_sha256,validity,reporting_tier FROM document_facts
        ORDER BY document_sha256",
    );
    let mut statement = attempt?;
    let mut stored = Vec::new();
    for row in statement.query_map([], |r| {
        Ok((r.get(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
    })? {
        let (sha, validity, tier): (String, String, String) = row?;
        let facts = (
            sha,
            serde_json::from_str(&validity)?,
            serde_json::from_str(&tier)?,
        );
        stored.push(facts);
    }
    if stored != derive_facts(connection, &catalogue)? {
        return Err(DERIVED_DIFFERS.into());
    }
    Ok(())
}

/// Fails unless SQLite's own consistency check of the index reads `ok`.
pub(super) fn check_integrity(connection: &Connection) -> Result<()> {
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity == "ok" {
        Ok(())
    } else {
        Err(format!("SQLite integrity check failed: {integrity}").into())
    }
}

pub(super) fn verify(root: &Path, connection: &Connection) -> Result<Value> {
    check_integrity(connection)?;
    verify_sources(root)?;
    verify_documents(root, connection)?;

    let derived = if schema_version(connection)? >= 3 {
        check_derived(root, connection)
    } else {
        Ok(())
    };
    derived?;
    verify_text(connection)?;
    Ok(
        json!({"verified":true,"index_sha256":file_hash(&root.join("index.sqlite3"))?,
        "stats":stats(connection)?}),
    )
}

fn verify_sources(root: &Path) -> Result<()> {
    let sources: Sources = read_json(&root.join("source/manifest.json"))?;
    for source in sources.files {
        if file_hash(&root.join("source").join(filename(&source.filename)?))? != source.sha256 {
            return Err(format!("source digest differs: {}", source.filename).into());
        }
    }
    Ok(())
}

fn verify_documents(root: &Path, connection: &Connection) -> Result<()> {
    let mut statement =
        connection.prepare("SELECT sha256,page_count,pages_sha256 FROM documents")?;
    for row in statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, String>(2)?,
        ))
    })? {
        verify_document(root, connection, row?)?;
    }
    Ok(())
}

fn verify_document(
    root: &Path,
    connection: &Connection,
    (sha, expected, digest): (String, u32, String),
) -> Result<()> {
    valid_sha(&sha)?;
    if file_hash(&root.join("extracted").join(&sha).join("pages.jsonl"))? != digest {
        return Err("extraction digest differs".into());
    }
    let attempt = connection.query_row(
        "SELECT count(*) FROM pages WHERE document_sha256=?1",
        [&sha],
        |row| row.get(0),
    );
    let actual: u32 = attempt?;
    if actual != expected {
        return Err("indexed page count differs".into());
    }
    Ok(())
}

fn verify_text(connection: &Connection) -> Result<()> {
    let mut statement = connection.prepare("SELECT text,text_sha256 FROM pages")?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (text, digest) = row?;
        if hash(text.as_bytes()) != digest {
            return Err("indexed text digest differs".into());
        }
    }
    Ok(())
}
