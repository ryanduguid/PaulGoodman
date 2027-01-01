// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move build logic into its own module.

use super::{
    BTreeMap, BufRead, BufReader, Connection, Digest, Document, Extraction, File, Page, Path,
    Result, SecondReaderIndex, Sha256, Source, Sources, Value, check_integrity, citation_rows,
    file_hash, filename, fs, hash, hex_digest, insert_facts, json, paragraphs, params, read_json,
    valid_sha,
};

pub(super) fn schema(connection: &Connection) -> Result<()> {
    connection.execute_batch("
        CREATE TABLE documents(sha256 TEXT PRIMARY KEY, page_count INTEGER NOT NULL,
            aliases TEXT NOT NULL, metadata TEXT NOT NULL, pages_sha256 TEXT NOT NULL);
        CREATE TABLE pages(id INTEGER PRIMARY KEY, document_sha256 TEXT NOT NULL REFERENCES documents(sha256),
            page INTEGER NOT NULL, text TEXT NOT NULL, text_sha256 TEXT NOT NULL,
            provenance TEXT NOT NULL, needs_review INTEGER NOT NULL,
            UNIQUE(document_sha256,page));
        CREATE VIRTUAL TABLE pages_fts USING fts5(text, content='pages', content_rowid='id');
        CREATE VIRTUAL TABLE pages_stem USING fts5(text, content='pages', content_rowid='id',
            tokenize='porter unicode61');
        CREATE TABLE paragraphs(id INTEGER PRIMARY KEY,
            document_sha256 TEXT NOT NULL REFERENCES documents(sha256), ordinal INTEGER NOT NULL,
            label TEXT NOT NULL, pdf_page INTEGER NOT NULL, needs_review INTEGER NOT NULL,
            candidate TEXT NOT NULL, text TEXT NOT NULL, UNIQUE(document_sha256,ordinal));
        CREATE INDEX paragraphs_label ON paragraphs(document_sha256,label);
        CREATE VIRTUAL TABLE paragraphs_fts USING fts5(text, content='paragraphs', content_rowid='id');
        CREATE VIRTUAL TABLE paragraphs_stem USING fts5(text, content='paragraphs', content_rowid='id',
            tokenize='porter unicode61');
        CREATE TABLE document_facts(document_sha256 TEXT PRIMARY KEY REFERENCES documents(sha256),
            validity TEXT NOT NULL, reporting_tier TEXT NOT NULL);
        CREATE TABLE citations(id INTEGER PRIMARY KEY,
            citing_document_sha256 TEXT NOT NULL REFERENCES documents(sha256),
            pdf_page INTEGER NOT NULL, line INTEGER NOT NULL, cited_standard TEXT NOT NULL,
            cited_label TEXT NOT NULL, kind TEXT NOT NULL);
        CREATE INDEX citations_cited ON citations(cited_standard,cited_label);
        PRAGMA user_version=4;
    ")?;
    Ok(())
}

pub(super) fn metadata_for(catalogue: &Value, aliases: &[&Source]) -> Vec<Value> {
    ["versions", "amendments"]
        .iter()
        .flat_map(|key| catalogue[*key].as_array().into_iter().flatten())
        .filter(|row| {
            row["download_url"]
                .as_str()
                .is_some_and(|url| aliases.iter().any(|source| source.source_url == url))
        })
        .cloned()
        .collect()
}

pub(super) fn build(root: &Path) -> Result<Value> {
    let target = root.join("index.sqlite3");
    let staging = root.join("index.sqlite3.partial");
    if target.exists() || staging.exists() {
        return Err("index destination exists; choose a new snapshot".into());
    }
    let result = build_staged(root, &staging, &target);
    if result.is_err() {
        // This call created any staging file; remove it so a corrected snapshot can be rebuilt.
        let _ = fs::remove_file(&staging);
    }
    result
}

fn build_staged(root: &Path, staging: &Path, target: &Path) -> Result<Value> {
    let (sources, extraction) = input_manifests(root)?;
    let catalogue: Value = read_json(&root.join("catalogue.json"))?;
    let grouped = group_sources(root, &sources)?;
    if extraction.documents.len() != grouped.len() {
        return Err("extraction document coverage differs".into());
    }
    let mut connection = Connection::open(staging)?;
    connection.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA journal_mode=OFF;
        PRAGMA synchronous=OFF; PRAGMA cache_size=-65536;",
    )?;
    let second_reader = SecondReaderIndex::load(root)?;
    let transaction = connection.transaction()?;
    schema(&transaction)?;
    let page_count = index_documents(
        &transaction,
        root,
        &catalogue,
        &extraction,
        grouped,
        second_reader.as_ref(),
    )?;
    finish_tables(&transaction, &catalogue)?;
    transaction.commit()?;
    publish_index(connection, staging, target)?;
    Ok(
        json!({"documents":extraction.documents.len(),"source_files":sources.files.len(),"pages":page_count,"index":target}),
    )
}

fn publish_index(connection: Connection, staging: &Path, target: &Path) -> Result<()> {
    connection.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;")?;
    check_integrity(&connection)?;
    // Every statement is finished by here, so closing cannot fail; dropping closes it.
    drop(connection);
    // Flush pages written under synchronous=OFF before exposing the file by rename.
    let attempt = fs::OpenOptions::new().write(true).open(staging)?;
    attempt.sync_all()?;
    fs::rename(staging, target)?;
    Ok(())
}

fn input_manifests(root: &Path) -> Result<(Sources, Extraction)> {
    let source_path = root.join("source/manifest.json");
    let sources: Sources = read_json(&source_path)?;
    let extraction: Extraction = read_json(&root.join("extracted/manifest.json"))?;
    if !extraction.failures.is_empty()
        || file_hash(&source_path)? != extraction.source_manifest_sha256
    {
        return Err("extraction failures or changed source manifest".into());
    }
    Ok((sources, extraction))
}

fn index_documents(
    transaction: &Connection,
    root: &Path,
    catalogue: &Value,
    extraction: &Extraction,
    mut grouped: BTreeMap<&str, Vec<&Source>>,
    second_reader: Option<&SecondReaderIndex>,
) -> Result<u64> {
    let mut page_count = 0;
    for document in &extraction.documents {
        valid_sha(&document.sha256)?;
        let aliases = grouped
            .remove(document.sha256.as_str())
            .ok_or("missing or duplicate document identity")?;
        page_count += index_document(
            transaction,
            root,
            catalogue,
            document,
            &aliases,
            second_reader,
        )?;
    }
    Ok(page_count)
}

/// Builds and checks the search tables, then stores the facts that need every document.
pub(super) fn finish_tables(connection: &Connection, catalogue: &Value) -> Result<()> {
    for table in [
        "pages_fts",
        "pages_stem",
        "paragraphs_fts",
        "paragraphs_stem",
    ] {
        let attempt = connection.execute(
            &format!("INSERT INTO {table}({table}) VALUES('rebuild')"),
            [],
        );
        attempt?;
        let attempt = connection.execute(
            &format!("INSERT INTO {table}({table}) VALUES('integrity-check')"),
            [],
        );
        attempt?;
    }
    insert_facts(connection, catalogue)
}

fn group_sources<'a>(
    root: &Path,
    sources: &'a Sources,
) -> Result<BTreeMap<&'a str, Vec<&'a Source>>> {
    let mut grouped: BTreeMap<&str, Vec<&Source>> = BTreeMap::new();
    for source in &sources.files {
        valid_sha(&source.sha256)?;
        if file_hash(&root.join("source").join(filename(&source.filename)?))? != source.sha256 {
            return Err(format!("source changed: {}", source.filename).into());
        }
        grouped.entry(&source.sha256).or_default().push(source);
    }
    Ok(grouped)
}

// The open handle can still contain the old bytes after a replacement at the same path.
pub(super) fn pages_match(path: &Path, consumed: Sha256, expected: &str) -> Result<bool> {
    Ok(hex_digest(consumed.finalize()) == expected && file_hash(path)? == expected)
}

/// Inserts the document's pages and returns them in page order.
fn insert_pages(
    connection: &Connection,
    document: &Document,
    page_path: &Path,
) -> Result<Vec<Page>> {
    let mut reader = BufReader::with_capacity(65_536, File::open(page_path)?);
    let mut hasher = Sha256::new();
    let mut line = String::new();
    let mut statement = connection.prepare_cached(
        "INSERT INTO pages(document_sha256,page,text,text_sha256,provenance,needs_review)
        VALUES (?1,?2,?3,?4,?5,?6)",
    )?;
    let mut pages = Vec::new();
    let mut expected = 1;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        hasher.update(line.as_bytes());
        let page: Page = serde_json::from_str(&line)?;
        if page.page != expected {
            return Err("missing, duplicated or reordered page".into());
        }
        let attempt = statement.execute(params![
            document.sha256,
            page.page,
            page.text,
            hash(page.text.as_bytes()),
            page.provenance,
            page.needs_review || page.text.trim().is_empty()
        ]);
        attempt?;
        pages.push(page);
        expected += 1;
    }
    if expected != document.page_count + 1 {
        return Err("page coverage differs or extraction changed during indexing".into());
    }
    if !pages_match(page_path, hasher, &document.pages_sha256)? {
        return Err("extracted pages changed".into());
    }
    Ok(pages)
}

/// One stored paragraph: ordinal, label, anchor page, review flag, candidate and search text.
type ParagraphRow = (i64, String, u32, bool, Value, String);

/// Every anchored paragraph of one PDF as `build` stores it and `verify` re-derives it.
pub(super) fn paragraph_rows(
    pages: &[Page],
    readings: Option<&[String]>,
) -> Result<Vec<ParagraphRow>> {
    let mut rows = Vec::new();
    for (ordinal, anchored) in paragraphs::index(pages, readings).into_iter().enumerate() {
        let review = anchored.candidate["needs_review"] == true;
        rows.push((
            i64::try_from(ordinal)?,
            anchored.label,
            anchored.pdf_page,
            review,
            anchored.candidate,
            anchored.text,
        ));
    }
    Ok(rows)
}

/// Stores every anchored paragraph with the candidate `paragraph` reports for it.
/// `readings` is the second reader's text of each page, which places labels extraction lost.
pub(super) fn insert_paragraphs(
    connection: &Connection,
    sha: &str,
    pages: &[Page],
    readings: Option<&[String]>,
) -> Result<()> {
    let attempt = connection.prepare(
        "INSERT INTO paragraphs(document_sha256,ordinal,label,pdf_page,needs_review,candidate,text)
        VALUES (?1,?2,?3,?4,?5,?6,?7)",
    );
    let mut statement = attempt?;
    for (ordinal, label, page, review, candidate, text) in paragraph_rows(pages, readings)? {
        let attempt = statement.execute(params![
            sha,
            ordinal,
            label,
            page,
            review,
            candidate.to_string(),
            text
        ]);
        attempt?;
    }
    Ok(())
}

fn index_document(
    connection: &Connection,
    root: &Path,
    catalogue: &Value,
    document: &Document,
    aliases: &[&Source],
    second_reader: Option<&SecondReaderIndex>,
) -> Result<u64> {
    if aliases
        .iter()
        .any(|source| source.page_count != document.page_count)
    {
        return Err("source and extraction page counts differ".into());
    }
    let page_path = root
        .join("extracted")
        .join(&document.sha256)
        .join("pages.jsonl");
    let alias_json: Vec<Value> = aliases
        .iter()
        .map(|source| json!({"filename":source.filename,"source_url":source.source_url}))
        .collect();
    let metadata = metadata_for(catalogue, aliases);
    let attempt = connection.execute(
        "INSERT INTO documents VALUES (?1,?2,?3,?4,?5)",
        params![
            document.sha256,
            document.page_count,
            serde_json::to_string(&alias_json)?,
            serde_json::to_string(&metadata)?,
            document.pages_sha256
        ],
    );
    attempt?;
    let pages = insert_pages(connection, document, &page_path)?;
    let reading = match second_reader {
        Some(index) => index.reading(&document.sha256, pages.len())?,
        None => None,
    };
    let readings = reading.as_ref().map(|(_, texts)| texts.as_slice());
    insert_paragraphs(connection, &document.sha256, &pages, readings)?;
    insert_citations(connection, &document.sha256, &metadata, &pages)?;
    Ok(u64::from(document.page_count))
}

/// Stores each paragraph the document's pages cite, with the kind of citing document.
fn insert_citations(
    connection: &Connection,
    sha: &str,
    metadata: &[Value],
    pages: &[Page],
) -> Result<()> {
    let attempt = connection.prepare(
        "INSERT INTO citations(citing_document_sha256,pdf_page,line,cited_standard,cited_label,kind)
        VALUES (?1,?2,?3,?4,?5,?6)",
    );
    let mut statement = attempt?;
    for (page, line, standard, label, kind) in citation_rows(metadata, pages)? {
        statement.execute(params![sha, page, line, standard, label, kind])?;
    }
    Ok(())
}
